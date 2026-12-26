//! `connect`, `disconnect`, `start` and `stop`: the board of the project in whose folder they are called
//! (ADR-0022). A person reads what they print, and an agent as well.

use std::env;
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;

use thiserror::Error;

use super::UsageError;
use crate::client::text::{plain, shown};
use crate::config::ClientConfig;
use crate::project::{
    self, Changes, ConnectError, Project, StartError, Started, StopError, Stopped,
};

#[derive(Debug, PartialEq, Eq)]
pub enum ProjectCommand {
    Connect(Changes),
    Disconnect,
    Start,
    Stop,
}

#[derive(Debug, Error)]
pub enum ProjectError {
    #[error(transparent)]
    Connect(#[from] ConnectError),
    #[error("{0} isn't connected: `keelboard connect` does it")]
    NotConnected(String),
    #[error("the board didn't start: {0}")]
    Start(#[from] StartError),
    #[error(transparent)]
    Stop(#[from] StopError),
}

/// `KEELBOARD_LANGUAGE=uk`, without the value to take it out, and `--import <file>`.
pub(super) fn parse(args: impl Iterator<Item = OsString>) -> Result<ProjectCommand, UsageError> {
    let mut changes = Changes::default();
    let mut args = args;
    while let Some(arg) = args.next() {
        if arg == "--import" && changes.import.is_none() {
            changes.import = Some(args.next().map(PathBuf::from).ok_or(UsageError::Connect)?);
            continue;
        }
        let setting = arg.to_str().and_then(|arg| arg.split_once('='));
        let (name, value) = setting.ok_or(UsageError::Connect)?;
        let value = Some(value.trim()).filter(|value| !value.is_empty());
        let before = changes.settings.insert(name.into(), value.map(Into::into));
        if before.is_some() || !name.starts_with("KEELBOARD_") {
            return Err(UsageError::Connect);
        }
    }
    if changes.import.is_some() && changes.settings.contains_key("KEELBOARD_URL") {
        return Err(UsageError::Connect);
    }
    Ok(ProjectCommand::Connect(changes))
}

impl ProjectCommand {
    pub(super) fn run(self) -> Result<(), ProjectError> {
        let here = env::current_dir().unwrap_or_default();
        if let ProjectCommand::Connect(changes) = self {
            say(&connected(&project::connect(&here, &changes)?));
            return Ok(());
        }
        let project = project::of(&here);
        let project = project.ok_or_else(|| ProjectError::NotConnected(shown(&here)))?;
        let folder = shown(project.folder());
        match self {
            ProjectCommand::Disconnect => {
                let place = shown(project.place());
                project.disconnect()?;
                say(&format!("{folder} isn't connected any more. Its asks and answers stay in {place}, and `keelboard connect` brings them back"));
            }
            ProjectCommand::Stop => match project.stop()? {
                Stopped::Now => say(&format!("the board of {folder} is stopped. It starts again with the next session of Claude Code there, or with `keelboard start`")),
                Stopped::Before => say(&format!("the board of {folder} wasn't running")),
            },
            _ => {
                let started = project.start()?;
                let log = shown(&project.log_path());
                say(match started {
                    Started::Now | Started::Before => connected(&project),
                    Started::Slowly => format!("the board is still starting. Its log is {log}"),
                    Started::Elsewhere => format!("the board of {folder} runs elsewhere, such as in Docker, and is started there"),
                }.as_str());
            }
        }
        Ok(())
    }
}

/// What somebody has to know about it, one thing on a line.
fn connected(project: &Project) -> String {
    let mut lines = vec![format!("project: {}", shown(project.folder()))];
    if let Ok(ClientConfig { address, caller }) = ClientConfig::for_project(project.folder()) {
        lines.push(format!("board:   http://{}", address.authority()));
        if let crate::client::Caller::Role(role) = caller {
            lines.push(format!("role:    {role}"));
        }
    }
    if project.is_ours() {
        lines.push(format!("data:    {}", shown(project.place())));
    }
    lines.join("\n")
}

/// Not `println!`, which panics on `| head`.
fn say(text: &str) {
    let text: Vec<_> = text.lines().map(plain).collect();
    let _ = writeln!(io::stdout(), "{}", text.join("\n"));
}
