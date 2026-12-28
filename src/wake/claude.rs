//! Claude Code as a program of this computer: where it is, whether it has a session open, and how one goes on in the
//! background (ADR-0029). All that differs between systems stands here and in [`crate::session`], for Windows (#164).
//! Every call is a program with its arguments, never a line for a shell. The one that says what a session may do gives
//! it the mode that it had, and one of the app the folder that it was in.

use std::env::{self, split_paths};
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde::Deserialize;

use super::Why;
use crate::client::text::plain;
use crate::config::home_folder;
use crate::project::PASSED_ON;
use crate::session::{Again, Mode, Place};

const PROGRAM: &str = "claude";
/// Its own service may take two minutes to start, say its docs.
const STARTS_WITHIN: Duration = Duration::from_secs(150);
/// Each takes a tenth of a second.
const REPLIES_WITHIN: Duration = Duration::from_secs(20);
/// The board opens its doors only after that.
const REPLIES_AT_THE_START: Duration = Duration::from_secs(4);
const LOOK_EVERY: Duration = Duration::from_millis(20);
/// Of the id of a session in the background, which is how its own id begins.
const SHORT: usize = 8;
/// Without it a session in the background moves into a worktree before it edits, and the app goes on in a second file
/// of its conversation (#226).
const IN_PLACE: &str = r#"{"worktree":{"bgIsolation":"none"}}"#;

/// The program for a session, as one would find it who types `claude` today. The one that it ran in comes last: an
/// update leaves it behind, or takes it away.
pub(super) fn program(again: &Again) -> Option<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    let own = home_folder().map(|home| home.join(".local/bin"));
    let folders = split_paths(&path).chain(own);
    let known = folders.map(|folder| folder.join(PROGRAM));
    let mut known = known.chain(again.program.clone());
    known.find(|program| program.is_absolute() && is_program(program))
}

fn is_program(path: &Path) -> bool {
    let is_fit = |about: fs::Metadata| about.is_file() && about.permissions().mode() & 0o111 != 0;
    fs::metadata(path).is_ok_and(is_fit)
}

/// The Claude Code of one session.
pub(super) struct Claude<'a> {
    pub program: PathBuf,
    pub again: &'a Again,
    pub session: &'a str,
    /// What it says goes there, and not to a pipe: a board that ends in the middle must not end it too.
    pub output: PathBuf,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Started {
    /// The session goes on.
    Itself,
    /// It was open, and a copy of it has begun, by this id.
    Copy(String),
}

/// How a session is that Claude Code knows of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Now {
    Closed,
    Runs,
    /// Its turn is over, and nothing that it has started runs any more.
    Rests,
    /// For a permission, or for an answer in its own window.
    WaitsForTheOwner,
    /// It has stopped and says no more than that it can't go on by itself.
    Stuck,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    session_id: Option<String>,
    kind: Option<String>,
    /// While it runs.
    pid: Option<u32>,
    status: Option<String>,
    state: Option<String>,
}

/// Of a file that Claude Code keeps for each of its processes. `claude agents` doesn't say this.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Process {
    session_id: String,
    /// No terminal shows it.
    #[serde(default)]
    unwatched: bool,
}

/// Of the file that it keeps for each session that was in the background, until `claude rm`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Job {
    #[serde(default)]
    in_flight: Option<InFlight>,
    /// Those that it goes on with. With others Claude Code begins a copy by another id in its place. The list is there
    /// also if it is empty.
    #[serde(default)]
    respawn_flags: Option<Vec<String>>,
    /// One that it has made for this session, and deletes with the job.
    #[serde(default)]
    worktree_path: Option<PathBuf>,
}

/// What a session is to go on with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Wanted {
    mode: &'static str,
    /// It edits in the folder that it was opened in. The owner has allowed that for sessions of the app only.
    is_in_place: bool,
}

impl Wanted {
    fn flags(self) -> Vec<&'static str> {
        let mut flags = vec!["--permission-mode", self.mode];
        if self.is_in_place {
            flags.extend(["--settings", IN_PLACE]);
        }
        flags
    }
}

/// How a session gets to go on with that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// It has never been in the background.
    Told(Wanted),
    /// It was, with the same, and Claude Code goes on with that by itself.
    Kept,
    /// It was, with something else. What Claude Code keeps of that has to go first.
    Afresh(Wanted),
}

impl Job {
    /// `None` if it can't be said.
    fn way(&self, wanted: Wanted) -> Option<Way> {
        let mut mode = None;
        let mut is_in_place = false;
        let mut flags = self.respawn_flags.as_ref()?.iter();
        while let Some(flag) = flags.next() {
            match (&**flag, &**flags.next()?) {
                ("--permission-mode", value) => mode = Some(value),
                ("--settings", IN_PLACE) => is_in_place = true,
                ("--model" | "--effort", _) => {}
                // It may be one that takes something away from it, or gives it more.
                _ => return None,
            }
        }
        let has_worktree = self.worktree_path.is_some();
        // In a worktree already, it stays there without the setting too.
        let is_placed = is_in_place == wanted.is_in_place || (has_worktree && !is_in_place);
        if mode == Some(wanted.mode) && is_placed {
            return Some(Way::Kept);
        }
        (!has_worktree).then_some(Way::Afresh(wanted))
    }
}

/// Whether the session can go on with no more rights than it had, as far as that can be known before.
pub(super) fn keeps_its_rights(again: &Again, session: &str) -> bool {
    way(again, session).is_some()
}

fn way(again: &Again, session: &str) -> Option<Way> {
    if again.is_limited == Some(true) {
        return None;
    }
    let wanted = Wanted {
        mode: again.mode.and_then(Mode::name)?,
        is_in_place: again.place == Place::App,
    };
    let path = job(again, session)?;
    if matches!(path.try_exists(), Ok(false)) {
        // Of one from the terminal nobody may have seen how it was started.
        let is_seen = again.place != Place::Terminal || again.is_limited.is_some();
        return is_seen.then_some(Way::Told(wanted));
    }
    read::<Job>(&path)?.way(wanted)
}

fn job(again: &Again, session: &str) -> Option<PathBuf> {
    Some(kept_in(again)?.join(format!("jobs/{}/state.json", &session[..SHORT])))
}

/// Where its Claude Code keeps everything.
fn kept_in(again: &Again) -> Option<PathBuf> {
    let own = || home_folder().map(|home| home.join(".claude"));
    again.config.clone().or_else(own)
}

/// Commands and subagents that still run, and what it has planned for later.
#[derive(Debug, Deserialize)]
struct InFlight {
    tasks: u64,
    queued: u64,
}

impl Claude<'_> {
    /// Has the session go on in the background with `prompt`. Claude Code gives it to a service of its own and ends.
    pub fn start(&self, prompt: &str) -> Result<Started, Why> {
        let wanted = match way(self.again, self.session).ok_or(Why::Rights)? {
            Way::Told(wanted) => Some(wanted),
            Way::Kept => None,
            Way::Afresh(wanted) => {
                // The conversation stays.
                if !self.does(&["rm", &self.session[..SHORT]]) {
                    return Err(Why::Rights);
                }
                Some(wanted)
            }
        };
        let flags = wanted.map(Wanted::flags).unwrap_or_default();
        let args = [&["--resume", self.session, "--bg"], &flags[..], &[prompt]].concat();
        let (is_well, said) = self.run(&args, STARTS_WITHIN).map_err(|e| {
            eprintln!("keelboard: {} didn't start: {e}", self.program.display());
            Why::Other
        })?;
        read_start(is_well, &said, self.session).inspect_err(|_| {
            let said: String = said.chars().take(500).collect();
            eprintln!("keelboard: `claude --bg` said: {}", plain(said.trim()));
        })
    }

    /// Takes away what [`Claude::start`] has begun by mistake.
    pub fn remove(&self, copy: &str) {
        if !self.does(&["rm", copy]) {
            eprintln!(
                "keelboard: the session {} was open, and a copy of it goes on: `claude rm {copy}` ends that",
                self.session
            );
        }
    }

    /// Ends the session in the background, so that it can be opened again. Its place in `claude agents` stays:
    /// `claude rm` would delete the worktree that it worked in, where the session goes on once it is opened.
    pub fn stop(&self) -> bool {
        self.does(&["stop", &self.session[..SHORT]])
    }

    fn does(&self, args: &[&str]) -> bool {
        let done = self.run(args, REPLIES_WITHIN);
        done.is_ok_and(|(is_well, _)| is_well)
    }

    /// Whether nothing is lost and nobody disturbed if it is stopped now. Not if Claude Code doesn't say so.
    pub fn can_be_ended(&self) -> bool {
        let listed = self.listed(REPLIES_WITHIN).unwrap_or_default();
        let mut own = running(&listed, self.session);
        let own = own.find(|one| one.kind.as_deref() == Some("background"));
        let is_at_rest = |one: &&Listed| matches!(one.status.as_deref(), Some("idle" | "waiting"));
        let Some(pid) = own.filter(is_at_rest).and_then(|one| one.pid) else {
            return false;
        };
        let process = kept_in(self.again).map(|kept| kept.join(format!("sessions/{pid}.json")));
        let process = process.and_then(|path| read::<Process>(&path));
        let job = job(self.again, self.session).and_then(|path| read::<Job>(&path));
        process.is_some_and(|process| process.unwatched && process.session_id == self.session)
            && job
                .and_then(|job| job.in_flight)
                .is_some_and(|left| left.tasks == 0 && left.queued == 0)
    }

    /// None if it doesn't say.
    pub fn now(&self) -> Option<Now> {
        Some(read_state(&self.listed(REPLIES_WITHIN)?, self.session))
    }

    /// Whether it runs in the background, and not where the owner has opened it.
    pub fn is_in_background(&self) -> bool {
        let listed = self.listed(REPLIES_AT_THE_START).unwrap_or_default();
        let mut own = running(&listed, self.session);
        own.any(|one| one.kind.as_deref() == Some("background"))
    }

    fn listed(&self, within: Duration) -> Option<Vec<Listed>> {
        let args = ["agents", "--json", "--all"];
        let (is_well, said) = self.run(&args, within).ok()?;
        serde_json::from_str(said.trim()).ok().filter(|_| is_well)
    }

    /// Asked only for the reason: a project can bring a sign-in of its own, and this doesn't know it.
    pub fn is_signed_out(&self) -> bool {
        let said = self.run(&["auth", "status"], REPLIES_WITHIN);
        said.is_ok_and(|(_, said)| said.contains(r#""loggedIn": false"#))
    }

    fn run(&self, args: &[&str], within: Duration) -> io::Result<(bool, String)> {
        let output = File::create(&self.output)?;
        let passed_on = PASSED_ON.into_iter();
        let passed_on = passed_on.filter_map(|name| Some((name, env::var_os(name)?)));
        let config = self.again.config.iter();
        let mut program = Command::new(&self.program);
        program
            .args(args)
            // The board can have been started by another session, with keys of that one.
            .env_clear()
            .envs(passed_on)
            .envs(config.map(|config| ("CLAUDE_CONFIG_DIR", config)))
            .current_dir(&self.again.folder)
            .stdin(Stdio::null())
            .stdout(output.try_clone()?)
            .stderr(output)
            // Whatever ends the board doesn't reach it.
            .process_group(0);
        let mut child = program.spawn()?;
        let until = Instant::now() + within;
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if Instant::now() > until {
                child.kill()?;
                child.wait()?;
                return Err(io::ErrorKind::TimedOut.into());
            }
            thread::sleep(LOOK_EVERY);
        };
        let mut said = Vec::new();
        File::open(&self.output)?.read_to_end(&mut said)?;
        Ok((
            status.success(),
            String::from_utf8_lossy(&said).into_owned(),
        ))
    }
}

fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// `backgrounded · 7c5dcf5d`, or why not, in the words of Claude Code 2.1.358.
fn read_start(is_well: bool, said: &str, session: &str) -> Result<Started, Why> {
    if !is_well {
        return Err(match said {
            said if said.contains("not trusted") => Why::Trust,
            said if said.contains("disabled by") => Why::Off,
            // To `bypassPermissions`, which the app lets one have without that.
            said if said.contains("accepting the disclaimer") => Why::Rights,
            _ => Why::Other,
        });
    }
    let id = said.split("backgrounded · ").nth(1);
    let id = id.and_then(|rest| rest.split_whitespace().next());
    match id {
        Some(id) if session.starts_with(id) => Ok(Started::Itself),
        Some(id) if id.len() == SHORT && id.bytes().all(|b| b.is_ascii_hexdigit()) => {
            Ok(Started::Copy(id.into()))
        }
        _ => Err(Why::Other),
    }
}

fn running<'a>(listed: &'a [Listed], session: &'a str) -> impl Iterator<Item = &'a Listed> {
    let is_own = move |one: &&Listed| one.session_id.as_deref() == Some(session);
    listed.iter().filter(is_own).filter(|one| one.pid.is_some())
}

fn read_state(listed: &[Listed], session: &str) -> Now {
    match running(listed, session).next() {
        None => Now::Closed,
        Some(one) if one.status.as_deref() == Some("waiting") => Now::WaitsForTheOwner,
        Some(one) if one.state.as_deref() == Some("blocked") => Now::Stuck,
        // Not by `state`, which is what a model makes of its last words.
        Some(one) if one.status.as_deref() == Some("idle") => Now::Rests,
        Some(_) => Now::Runs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "7c5dcf5d-1111-4222-8333-444455556666";

    #[test]
    fn what_claude_code_says_of_a_start_is_read_as_it_says_it() {
        let rest = "\n  claude agents             list sessions\n";
        for (is_well, said, read) in [
            (
                true,
                format!("backgrounded · 7c5dcf5d{rest}"),
                Ok(Started::Itself),
            ),
            (
                true,
                format!("Starting background service…\nnote: woke session 7c5dcf5d with its saved options (--model).\nbackgrounded · 7c5dcf5d · a name{rest}"),
                Ok(Started::Itself),
            ),
            (
                true,
                format!("note: session 7c5dcf5d is open in another Claude Code process, so this started a copy as a5005550.\nbackgrounded · a5005550{rest}"),
                Ok(Started::Copy("a5005550".into())),
            ),
            (true, "backgrounded · --help".into(), Err(Why::Other)),
            (true, "backgrounded · ".into(), Err(Why::Other)),
            (true, String::new(), Err(Why::Other)),
            (
                false,
                "Workspace not trusted. Run `claude` in /w once and accept the trust prompt, then retry.".into(),
                Err(Why::Trust),
            ),
            (
                false,
                "'--bg' is disabled by the 'disableAgentView' setting.".into(),
                Err(Why::Off),
            ),
            (
                false,
                "--bg with bypassPermissions requires accepting the disclaimer first. Run `claude --dangerously-skip-permissions` once interactively.".into(),
                Err(Why::Rights),
            ),
            (false, "backgrounded · 7c5dcf5d".into(), Err(Why::Other)),
        ] {
            assert_eq!(read_start(is_well, &said, ID), read, "{said}");
        }
    }

    #[test]
    fn a_session_goes_on_in_its_own_mode_or_not_at_all() {
        let wanted = Wanted {
            mode: "plan",
            is_in_place: false,
        };
        let way = |job: &str| serde_json::from_str::<Job>(job).unwrap().way(wanted);
        for (flags, more, expected) in [
            (r#""--permission-mode","plan""#, "", Some(Way::Kept)),
            (
                r#""--model","haiku","--permission-mode","plan""#,
                r#","worktreePath":"/w""#,
                Some(Way::Kept),
            ),
            (
                r#""--permission-mode","auto""#,
                "",
                Some(Way::Afresh(wanted)),
            ),
            // It has gone by the settings, which can say anything by now.
            (r#""--model","haiku""#, "", Some(Way::Afresh(wanted))),
            // It would go with what is kept.
            (r#""--model","haiku""#, r#","worktreePath":"/w""#, None),
            (r#""--tools","Read""#, "", None),
            (r#""--permission-mode","plan","--tools","Read""#, "", None),
            (r#""--dangerously-skip-permissions""#, "", None),
        ] {
            let job = format!(r#"{{"respawnFlags":[{flags}]{more}}}"#);
            assert_eq!(way(&job), expected, "{job}");
        }
        assert_eq!(way("{}"), None, "nobody says what is kept");
    }

    #[test]
    fn only_a_session_of_the_app_goes_on_in_its_own_folder_and_one_in_a_worktree_stays_there() {
        let [same, other] = ["plan", "auto"].map(|mode| vec!["--permission-mode", mode]);
        let own = |flags: &[&'static str]| [flags, &["--settings", IN_PLACE]].concat();
        let more = own(&["--permission-mode", "plan", "--model", "haiku"]);
        let foreign = [&same[..], &["--settings", r#"{"model":"haiku"}"#]].concat();
        let (kept, afresh) = (Some("kept"), Some("afresh"));
        // Of the app and of the terminal, and both once more in a worktree that `rm` would delete.
        for (flags, expected) in [
            (&own(&same), [kept, afresh, kept, None]),
            (&more, [kept, afresh, kept, None]),
            (&same, [afresh, kept, kept, kept]),
            (&own(&other), [afresh, afresh, None, None]),
            (&other, [afresh, afresh, None, None]),
            (&foreign, [None; 4]),
        ] {
            let places = [
                (true, None),
                (false, None),
                (true, Some("/w")),
                (false, Some("/w")),
            ];
            let ways = places.map(|(is_in_place, worktree)| {
                let job = serde_json::json!({ "respawnFlags": flags, "worktreePath": worktree });
                let job: Job = serde_json::from_value(job).unwrap();
                let mode = "plan";
                job.way(Wanted { mode, is_in_place }).map(|way| match way {
                    Way::Kept => "kept",
                    Way::Afresh(_) => "afresh",
                    Way::Told(_) => "told",
                })
            });
            assert_eq!(ways, expected, "{flags:?}");
        }
    }

    #[test]
    fn a_session_is_open_only_while_it_has_a_process() {
        let state = |more: &str| {
            let one =
                format!(r#"[{{"kind":"interactive"}},{{"sessionId":"{ID}","cwd":"/w"{more}}}]"#);
            read_state(&serde_json::from_str::<Vec<Listed>>(&one).unwrap(), ID)
        };
        for (more, now) in [
            (r#","state":"stopped""#, Now::Closed),
            (r#","state":"working""#, Now::Closed),
            (r#","pid":7,"status":"busy""#, Now::Runs),
            // A command that it has left running.
            (r#","pid":7,"status":"busy","state":"done""#, Now::Runs),
            (r#","pid":7,"status":"idle","state":"done""#, Now::Rests),
            (
                r#","pid":7,"status":"waiting","state":"blocked""#,
                Now::WaitsForTheOwner,
            ),
            (r#","pid":7,"status":"idle","state":"blocked""#, Now::Stuck),
        ] {
            assert_eq!(state(more), now, "{more}");
        }
        assert_eq!(read_state(&[], ID), Now::Closed);
    }
}
