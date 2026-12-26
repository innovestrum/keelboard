//! Starting and stopping the board of a project (ADR-0022). It goes on when whoever started it has ended.

use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use thiserror::Error;

use super::Project;
use crate::client::text::shown;
use crate::config::Config;
use crate::data_dir::{self, DirLock};
use crate::server::{LISTENING, PID_FILE};

const LOG: &str = "board.log";
/// A board writes a few lines for each start.
const FULL_LOG: u64 = 1 << 20;
/// A board is up in a fraction of a second, unless it has a backup to make first. A session waits for this.
const UP_WITHIN: Duration = Duration::from_secs(5);
const LOOK_EVERY: Duration = Duration::from_millis(20);
/// Beside what the board gives its last requests.
const DOWN_WITHIN: Duration = Duration::from_secs(5);
const LONGEST_DRAIN: Duration = Duration::from_secs(60 * 60);
/// All that a board has from the session that starts it. The rest can hold keys to other services.
const PASSED_ON: [&str; 4] = ["HOME", "PATH", "TMPDIR", "TZ"];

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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    Now,
    Before,
}

#[derive(Debug, Error)]
pub enum StopError {
    #[error("the board of {0} runs elsewhere, such as in Docker, and is stopped there")]
    Elsewhere(String),
    #[error("the board is being started or stopped right now. Try it again")]
    Busy,
    #[error("the board runs, but {0} doesn't say which process it is")]
    Nameless(String),
    #[error("process {0}, the board, could not be stopped")]
    StillThere(u32),
}

impl Project {
    /// Whether a board holds the project's data. Where that can't be found out, it is said to.
    pub fn is_running(&self) -> bool {
        data_dir::is_held(&self.data()).unwrap_or(true)
    }

    /// Starts the board if it doesn't run, and waits until it answers.
    pub fn start(&self) -> Result<Started, StartError> {
        let Some(settings) = self.for_the_board() else {
            return Ok(Started::Elsewhere);
        };
        let file = |source| StartError::File {
            path: shown(&self.dir),
            source,
        };
        // Two sessions that open at once.
        let Some(_turn) = DirLock::exclusive(&self.dir).map_err(file)? else {
            return Ok(Started::Before);
        };
        if self.has_a_board() {
            return Ok(Started::Before);
        }
        let (mut log, from) = self.log().map_err(file)?;
        let mut board = Command::new(env::current_exe().map_err(StartError::Program)?);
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
        came_up(board, || said_since(&mut log, from))
    }

    /// Somebody who only looks holds the data for a moment too, so one look isn't enough.
    fn has_a_board(&self) -> bool {
        let is_held = || data_dir::is_held(&self.data()).unwrap_or(false);
        is_held() && {
            thread::sleep(LOOK_EVERY);
            is_held()
        }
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
        let Some(settings) = self.for_the_board() else {
            return Err(StopError::Elsewhere(shown(self.folder())));
        };
        let turn = DirLock::exclusive(&self.dir);
        let Ok(Some(_turn)) = turn else {
            return Err(StopError::Busy);
        };
        // Only now is the number surely a board's: one that is left over can be any process by now.
        if !self.has_a_board() {
            return Ok(Stopped::Before);
        }
        let path = self.data().join(PID_FILE);
        let pid = fs::read_to_string(&path).ok();
        let pid = pid.and_then(|pid| pid.trim().parse::<u32>().ok());
        let pid = pid.filter(|pid| *pid > 1);
        let pid = pid.ok_or_else(|| StopError::Nameless(shown(&path)))?;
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
        while data_dir::is_held(&self.data()).unwrap_or(false) {
            if Instant::now() > until {
                return Err(StopError::StillThere(pid));
            }
            thread::sleep(LOOK_EVERY);
        }
        Ok(Stopped::Now)
    }
}

fn came_up(mut board: Child, mut said: impl FnMut() -> String) -> Result<Started, StartError> {
    let until = Instant::now() + UP_WITHIN;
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
