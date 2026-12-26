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
const LOOKS: u32 = 3;
const LOOK_AGAIN: Duration = Duration::from_millis(3);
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
    #[error("the board is still starting, or stopping: {0} doesn't say which process it is. Try it again")]
    Nameless(String),
    #[error("process {0}, the board, could not be stopped")]
    StillThere(u32),
}

impl Project {
    /// Whether a board of the project is there and has its port. Until it has, another one may. Where that
    /// can't be found out, it is said to.
    pub fn is_running(&self) -> bool {
        self.has_a_board(true) && self.data().join(PID_FILE).exists()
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

    fn failed(&self, source: io::Error) -> StartError {
        let path = shown(&self.dir);
        StartError::File { path, source }
    }

    pub(super) fn start_in_turn(&self, _held: &DirLock) -> Result<Started, StartError> {
        let Some(settings) = self.for_the_board() else {
            return Ok(Started::Elsewhere);
        };
        let file = |source| self.failed(source);
        if self.has_a_board(false) {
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

    /// Whether a board holds the data, also one that is still starting. Somebody who only looks holds it for a
    /// moment too, so one look isn't enough.
    fn has_a_board(&self, if_unknown: bool) -> bool {
        let is_held = || data_dir::is_held(&self.data()).unwrap_or(if_unknown);
        surely(is_held)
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
            return Err(StopError::Elsewhere(shown(self.folder())));
        };
        // Only then the number is a board's. One that is left over can be any process by now, and a board
        // takes it away before it does anything else.
        if !self.has_a_board(false) {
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

fn surely(is_so: impl Fn() -> bool) -> bool {
    (0..LOOKS).all(|look| {
        if look > 0 {
            thread::sleep(LOOK_AGAIN);
        }
        is_so()
    })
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

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn somebody_who_looks_at_the_same_moment_is_not_taken_for_a_board() {
        for (held, is_there) in [(&[true, false, true], false), (&[true, true, true], true)] {
            let looks = Cell::new(0);
            let seen = surely(|| {
                looks.set(looks.get() + 1);
                held[looks.get() - 1]
            });
            assert_eq!(seen, is_there, "{held:?}");
        }
    }
}
