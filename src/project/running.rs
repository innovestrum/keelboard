//! Starting and stopping the board of a project (ADR-0022). It goes on when whoever started it has ended.

use std::env;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use thiserror::Error;

use super::Project;
use crate::client::text::shown;
use crate::config::Config;
use crate::data_dir::{BoardLock, DirLock, Seen};
use crate::server::LISTENING;

const LOG: &str = "board.log";
/// A board writes a few lines for each start.
const FULL_LOG: u64 = 1 << 20;
/// A board is up in a fraction of a second, unless it has a backup to make first. A session waits for this.
const UP_WITHIN: Duration = Duration::from_secs(5);
const LOOK_EVERY: Duration = Duration::from_millis(20);
/// Beside what the board gives its last requests.
const DOWN_WITHIN: Duration = Duration::from_secs(5);
const LONGEST_DRAIN: Duration = Duration::from_secs(60 * 60);
/// All that a board has from the session that starts it, and a session that the board wakes from the board. The rest can
/// hold keys to other services. Without the user's name Claude Code doesn't find its sign-in on a Mac.
pub(crate) const PASSED_ON: [&str; 5] = ["HOME", "PATH", "TMPDIR", "TZ", "USER"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Started {
    Now,
    /// It runs, or somebody else is starting it.
    Before,
    /// Nothing is wrong, but it takes longer than anybody waits here.
    Slowly,
    /// It isn't ours to start.
    Elsewhere,
}

#[derive(Debug, Error)]
pub enum StartError {
    #[error("{path}: {source}")]
    File { path: String, source: io::Error },
    #[error("the program could not be started: {0}")]
    Program(io::Error),
    /// The last line of its log.
    #[error("{0}")]
    Ended(String),
    #[error("a board that somebody has started by hand, on port {0}, has the data of this project. `keelboard stop` ends it")]
    OtherPort(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    Now,
    Before,
}

#[derive(Debug, Error)]
pub enum StopError {
    #[error("{0} runs elsewhere, such as in Docker, and is stopped there")]
    Elsewhere(String),
    #[error("the board is being started or stopped right now. Try it again")]
    Busy,
    #[error("the board is still starting, or its folder is on a filesystem without locks, and then it can't be told which process it is. Try it again in a moment")]
    Starting,
    #[error("process {0}, the board, could not be stopped")]
    StillThere(u32),
}

impl Project {
    /// Whether the project's board is there, at the port that a caller goes to. Another program may have that
    /// port otherwise. Where it can't be found out, it is said to be.
    pub fn is_running(&self) -> bool {
        match BoardLock::look(&self.data()) {
            Ok(Seen::Open { port, .. }) => self.has_port(port),
            Ok(_) => false,
            Err(_) => true,
        }
    }

    fn has_port(&self, port: u16) -> bool {
        self.ports().first() == Some(&port)
    }

    /// Starts the board if it doesn't run, and waits until it answers.
    pub fn start(&self) -> Result<Started, StartError> {
        // Two sessions that open at once, or a change of the settings, which ends with a start.
        let turn = DirLock::exclusive(&self.dir).map_err(|e| self.failed(e))?;
        let Some(held) = turn else {
            return Ok(Started::Before);
        };
        // It may have been changed or disconnected before that.
        match self.as_written() {
            Some(now) if !now.record.off => now.start_in_turn(&held),
            _ => Ok(Started::Elsewhere),
        }
    }

    pub(super) fn failed(&self, source: io::Error) -> StartError {
        let path = shown(&self.dir);
        StartError::File { path, source }
    }

    pub(super) fn start_in_turn(&self, held: &DirLock) -> Result<Started, StartError> {
        if !self.is_ours() {
            return Ok(Started::Elsewhere);
        }
        if let Err(e) = self.end_trial(held) {
            eprintln!("keelboard: what is left of an upgrade: {e}");
        }
        match BoardLock::look(&self.data()) {
            Ok(Seen::Open { port, .. }) if !self.has_port(port) => {
                return Err(StartError::OtherPort(port));
            }
            Ok(Seen::Open { .. }) => return Ok(Started::Before),
            Ok(Seen::Starting) => return Ok(Started::Slowly),
            // If one is there all the same, this one finds its port taken.
            Ok(Seen::Nobody) | Err(_) => {}
        }
        let program = env::current_exe().map_err(StartError::Program)?;
        self.launch(&program)?.opens(UP_WITHIN)
    }

    /// Starts `program` as the board.
    pub(super) fn launch(&self, program: &Path) -> Result<Launched, StartError> {
        let file = |source| self.failed(source);
        let settings = self.for_the_board();
        let settings = settings.ok_or_else(|| file(io::ErrorKind::InvalidFilename.into()))?;
        let (log, from) = self.log().map_err(file)?;
        let mut board = Command::new(program);
        let known = PASSED_ON.into_iter();
        let known = known.filter_map(|name| Some((name, env::var_os(name)?)));
        board
            .env_clear()
            .envs(known)
            .envs(settings)
            .current_dir(&self.dir)
            .stdin(Stdio::null())
            .stdout(log.try_clone().map_err(file)?)
            .stderr(log.try_clone().map_err(file)?)
            // Whatever ends the session's processes together doesn't reach it.
            .process_group(0);
        let board = board.spawn().map_err(StartError::Program)?;
        Ok(Launched { board, log, from })
    }

    /// The log, and where in it the next start begins.
    fn log(&self) -> io::Result<(File, u64)> {
        let mut options = OpenOptions::new();
        let log = options.read(true).append(true).create(true);
        let log = log.open(self.dir.join(LOG))?;
        if log.metadata()?.len() > FULL_LOG {
            log.set_len(0)?;
        }
        let from = log.metadata()?.len();
        Ok((log, from))
    }

    pub fn log_path(&self) -> PathBuf {
        self.dir.join(LOG)
    }

    /// Ends the board as `docker stop` does, and waits until its data is free.
    pub fn stop(&self) -> Result<Stopped, StopError> {
        match DirLock::exclusive(&self.dir) {
            Ok(Some(held)) => self.stop_in_turn(&held),
            _ => Err(StopError::Busy),
        }
    }

    pub(super) fn stop_in_turn(&self, _held: &DirLock) -> Result<Stopped, StopError> {
        let Some(settings) = self.for_the_board() else {
            return Err(StopError::Elsewhere(self.whose()));
        };
        let data = self.data();
        let pid = match BoardLock::look(&data) {
            // In a container a board is process 1, and here that is the system itself.
            Ok(Seen::Open { pid: 0 | 1, .. }) => {
                return Err(StopError::Elsewhere(self.whose()));
            }
            Ok(Seen::Open { pid, .. }) => pid,
            Ok(Seen::Starting) | Err(_) => return Err(StopError::Starting),
            Ok(Seen::Nobody) => return Ok(Stopped::Before),
        };
        // The standard library can end only its own children.
        let mut kill = Command::new("/bin/sh");
        kill.args([
            "-c",
            "kill -TERM \"$1\" 2>/dev/null",
            "sh",
            &pid.to_string(),
        ]);
        if !kill.status().is_ok_and(|done| done.success()) {
            return Err(StopError::StillThere(pid));
        }
        let drain = Config::from_vars(settings).unwrap_or_default().drain;
        let until = Instant::now() + drain.min(LONGEST_DRAIN) + DOWN_WITHIN;
        while !matches!(BoardLock::look(&data), Ok(Seen::Nobody)) {
            if Instant::now() > until {
                return Err(StopError::StillThere(pid));
            }
            thread::sleep(LOOK_EVERY);
        }
        Ok(Stopped::Now)
    }
}

/// A board that has just been started.
pub(super) struct Launched {
    pub board: Child,
    log: File,
    /// Where in the log it begins.
    from: u64,
}

impl Launched {
    /// Gives it that long to open its door.
    pub(super) fn opens(&mut self, within: Duration) -> Result<Started, StartError> {
        let Launched { board, log, from } = self;
        came_up(board, within, || said_since(log, *from))
    }
}

fn came_up(
    board: &mut Child,
    within: Duration,
    mut said: impl FnMut() -> String,
) -> Result<Started, StartError> {
    let until = Instant::now() + within;
    while Instant::now() < until {
        // Asked before the log is read, so that its last words are in there.
        let has_ended = matches!(board.try_wait(), Ok(Some(_)) | Err(_));
        let said = said();
        if said.contains(LISTENING) && !has_ended {
            return Ok(Started::Now);
        }
        if has_ended {
            let last = said.lines().rfind(|line| !line.trim().is_empty());
            let last = last.unwrap_or("the board ended without a word");
            let last = last.strip_prefix("keelboard: ").unwrap_or(last);
            return Err(StartError::Ended(last.to_owned()));
        }
        thread::sleep(LOOK_EVERY);
    }
    Ok(Started::Slowly)
}

fn said_since(log: &mut File, from: u64) -> String {
    let mut said = Vec::new();
    let read = log.seek(SeekFrom::Start(from));
    let _ = read.and_then(|_| log.read_to_end(&mut said));
    String::from_utf8_lossy(&said).into_owned()
}
