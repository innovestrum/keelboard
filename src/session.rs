//! Which session of Claude Code a call comes from, and which ones there are (ADR-0026). The plugin's hooks, its MCP
//! server and the agent's shell are processes of their own, and each knows something else of the session: after
//! `/clear` the server still has the id that it was started with. What they have in common is the process of
//! Claude Code. So for each of those there is a file in `~/.keelboard/_sessions`, which the hooks write.
//!
//! Beside it is one that the MCP server keeps locked for as long as Claude Code runs. However that ends, the system
//! takes the lock away, and the session is gone: nobody has to say it, and nothing has to be sent again and again.

use std::collections::HashMap;
use std::fs::{self, DirBuilder, File, TryLockError};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::os::unix::process::parent_id;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::asker::{name, Said, MAX_THERE};
use crate::config::{home_folder, is_attended, is_in_background, plugin_project, plugin_waits};
use crate::project;
use crate::store::is_id;

/// No key of a project has a `_`.
const FOLDER: &str = "_sessions";
/// The ending of the note that a dialog is open.
const DIALOG: &str = "dialog";
/// In what Claude Code starts for a hook or its shell. Its MCP servers have it only from another Claude Code that
/// theirs was started in, so they must not go by it.
const CLAUDE: &str = "CLAUDE_PID";
/// In all that it starts.
const SESSION_ID: &str = "CLAUDE_CODE_SESSION_ID";
/// In what Claude Code starts: how it was started itself, and in its shell also with which program.
const ENTRYPOINT: &str = "CLAUDE_CODE_ENTRYPOINT";
const EXECPATH: &str = "CLAUDE_CODE_EXECPATH";
const CONFIG_DIR: &str = "CLAUDE_CONFIG_DIR";
/// In all that the desktop app starts: its own id for the session. What such a session starts has it as well.
const APP_SESSION: &str = "CLAUDE_CODE_HOST_SESSION_ID";
/// As long as Claude Code keeps a conversation, if nobody has set another time. Until then a session that is resumed
/// has its role, and an answer can wake it.
const KEPT: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// What is known of the session that a Claude Code is at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Session {
    pub id: String,
    /// The title that somebody has given it, or the name of the agent that it runs as.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The first one that was said in it. Its subagents may have others, and say them with each call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Said>,
    /// Its plugin has the hook that waits for the answers to its own asks. One from before doesn't say so.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub waits: bool,
    /// It was opened again, not in a terminal, and nobody has written in it since. Claude Code can keep what a hook
    /// brings it until somebody does.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_untouched: bool,
    /// One of the app that has gone on in the background, and hasn't been opened in the app since.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_copy: bool,
    /// Missing of a session at which nobody was, such as `claude -p`, and from an older plugin or program.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub again: Option<Again>,
    /// Its Claude Code is still there and has gone to another session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left_by: Option<LeftBy>,
}

/// How the owner went from one session to another in the same Claude Code. Nothing is said of `/branch`: there the
/// conversation goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum LeftBy {
    /// They are through with it.
    Clear,
    Resume,
}

/// What it takes to go on with a session once it is closed (ADR-0029). The board starts a program by it, so nothing
/// but the plugin's hooks may write it: no route and no ask.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Again {
    /// The one that Claude Code was opened in.
    pub folder: PathBuf,
    pub conversation: PathBuf,
    pub place: Place,
    /// It ran in this one. An update may have taken it away since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<PathBuf>,
    /// Where its Claude Code keeps everything, if not in `~/.claude`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<PathBuf>,
    /// As its last message or turn had it. Missing until there was one, and from an older plugin or program.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<Mode>,
    /// It was started with a flag that takes something away from it, and that would be gone in the background. Missing
    /// where nobody can say so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_limited: Option<bool>,
    /// The app's own id for it, by which a link opens it there (ADR-0031). As it was said: see [`Session::in_app`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_session: Option<String>,
}

/// What Claude Code lets a session do without asking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Mode {
    #[serde(alias = "manual")]
    Default,
    AcceptEdits,
    Plan,
    Auto,
    DontAsk,
    BypassPermissions,
    /// One that this program doesn't know. Claude Code says of a wrong one that all is well, and begins nothing.
    #[serde(other)]
    Unknown,
}

impl Mode {
    /// As `--permission-mode` takes it.
    pub fn name(self) -> Option<&'static str> {
        match self {
            Mode::Default => Some("default"),
            Mode::AcceptEdits => Some("acceptEdits"),
            Mode::Plan => Some("plan"),
            Mode::Auto => Some("auto"),
            Mode::DontAsk => Some("dontAsk"),
            Mode::BypassPermissions => Some("bypassPermissions"),
            Mode::Unknown => None,
        }
    }
}

/// Those with which a session may do less than without. Claude Code doesn't keep them with the conversation.
const LIMITS: [&str; 8] = [
    "--disallowedTools",
    "--disallowed-tools",
    "--tools",
    "--settings",
    "--setting-sources",
    "--strict-mcp-config",
    "--restricted",
    "--safe-mode",
];

/// Where the owner had a session open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Place {
    /// In the background too, if it wasn't the app's before.
    Terminal,
    App,
    Editor,
}

impl Again {
    /// For the hook of a session whose conversation is in that file.
    pub fn of_hook(conversation: &str, mode: Option<Mode>, event: Event) -> Option<Self> {
        if !is_attended() {
            return None;
        }
        let path = |name: &str| std::env::var_os(name).map(PathBuf::from);
        let place = match std::env::var(ENTRYPOINT).as_deref() {
            Ok("cli") | Err(_) => Place::Terminal,
            Ok("claude-desktop") => Place::App,
            Ok("claude-vscode") => Place::Editor,
            Ok(_) => return None,
        };
        let claude = Claude::of_command();
        let program = path(EXECPATH).or_else(|| match event {
            Event::Written => None,
            _ => claude?.program(),
        });
        // The app gives such flags to all of its sessions, for its own files, and in the background Claude Code keeps
        // those that it was given.
        let is_seen = place == Place::Terminal && !is_in_background();
        let is_limited = claude.filter(|_| is_seen).and_then(Claude::is_limited);
        let again = Again {
            folder: plugin_project()?.0,
            conversation: conversation.into(),
            place,
            program: program.filter(|path| path.is_absolute() && !is_runtime(path)),
            config: path(CONFIG_DIR).filter(|path| path.is_absolute()),
            mode,
            is_limited,
            app_session: std::env::var(APP_SESSION)
                .ok()
                .filter(|_| place == Place::App),
        };
        let is_whole = again.folder.is_absolute() && again.conversation.is_absolute();
        is_whole.then_some(again)
    }

    /// One of the app stays the app's while it goes on in the background.
    fn after(self, before: &Self) -> Self {
        let is_copy = before.place == Place::App && is_in_background();
        Again {
            place: if is_copy { before.place } else { self.place },
            program: self.program.or_else(|| before.program.clone()),
            // Not every hook is told it.
            mode: self.mode.or(before.mode),
            is_limited: self.is_limited.or(before.is_limited),
            app_session: match is_copy {
                true => before.app_session.clone(),
                false => self.app_session,
            },
            ..self
        }
    }
}

/// Claude Code can also be a script that one of these runs, and is found by its own name then.
fn is_runtime(program: &Path) -> bool {
    let name = program.file_name().and_then(|name| name.to_str());
    matches!(name, Some("node" | "bun" | "deno"))
}

/// What a hook knows of the session beside which one it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Event {
    /// It was opened again.
    Resumed,
    /// It took the place of one that was cleared.
    Cleared,
    /// Somebody has written in it, or it has had a turn all the same.
    Written,
    Other,
}

impl Event {
    fn leaves_by(self) -> Option<LeftBy> {
        match self {
            Event::Cleared => Some(LeftBy::Clear),
            Event::Resumed => Some(LeftBy::Resume),
            Event::Written | Event::Other => None,
        }
    }
}

impl Session {
    /// One of which only the id is known.
    pub fn of(id: &str) -> Self {
        Session {
            id: id.into(),
            name: None,
            role: None,
            waits: false,
            is_untouched: false,
            is_copy: false,
            again: None,
            left_by: None,
        }
    }

    /// The desktop app's own id for it, `local_` and a UUID, if it is one of the app's. The page makes a link of it, so
    /// anything else that stands there is none.
    pub fn in_app(&self) -> Option<&str> {
        let id = self.again.as_ref()?.app_session.as_deref()?;
        id.strip_prefix("local_").filter(|id| is_uuid(id))?;
        Some(id)
    }
}

pub(crate) fn is_uuid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(at, b)| match at {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// The Claude Code that has started this process, by its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Claude(u32);

impl Claude {
    /// For a hook, or a command in the agent's shell.
    pub fn of_command() -> Option<Self> {
        std::env::var(CLAUDE).ok()?.parse().ok().map(Claude)
    }

    /// For an MCP server, which Claude Code starts itself. Another client has none, though its number may have
    /// been that of a Claude Code.
    pub fn of_server() -> Option<Self> {
        std::env::var_os(SESSION_ID).map(|_| Claude(parent_id()))
    }

    pub fn session(self) -> Option<Session> {
        read(&folder()?.join(self.record()))
    }

    /// Notes at which session this one is now. A title may have been given since, and one that is resumed goes on
    /// with its role.
    pub fn is_at(
        self,
        id: &str,
        given: Option<&str>,
        again: Option<Again>,
        event: Event,
    ) -> io::Result<()> {
        let folder = folder().ok_or(io::ErrorKind::NotFound)?;
        make(&folder)?;
        let found = self.session();
        let mut before = found.clone();
        // Where it was open last. `before` can be one that is older and has its role.
        let last = known().remove(id).and_then(|last| last.again);
        if before.as_ref().is_none_or(|session| session.id != id) {
            // It can be resumed, and this file is another one's now.
            if let Some(mut left) = before.take() {
                left.left_by = event.leaves_by();
                write(&folder, &past(&left.id), &left)?;
            }
            // It may have been at several. A role that it has said in one of them is its role.
            let others = all(&folder).map(|(_, session)| session);
            let others = others.chain(read(&folder.join(past(id))));
            before = others
                .filter(|s| s.id == id)
                .max_by_key(|s| s.role.is_some());
            clear(&folder);
        }
        let place = again.as_ref().map(|again| again.place);
        let is_untouched = match (event, &found) {
            (Event::Written, _) => false,
            // A hook of the start can come after the first word.
            (_, Some(found)) if found.id == id => found.is_untouched,
            (event, _) => event == Event::Resumed && place.is_some_and(|p| p != Place::Terminal),
        };
        let again = match (again, last) {
            (Some(again), Some(last)) => Some(again.after(&last)),
            (again, last) => again.or(last),
        };
        let is_app = again
            .as_ref()
            .is_some_and(|again| again.place == Place::App);
        let new = Session {
            id: id.into(),
            name: given
                .and_then(name)
                .or_else(|| before.as_ref()?.name.clone()),
            // A script may go on with a session of the owner's for a moment.
            again,
            role: before.and_then(|before| before.role),
            waits: plugin_waits(),
            is_untouched,
            is_copy: is_app && is_in_background(),
            left_by: None,
        };
        if found.as_ref() == Some(&new) {
            // Its age says when the session was last heard of. Written again, it could undo what `says` has just
            // written.
            let record = File::options().write(true).open(folder.join(self.record()));
            return record?.set_modified(SystemTime::now());
        }
        write(&folder, &self.record(), &new)
    }

    /// Whether it was at the session `id` and has left it, which is closed by that.
    pub fn has_left(self, id: &str) -> bool {
        let is_elsewhere = self.session().is_some_and(|now| now.id != id);
        let left = || read(&folder()?.join(past(id)))?.left_by;
        is_elsewhere && left().is_some()
    }

    /// Notes the role that was said, if it is the first one of the session.
    pub fn says(self, role: &Said) -> io::Result<()> {
        match (folder(), self.session()) {
            (Some(folder), Some(session)) if session.role.is_none() => {
                let role = Some(role.clone());
                write(&folder, &self.record(), &Session { role, ..session })
            }
            _ => Ok(()),
        }
    }

    /// Hooks aren't told it, and the desktop app has one of its own that no `PATH` finds.
    fn program(self) -> Option<PathBuf> {
        if let Ok(program) = fs::read_link(format!("/proc/{}/exe", self.0)) {
            return Some(program);
        }
        // Elsewhere it is a name without its folder, which nobody takes for a program.
        Some(self.ps("comm=")?.trim().into())
    }

    fn ps(self, what: &str) -> Option<String> {
        let mut ps = Command::new("/bin/ps");
        let said = ps.args(["-ww", "-o", what, "-p", &self.0.to_string()]);
        Some(String::from_utf8_lossy(&said.output().ok()?.stdout).into_owned())
    }

    /// Also if only its prompt has such a word in it: then it is one session more that the owner opens by hand.
    /// `None` if its arguments can't be read.
    fn is_limited(self) -> Option<bool> {
        let args = fs::read(format!("/proc/{}/cmdline", self.0)).ok();
        let args = args.map(|args| String::from_utf8_lossy(&args).into_owned());
        let args = args.or_else(|| self.ps("args="))?;
        let words = args.split(|c: char| c == '\0' || c.is_whitespace());
        let mut words = words.filter(|word| !word.is_empty()).peekable();
        words.peek()?;
        Some(words.any(|word| LIMITS.contains(&word.split('=').next().unwrap_or(word))))
    }

    fn record(self) -> String {
        format!("{}.json", self.0)
    }

    fn lock(self) -> String {
        format!("{}.lock", self.0)
    }

    /// From now on, and until this process ends, the session of this Claude Code is there. Two servers of one
    /// Claude Code take turns.
    pub fn stays(self) {
        thread::spawn(move || {
            let held = self.hold();
            // A filesystem without locks: then no session is there for the others, and each has all of its role.
            while held.is_ok() {
                thread::park();
            }
        });
    }

    fn hold(self) -> io::Result<File> {
        let lock = lock_file(&self.lock())?;
        lock.lock()?;
        Ok(lock)
    }

    /// While what it returns is kept, the agent waits for the owner itself, and no hook does that for it.
    pub fn waits(self) -> io::Result<File> {
        let lock = lock_file(&self.wait())?;
        lock.lock_shared()?;
        Ok(lock)
    }

    pub fn is_waiting(self) -> bool {
        let lock = folder().and_then(|folder| File::open(folder.join(self.wait())).ok());
        lock.is_some_and(|lock| matches!(lock.try_lock(), Err(TryLockError::WouldBlock)))
    }

    fn wait(self) -> String {
        format!("{}.wait", self.0)
    }

    pub fn is_open(self) -> bool {
        folder().is_some_and(|folder| self.is_there(&folder))
    }

    fn is_there(self, folder: &Path) -> bool {
        let lock = File::open(folder.join(self.lock()));
        // Shared: those who look don't get in each other's way.
        lock.is_ok_and(|lock| matches!(lock.try_lock_shared(), Err(TryLockError::WouldBlock)))
    }
}

/// What was written down last about each session, also about those that are closed.
pub(crate) fn known() -> HashMap<String, Session> {
    let mut known: HashMap<String, (SystemTime, Session)> = HashMap::new();
    let files = folder().and_then(|folder| fs::read_dir(folder).ok());
    for file in files.into_iter().flatten().flatten() {
        let path = file.path();
        let is_record = path.extension().is_some_and(|end| end == "json");
        let at = file.metadata().and_then(|about| about.modified());
        let (true, Ok(at), Some(session)) = (is_record, at, read(&path)) else {
            continue;
        };
        if known
            .get(&session.id)
            .is_none_or(|(before, _)| *before < at)
        {
            known.insert(session.id.clone(), (at, session));
        }
    }
    known
        .into_iter()
        .map(|(id, (_, session))| (id, session))
        .collect()
}

/// Another one once a session has begun, or a Claude Code has gone to another session.
pub(crate) fn stamp() -> Option<SystemTime> {
    fs::metadata(folder()?).ok()?.modified().ok()
}

/// The sessions that run on this computer.
pub(crate) fn there() -> Vec<String> {
    let there = claudes().into_iter().filter(|seen| seen.is_open);
    there.map(|seen| seen.session).take(MAX_THERE).collect()
}

/// A Claude Code, and the session that it was at last.
#[derive(Debug, Clone)]
pub(crate) struct Seen {
    pub claude: Claude,
    pub session: String,
    pub is_open: bool,
    pub is_untouched: bool,
}

pub(crate) fn claudes() -> Vec<Seen> {
    let Some(folder) = folder() else {
        return Vec::new();
    };
    let seen = all(&folder).map(|(claude, session)| Seen {
        claude,
        session: session.id,
        is_open: claude.is_there(&folder),
        is_untouched: session.is_untouched,
    });
    seen.collect()
}

fn folder() -> Option<PathBuf> {
    Some(project::root(&home_folder()?).join(FOLDER))
}

fn make(folder: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(folder)
}

fn all(folder: &Path) -> impl Iterator<Item = (Claude, Session)> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    files.filter_map(|file| {
        let path = file.path();
        let claude = path.file_stem()?.to_str()?.parse().ok().map(Claude)?;
        let is_record = path.extension().is_some_and(|end| end == "json");
        is_record.then(|| Some((claude, read(&path)?))).flatten()
    })
}

/// Where a session's record is once its Claude Code is at another one.
fn past(id: &str) -> String {
    format!("past-{}.json", plain(id))
}

/// The id is another program's word, and may not lead out of the folder. What is named after it has a word in
/// front, or it could look like the number of a process.
fn plain(id: &str) -> String {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
    id.chars().filter(|c| is_plain(*c)).take(100).collect()
}

/// For the one hook that waits for the answers to what the session `id` has asked. `None` if another one does.
pub(crate) fn wait_alone(id: &str) -> io::Result<Option<File>> {
    let lock = lock_file(&format!("hook-{}.lock", plain(id)))?;
    match lock.try_lock() {
        Ok(()) => {
            // Or it would be cleared away as an old one.
            lock.set_modified(SystemTime::now())?;
            Ok(Some(lock))
        }
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// Why an ask of a hook is on the board without that hook. Those that wait from then on wait for it too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stays {
    /// The owner has put it off, and the session needn't hear that again: a hook has told it, or it has said so itself.
    PutOff,
    /// Nobody had touched it when its dialog ended.
    Untouched,
    /// The session was opened again, so its hook is gone. The end of the next turn takes it back if it has no answer.
    Orphaned,
}

impl Stays {
    /// The ask's id is the board's word. The file has nothing in it, and it outlives the board and the session.
    fn file(self, id: &str, ask: &str) -> Option<PathBuf> {
        let end = match self {
            Stays::PutOff => "off",
            Stays::Untouched => "open",
            Stays::Orphaned => "orphaned",
        };
        let name = is_id(ask).then(|| format!("{}.{ask}.{end}", plain(id)))?;
        Some(folder()?.join(name))
    }

    pub fn note(self, id: &str, ask: &str) -> io::Result<()> {
        let file = self.file(id, ask).ok_or(io::ErrorKind::NotFound)?;
        file.parent().map_or(Ok(()), make)?;
        File::create(file).map(drop)
    }

    /// Each hook at the end of a turn asks this, so what still counts isn't cleared away as old.
    pub fn is_noted(self, id: &str, ask: &str) -> bool {
        let file = self.file(id, ask);
        let file = file.and_then(|file| File::options().write(true).open(file).ok());
        file.is_some_and(|file| {
            let _ = file.set_modified(SystemTime::now());
            true
        })
    }

    /// Why it stays at the end of a turn too, if it does.
    pub fn of(id: &str, ask: &str) -> Option<Self> {
        let mut both = [Stays::PutOff, Stays::Untouched].into_iter();
        both.find(|stays| stays.is_noted(id, ask))
    }
}

/// Leaves something for the next hook on the same call of a tool, where the board may be away.
pub(crate) fn hand_on(id: &str, call: &str, said: &Value) -> io::Result<()> {
    let folder = folder().ok_or(io::ErrorKind::NotFound)?;
    make(&folder)?;
    fs::write(folder.join(handed_by(id, call)), said.to_string())
}

/// Once.
pub(crate) fn handed_on(id: &str, call: &str) -> Option<Value> {
    let file = folder()?.join(handed_by(id, call));
    let said = fs::read(&file).ok()?;
    let _ = fs::remove_file(file);
    serde_json::from_slice(&said).ok()
}

/// Notes the question at the end of the session's last message, by the id of its ask, and waits until no other hook of
/// the session is putting one up. The next one has its turn once the file is dropped.
pub(crate) fn asks_this(id: &str, ask: &str) -> io::Result<File> {
    let turn = File::open(note_question(id, ask)?)?;
    turn.lock()?;
    Ok(turn)
}

/// The owner has written since, or is through with that conversation.
pub(crate) fn asks_nothing(id: &str) -> io::Result<()> {
    note_question(id, "").map(drop)
}

fn note_question(id: &str, ask: &str) -> io::Result<PathBuf> {
    let folder = folder().ok_or(io::ErrorKind::NotFound)?;
    make(&folder)?;
    let file = folder.join(asked_by(id));
    fs::write(&file, ask)?;
    Ok(file)
}

/// Whether it is another one by now. Where nothing could be noted, that isn't known.
pub(crate) fn asks_another(id: &str, ask: &str) -> bool {
    let last = folder().and_then(|folder| fs::read(folder.join(asked_by(id))).ok());
    last.is_some_and(|last| last != ask.as_bytes())
}

/// A dialog in the chat, by a note that is there as long as the dialog is. The hook that has its questions on the board
/// goes by it: nothing else tells it that the chat has the answers.
pub(crate) struct Dialog {
    note: File,
    path: PathBuf,
}

impl Dialog {
    /// Two with the same questions at once have one note, as an end of either ends the asks of both.
    pub fn opens(id: &str, call: &str) -> io::Result<Self> {
        let path = Self::path(id, call)?;
        path.parent().map_or(Ok(()), make)?;
        let note = File::options().append(true).create(true).open(&path)?;
        Ok(Dialog { note, path })
    }

    /// The one that an earlier hook has noted. `None` if it is over by now.
    pub fn noted(id: &str, call: &str) -> io::Result<Option<Self>> {
        let path = Self::path(id, call)?;
        match File::open(&path) {
            Ok(note) => Ok(Some(Dialog { note, path })),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                // Unless nothing can be noted here: then this fails as well.
                Self::opens(id, call)?;
                fs::remove_file(path).map(|()| None)
            }
            Err(e) => Err(e),
        }
    }

    /// Also once the same questions are asked again.
    pub fn is_over(&self) -> bool {
        match (fs::metadata(&self.path), self.note.metadata()) {
            (Ok(there), Ok(own)) => (there.dev(), there.ino()) != (own.dev(), own.ino()),
            (Err(e), _) => e.kind() == io::ErrorKind::NotFound,
            _ => false,
        }
    }

    /// Once it is over: waits until the hook that has ended it is through, or gone.
    pub fn after_its_end(&self) {
        let _ = self.note.lock().and_then(|()| self.note.unlock());
    }

    fn path(id: &str, call: &str) -> io::Result<PathBuf> {
        let folder = folder().ok_or(io::ErrorKind::NotFound)?;
        Ok(folder.join(dialog_by(id, call)))
    }
}

/// Whether no dialog of this call is noted. Where nothing can be, that isn't known.
pub(crate) fn is_over(id: &str, call: &str) -> bool {
    Dialog::path(id, call).is_ok_and(|note| !note.exists())
}

/// The dialog of this call is over, or each one of the session. Whoever waits [for the end](Dialog::after_its_end) goes on
/// once the files are dropped.
pub(crate) fn dialogs_over(id: &str, call: Option<&str>) -> Vec<File> {
    let Some(folder) = folder() else {
        return Vec::new();
    };
    let names = match call {
        Some(call) => vec![dialog_by(id, call)],
        None => {
            let files = fs::read_dir(&folder).into_iter().flatten().flatten();
            let names = files.filter_map(|file| file.file_name().into_string().ok());
            let (start, end) = (format!("{}.", plain(id)), format!(".{DIALOG}"));
            let is_one = |name: &String| name.starts_with(&start) && name.ends_with(&end);
            names.filter(is_one).collect()
        }
    };
    let ended = names.iter().filter_map(|name| {
        let path = folder.join(name);
        let note = File::open(&path).ok();
        // Held before anybody can see that it is over.
        let _ = note.as_ref().map(File::try_lock);
        let _ = fs::remove_file(path);
        note
    });
    ended.collect()
}

/// Notes that a permission prompt waits in the session, by the id of its ask, and returns the tools that all of those are
/// about which nobody has answered yet.
pub(crate) fn prompts_for(id: &str, ask: &str, tool: &str) -> io::Result<Vec<String>> {
    let folder = folder().ok_or(io::ErrorKind::NotFound)?;
    make(&folder)?;
    let file = folder.join(prompted_by(id));
    // In one write: two prompts can come at once.
    let mut note = File::options().append(true).create(true).open(file)?;
    note.write_all(format!("{ask} {tool}\n").as_bytes())?;
    Ok(prompts(id).into_iter().map(|(_, tool)| tool).collect())
}

/// Those that wait, each as the id of its ask and the tool.
pub(crate) fn prompts(id: &str) -> Vec<(String, String)> {
    let noted = folder().and_then(|folder| fs::read_to_string(folder.join(prompted_by(id))).ok());
    let noted = noted.unwrap_or_default();
    let each = noted.lines().filter_map(|line| line.split_once(' '));
    each.map(|(ask, tool)| (ask.into(), tool.into())).collect()
}

/// The owner has answered them.
pub(crate) fn prompts_over(id: &str) -> io::Result<()> {
    let note = folder().map(|folder| folder.join(prompted_by(id)));
    match note.map(fs::remove_file) {
        Some(Err(e)) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn prompted_by(id: &str) -> String {
    format!("prompts-{}", plain(id))
}

fn asked_by(id: &str) -> String {
    format!("asks-{}", plain(id))
}

fn dialog_by(id: &str, call: &str) -> String {
    format!("{}.{}.{DIALOG}", plain(id), plain(call))
}

fn handed_by(id: &str, call: &str) -> String {
    format!("{}.{}.said", plain(id), plain(call))
}

fn lock_file(name: &str) -> io::Result<File> {
    let folder = folder().ok_or(io::ErrorKind::NotFound)?;
    make(&folder)?;
    File::create(folder.join(name))
}

/// Written beside and renamed: a reader finds the old one or the new one.
fn write(folder: &Path, record: &str, session: &Session) -> io::Result<()> {
    let beside = folder.join(format!(".{record}-{}", std::process::id()));
    fs::write(&beside, serde_json::to_vec(session)?)?;
    fs::rename(&beside, folder.join(record))
}

fn read(record: &Path) -> Option<Session> {
    serde_json::from_slice(&fs::read(record).ok()?).ok()
}

/// Takes away what is left of sessions that ended long ago.
fn clear(folder: &Path) {
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        let changed = file.metadata().and_then(|about| about.modified());
        let is_old = changed.is_ok_and(|at| at.elapsed().is_ok_and(|age| age > KEPT));
        let path = file.path();
        let claude = path
            .file_stem()
            .and_then(|name| name.to_str()?.parse().ok());
        // One that has been open for a week is still there.
        if is_old && !claude.is_some_and(|claude| Claude(claude).is_there(folder)) {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_a_process_that_nobody_can_look_at_it_is_not_said_that_it_has_no_limits() {
        assert_eq!(Claude(std::process::id()).is_limited(), Some(false));
        // No process has such a number.
        assert_eq!(Claude(4_100_000_000).is_limited(), None);
    }

    #[test]
    fn what_only_runs_claude_code_is_not_taken_for_it() {
        for (program, is_it) in [
            ("/usr/bin/node", false),
            ("/opt/homebrew/bin/bun", false),
            ("/home/x/.local/share/claude/versions/2.1.358", true),
            (
                "/Users/x/Library/Application Support/Claude/a/claude.app/Contents/MacOS/claude",
                true,
            ),
        ] {
            assert_eq!(!is_runtime(Path::new(program)), is_it, "{program}");
        }
    }
}
