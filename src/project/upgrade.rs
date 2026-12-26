//! Bringing the board in use to another program (ADR-0027). Its data are never moved, replaced or put back, so no
//! older data can end up over newer. The new program first shows on a copy that it can open them, and an old one that
//! comes back gets the data as they are then.

use std::env;
use std::fs::{self, File, Permissions};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process;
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
    #[error("{0}. No program was changed")]
    Stop(StopError),
    #[error("the new program didn't start: {0}. The one before runs again, on the same data")]
    WentBack(StartError),
    #[error("the board is off, and all its data are there. The program in {program} didn't start: {why}. Going back didn't help: {other}. Mend what the first one says, then `keelboard start`")]
    Off {
        program: String,
        why: StartError,
        other: StartError,
    },
    #[error("the new program, {program}, is still starting. Its log says how far it is: {log}")]
    Slow { program: String, log: String },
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
        return Err(UpgradeError::Stop(StopError::Elsewhere(board.whose())));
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
        return Err(programs.go_back(&board, programs.failed(e), false));
    }
    let program = programs.at(PROGRAM);
    let schemas = board.schemas();
    let started = at("start").map_err(StartError::Program);
    match started.and_then(|()| board.open_with(&program)) {
        Err(why) => Err(programs.go_back(&board, why, is_new)),
        Ok(Started::Slowly) => Err(UpgradeError::Slow {
            program: shown(&program),
            log: shown(&board.log_path()),
        }),
        Ok(_) => Ok(Upgraded {
            program,
            before: is_new.then(|| programs.at(BEFORE)),
            has_migrated: board.schemas() != schemas,
            others: board.others(),
        }),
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
    }

    /// Before the program, as `get.sh` does it: none is ever there without them. One that was built here has none.
    fn bring_licences(&self, new: &Path) -> io::Result<()> {
        let (theirs, ours) = (new.with_file_name(LICENCES), self.at(LICENCES));
        let is_same = || fs::canonicalize(&theirs).ok() == fs::canonicalize(&ours).ok();
        match theirs.is_file() && !is_same() {
            true => fs::copy(&theirs, &ours).map(drop),
            false => Ok(()),
        }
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
    /// changes nothing.
    fn go_back(&self, board: &Project, why: StartError, swapped: bool) -> UpgradeError {
        let back = match swapped {
            true => self.swap_back().map_err(|e| (self.failed(e), false)),
            false => Ok(()),
        };
        let started = back.and_then(|()| {
            let started = at("restart").map_err(StartError::Program);
            let started = started.and_then(|()| board.open_with(&self.at(PROGRAM)));
            started.map_err(|e| (e, swapped))
        });
        let Err((other, is_back)) = started else {
            self.unstage();
            return UpgradeError::WentBack(why);
        };
        // Only the new one is known to open these data.
        if is_back && self.swap().is_err() {
            eprintln!("keelboard: the new program is in {}", shown(&self.at(NEXT)));
        } else {
            self.unstage();
        }
        UpgradeError::Off {
            program: shown(&self.at(PROGRAM)),
            why,
            other,
        }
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
        let tried = self.copy_for_trial().map_err(file).and_then(|trial| {
            at("try").map_err(file)?;
            let (started, mut board) = trial.launch(program, OPENS_WITHIN)?;
            at("tried").map_err(file)?;
            if started == Started::Slowly {
                let _ = board.kill().and_then(|()| board.wait());
                let minutes = OPENS_WITHIN.as_secs() / 60;
                return Err(StartError::Ended(format!("not within {minutes} minutes")));
            }
            Ok(())
        });
        let ended = self.end_trial(held).and_then(|()| at("stop"));
        tried.and(ended.map_err(file))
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
    fn copy_for_trial(&self) -> io::Result<Project> {
        at("copy")?;
        let trial = self.trial();
        make_private(&trial.data())?;
        for name in [DB_FILE, ACCESS_FILE] {
            let from = self.data().join(name);
            if from.exists() {
                copy_database(&from, &trial.data().join(name)).map_err(io::Error::other)?;
            }
        }
        Ok(trial)
    }

    /// Also what an upgrade that was killed has left: the copy holds texts and keys, and its board may run.
    pub(super) fn end_trial(&self, held: &DirLock) -> io::Result<()> {
        let trial = self.trial();
        if !trial.dir.exists() {
            return Ok(());
        }
        trial.stop_in_turn(held).map_err(io::Error::other)?;
        fs::remove_dir_all(&trial.dir)
    }

    fn open_with(&self, program: &Path) -> Result<Started, StartError> {
        let (started, _) = self.launch(program, OPENS_WITHIN)?;
        Ok(started)
    }

    /// Of its two databases. None for one that isn't there, or can't be read right now.
    fn schemas(&self) -> [Option<i64>; 2] {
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
