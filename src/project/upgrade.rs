//! Bringing the board in use to another program (ADR-0027). Its data are never moved, replaced or put back, so no
//! older data can end up over newer. The new program first shows on a copy that it can open them, and an old one that
//! comes back gets the data as they are then.

use std::env;
use std::fmt::Display;
use std::fs::{self, File, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{self, Child, Command, Stdio};
use std::time::Duration;

use thiserror::Error;

use super::{all, make_private, the_board, turn, ConnectError, Project, Record};
use super::{StartError, Started, StopError};
use crate::access::ACCESS_FILE;
use crate::archive::{self, copy_database};
use crate::client::doctor::{first_in, plugin_folder};
use crate::client::text::shown;
use crate::config::{DB_FILE, PORT, PROJECT_NAME};
use crate::data_dir::{self, DirLock};

const PROGRAM: &str = "keelboard";
/// The one that ran until now.
const BEFORE: &str = "keelboard.before";
const NEXT: &str = ".keelboard.new";
/// `get.sh` puts them beside a program.
const LICENCES: &str = "keelboard-LICENSES.txt";
const NEXT_LICENCES: &str = ".keelboard-LICENSES.new";
/// In the board's own folder: the copy, and all that the new program does with it.
const TRIAL: &str = ".trial";
/// A large board is backed up, read back and migrated in it.
const OPENS_WITHIN: Duration = Duration::from_secs(10 * 60);

/// What runs now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upgraded {
    pub program: PathBuf,
    /// None if it was the same program.
    pub before: Option<PathBuf>,
    /// The database has changed with it, and the one before can't open it any more.
    pub has_migrated: bool,
    /// The store makes one before it migrates (ADR-0013). For the keys there is none.
    pub has_backup: bool,
    /// The projects whose own boards run too. They go on with the program that they were started with.
    pub others: Vec<PathBuf>,
}

#[derive(Debug, Error)]
pub enum UpgradeError {
    #[error("there is no board for all projects yet: `keelboard start` makes one")]
    NoBoard,
    #[error("{0} is not there, or it is only a link. Install keelboard there first: that is the program that this replaces")]
    NoProgram(String),
    #[error("a session here starts {0}, and this replaces the program in ~/.local/bin. Remove that one, or change the PATH. Nothing was changed")]
    OtherFirst(String),
    #[error("{0}. Nothing was changed")]
    Turn(ConnectError),
    #[error("{path}: {source}. Nothing was changed")]
    File { path: String, source: io::Error },
    #[error("the new program can't open this board: {0}. Nothing was changed")]
    Unfit(StartError),
    #[error("{0} runs elsewhere, such as in Docker, where the image is the program: https://github.com/innovestrum/keelboard/blob/main/docs/run.md#upgrade. Nothing was changed")]
    Elsewhere(String),
    #[error("{0}. No program was changed. If the board ends after all, `keelboard start` brings it back")]
    Stop(StopError),
    #[error("the new program didn't start: {0}. The one before runs again, on the same data")]
    WentBack(StartError),
    #[error("the board is off, and all its data are there. The new program didn't start: {why}. Going back didn't help: {other}. The {in_place} one is in its place now. Mend what it says, then `keelboard start`")]
    Off {
        in_place: &'static str,
        why: StartError,
        other: StartError,
    },
    #[error("the new program is in its place and still starting. The board's log says how far it is: {0}")]
    Slow(String),
    #[error("the new program didn't start: {why}. The one before is in its place again and still starting. The board's log says how far it is: {log}")]
    SlowlyBack { why: StartError, log: String },
}

/// Puts `new` in the place of the program in `~/.local/bin` and starts the board for all projects with it. `say` gets
/// what comes next, for whoever finds it interrupted.
pub fn upgrade(new: &Path, say: impl Fn(&str)) -> Result<Upgraded, UpgradeError> {
    let programs = Programs::here()?;
    let board = the_board().ok_or(UpgradeError::NoBoard)?;
    // Held to the end: a session that opens meanwhile starts nothing, and a second upgrade waits.
    let held = turn(&board.dir).map_err(UpgradeError::Turn)?;
    let board = board.as_written().unwrap_or(board);
    if !board.is_ours() {
        return Err(UpgradeError::Elsewhere(board.whose()));
    }

    say("Trying the new program on a copy of the board's data. The board goes on meanwhile.");
    let is_new = programs.stage(new)?;
    let tried = board.try_out(&programs.at(NEXT), &held);
    let stopped = tried.map_err(UpgradeError::Unfit).and_then(|()| {
        say("It opens them. Now the board starts again with it. If this ends halfway, `keelboard start` goes on from there.");
        board.stop_in_turn(&held).map_err(UpgradeError::Stop)
    });
    if stopped.is_err() || !is_new {
        programs.unstage();
    }
    stopped?;

    let swapped = match is_new {
        true => programs.bring_licences(new).and_then(|()| programs.swap()),
        false => Ok(()),
    };
    if let Err(e) = swapped {
        return Err(programs.go_back(&board, programs.failed(e), None));
    }
    let program = programs.at(PROGRAM);
    let schemas = board.schemas();
    let started = at("start").map_err(StartError::Program);
    match started.and_then(|()| board.open_with(&program)) {
        Err(why) if is_new => Err(programs.go_back(&board, why, Some(schemas))),
        Err(why) => Err(programs.go_back(&board, why, None)),
        Ok(Started::Slowly) => Err(UpgradeError::Slow(shown(&board.log_path()))),
        Ok(_) => {
            let now = board.schemas();
            Ok(Upgraded {
                program,
                before: is_new.then(|| programs.at(BEFORE)),
                has_migrated: now != schemas,
                has_backup: now[0] != schemas[0],
                others: board.others(),
            })
        }
    }
}

type Schemas = [Option<i64>; 2];

/// Ends the try if this process is killed before that: the old program may know nothing of it. A process of its own,
/// which notices when nobody has the other end of its input any more. It holds the board's lock as well, so that nobody
/// begins another try before it has deleted this one.
struct Watch(Child);

const WATCH: &str = r#"
pid=
while read -r said; do [ "$said" != done ] || exit 0; pid=$said; done
if [ -n "$pid" ]; then
    kill "$pid"; n=0
    while kill -0 "$pid" && [ $((n += 1)) -lt 100 ]; do sleep 0.1; done
fi
rm -rf "$1""#;

impl Watch {
    fn over(trial: &Path, held: &DirLock) -> io::Result<Self> {
        let mut watch = Command::new("/bin/sh");
        watch.args(["-c", WATCH, "sh"]).arg(trial);
        watch.stdin(Stdio::piped()).stdout(held.also_for()?);
        // Ctrl-C ends the upgrade, and not this.
        watch.stderr(Stdio::null()).process_group(0);
        watch.spawn().map(Watch)
    }

    /// Waits for it. If the try isn't over it ends that first, because its input closes here.
    fn end(mut self, is_over: bool) -> io::Result<()> {
        if is_over {
            self.say("done")?;
        }
        self.0.wait().map(drop)
    }

    /// The number of the board to end, and at last `done`.
    fn say(&mut self, what: impl Display) -> io::Result<()> {
        let input = self.0.stdin.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        writeln!(input, "{what}")
    }
}

/// Fails or ends the process where `tests/upgrade.rs` says so. Not in a release.
fn at(step: &str) -> io::Result<()> {
    let wanted = match cfg!(debug_assertions) {
        true => env::var("KEELBOARD_TEST_UPGRADE").unwrap_or_default(),
        false => return Ok(()),
    };
    match wanted.split_once(':') {
        Some(("fail", at)) if at == step => Err(io::Error::other(format!("a test, at {step}"))),
        // As a kill does: nothing is tidied up.
        Some(("kill", at)) if at == step => process::exit(137),
        _ => Ok(()),
    }
}

/// `~/.local/bin`, where the plugin finds the program.
struct Programs(PathBuf);

impl Programs {
    fn here() -> Result<Self, UpgradeError> {
        let folder = plugin_folder().ok_or(UpgradeError::Turn(ConnectError::NoHome))?;
        let programs = Programs(folder);
        let program = programs.at(PROGRAM);
        if !fs::symlink_metadata(&program).is_ok_and(|about| about.is_file()) {
            return Err(UpgradeError::NoProgram(shown(&program)));
        }
        let path = env::var_os("PATH").unwrap_or_default();
        match first_in(env::split_paths(&path)) {
            Some(first) if fs::canonicalize(&program).ok().as_ref() != Some(&first) => {
                Err(UpgradeError::OtherFirst(shown(&first)))
            }
            _ => Ok(programs),
        }
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn failed(&self, source: io::Error) -> StartError {
        let path = shown(&self.at(PROGRAM));
        StartError::File { path, source }
    }

    /// Copies `new` beside the program, and says whether it is another one.
    fn stage(&self, new: &Path) -> Result<bool, UpgradeError> {
        let next = self.at(NEXT);
        if new.file_name() == next.file_name() {
            let source = io::Error::other("an upgrade deletes a file of this name. Move it first");
            let path = shown(new);
            return Err(UpgradeError::File { path, source });
        }
        let staged = || {
            at("stage")?;
            self.unstage();
            fs::copy(new, &next)?;
            fs::set_permissions(&next, Permissions::from_mode(0o755))?;
            File::open(&next)?.sync_all()?;
            Ok(fs::read(&next)? != fs::read(self.at(PROGRAM))?)
        };
        staged().map_err(|source| {
            self.unstage();
            let path = shown(new);
            UpgradeError::File { path, source }
        })
    }

    fn unstage(&self) {
        let _ = fs::remove_file(self.at(NEXT));
        let _ = fs::remove_file(self.at(NEXT_LICENCES));
    }

    /// Before the program, as `get.sh` does it: none is ever there without them. One that was built here has none.
    fn bring_licences(&self, new: &Path) -> io::Result<()> {
        let (theirs, ours) = (new.with_file_name(LICENCES), self.at(LICENCES));
        let is_same = || fs::canonicalize(&theirs).ok() == fs::canonicalize(&ours).ok();
        if theirs.is_file() && !is_same() {
            let beside = self.at(NEXT_LICENCES);
            fs::copy(&theirs, &beside)?;
            fs::rename(&beside, &ours)?;
        }
        at("licences")
    }

    /// Puts the staged one in, and keeps the one that was there. At every moment a whole program is in its place.
    fn swap(&self) -> io::Result<()> {
        at("keep")?;
        let (program, before) = (self.at(PROGRAM), self.at(BEFORE));
        match fs::remove_file(&before) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => link(&program, &before)?,
        }
        at("swap")?;
        fs::rename(self.at(NEXT), &program)?;
        // The new one is in, whatever this says. Without it a power loss could bring the old one back.
        let _ = data_dir::sync(&self.0);
        Ok(())
    }

    /// Puts the one that was there in again, and stages the new one.
    fn swap_back(&self) -> io::Result<()> {
        let program = self.at(PROGRAM);
        self.unstage();
        link(&program, &self.at(NEXT))?;
        at("back")?;
        fs::rename(self.at(BEFORE), &program)?;
        let _ = data_dir::sync(&self.0);
        Ok(())
    }

    /// The one that was there gets the data as they are now. If the new one has migrated them, it refuses them and
    /// changes nothing. `swapped` has the schemas from before the start of the new one, if that is in its place.
    fn go_back(&self, board: &Project, why: StartError, swapped: Option<Schemas>) -> UpgradeError {
        let off = |in_place, why, other| UpgradeError::Off {
            in_place,
            why,
            other,
        };
        if swapped.is_some() {
            if let Err(e) = self.swap_back() {
                self.unstage();
                return off("new", why, self.failed(e));
            }
        }
        let started = at("restart").map_err(StartError::Program);
        let started = started.and_then(|()| board.open_with(&self.at(PROGRAM)));
        let has_migrated = swapped.is_some_and(|before| board.schemas() != before);
        let failed = match started {
            Ok(Started::Slowly) => UpgradeError::SlowlyBack {
                log: shown(&board.log_path()),
                why,
            },
            Ok(_) => UpgradeError::WentBack(why),
            // Only the new one is known to open these data.
            Err(other) if has_migrated && self.swap().is_ok() => off("new", why, other),
            Err(other) => off("old", why, other),
        };
        self.unstage();
        failed
    }
}

fn link(from: &Path, to: &Path) -> io::Result<()> {
    // Some filesystems have no links.
    fs::hard_link(from, to).or_else(|_| fs::copy(from, to).map(drop))
}

impl Project {
    /// Whether `program` opens a copy of the data as it would the data themselves, with a door that nobody knows.
    fn try_out(&self, program: &Path, held: &DirLock) -> Result<(), StartError> {
        let file = |e| self.failed(e);
        self.end_trial(held).map_err(file)?;
        let trial = self.trial();
        let mut watch = Watch::over(&trial.dir, held).map_err(file)?;
        let tried = self.copy_to(&trial).map_err(file).and_then(|()| {
            at("try").map_err(file)?;
            let mut launched = trial.launch(program)?;
            watch.say(launched.board.id()).map_err(file)?;
            let started = launched.opens(OPENS_WITHIN)?;
            at("tried").map_err(file)?;
            if started == Started::Slowly {
                let _ = launched.board.kill();
                let _ = launched.board.wait();
                let minutes = OPENS_WITHIN.as_secs() / 60;
                return Err(StartError::Ended(format!("not within {minutes} minutes")));
            }
            Ok(())
        });
        let ended = self.end_trial(held);
        watch.end(ended.is_ok()).map_err(file)?;
        ended.map_err(file)?;
        tried.and_then(|()| at("stop").map_err(file))
    }

    /// With none of the settings that lead out of the copy: another door, a folder for backups.
    fn trial(&self) -> Project {
        let own = self.record.settings.get(PROJECT_NAME);
        let own = own.map(|name| (PROJECT_NAME.to_owned(), name.clone()));
        let mut record = Record::new(self.record.project.clone());
        record.settings = own.into_iter().chain([(PORT.into(), "0".into())]).collect();
        let dir = self.dir.join(TRIAL);
        Project { dir, record }
    }

    /// Files that asks name aren't in it: a board opens without them.
    fn copy_to(&self, trial: &Project) -> io::Result<()> {
        at("copy")?;
        make_private(&trial.data())?;
        for name in [DB_FILE, ACCESS_FILE] {
            let from = self.data().join(name);
            if from.exists() {
                copy_database(&from, &trial.data().join(name)).map_err(io::Error::other)?;
            }
        }
        Ok(())
    }

    /// Also what one has left that ended together with the computer: the copy holds texts and keys.
    pub(super) fn end_trial(&self, held: &DirLock) -> io::Result<()> {
        let trial = self.trial();
        if !trial.dir.exists() {
            return Ok(());
        }
        trial.stop_in_turn(held).map_err(io::Error::other)?;
        at("end")?;
        fs::remove_dir_all(&trial.dir)
    }

    fn open_with(&self, program: &Path) -> Result<Started, StartError> {
        self.launch(program)?.opens(OPENS_WITHIN)
    }

    /// Of its two databases. None for one that isn't there, or can't be read right now.
    fn schemas(&self) -> Schemas {
        [DB_FILE, ACCESS_FILE].map(|name| {
            let db = archive::open(&self.data().join(name)).ok()?;
            let schema = db.pragma_query_value(None, "user_version", |row| row.get(0));
            schema.ok()
        })
    }

    fn others(&self) -> Vec<PathBuf> {
        let (boards, _) = all(self.dir.parent().unwrap_or(&self.dir));
        let others = boards.into_iter().filter(|board| {
            !board.is_the_board() && board.is_ours() && !board.record.off && board.is_running()
        });
        others.map(|board| board.folder().to_owned()).collect()
    }
}
