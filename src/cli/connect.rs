//! `join`, `board`, `connect`, `disconnect`, `start` and `stop`: the board of all projects (ADR-0025), and how the
//! project in whose folder they are called is on it, or has one of its own (ADR-0022). A person reads what they
//! print, and an agent as well.

use std::env;
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use thiserror::Error;

use super::UsageError;
use crate::client::text::{plain, shown};
use crate::client::Caller;
use crate::config::{ClientConfig, PROJECT_NAME};
use crate::hook::{introduce, start_the_board};
use crate::project::{
    self, Changes, ConnectError, Member, Place, Project, Started, StopError, Stopped, UpgradeError,
    Was,
};

#[derive(Debug, PartialEq, Eq)]
pub enum ProjectCommand {
    /// Onto the board of all projects.
    Join(Changes),
    /// One project with the one in that folder.
    JoinWith(PathBuf),
    /// One of its own again.
    JoinApart,
    /// That board itself.
    Board(Changes),
    /// A board of its own.
    Connect(Changes),
    Disconnect,
    Start,
    Stop,
    /// To this program, or to another one.
    Upgrade(Option<PathBuf>),
}

#[derive(Debug, Error)]
pub enum ProjectError {
    #[error(transparent)]
    Connect(#[from] ConnectError),
    #[error("keelboard is left out of {0}: `keelboard join` brings it back")]
    LeftOut(String),
    #[error(transparent)]
    Stop(#[from] StopError),
    #[error(transparent)]
    Upgrade(#[from] UpgradeError),
    #[error("this program can't tell where it is: {0}")]
    Lost(io::Error),
}

/// `KEELBOARD_LANGUAGE=uk`, without the value to take it out, and `--import <file>`.
pub(super) fn parse(args: impl Iterator<Item = OsString>) -> Result<Changes, UsageError> {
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
    Ok(changes)
}

/// The same without a file: a project brings none along.
pub(super) fn parse_join(
    args: impl Iterator<Item = OsString>,
) -> Result<ProjectCommand, UsageError> {
    let args: Vec<_> = args.collect();
    match &args[..] {
        [with, folder] if with == "--with" && !folder.is_empty() => {
            Ok(ProjectCommand::JoinWith(folder.into()))
        }
        [apart] if apart == "--apart" => Ok(ProjectCommand::JoinApart),
        _ => match parse(args.into_iter()) {
            Ok(changes) if changes.import.is_none() => Ok(ProjectCommand::Join(changes)),
            _ => Err(UsageError::Join),
        },
    }
}

impl ProjectCommand {
    pub(super) fn run(self) -> Result<(), ProjectError> {
        let here = env::current_dir().unwrap_or_default();
        let said = match self {
            ProjectCommand::Join(changes) => join(&here, &changes)?,
            ProjectCommand::JoinWith(folder) => join_with(&here, &here.join(folder))?,
            ProjectCommand::JoinApart => {
                let member = project::part(&here)?;
                on_the_board(&member)?;
                joined(&member)
            }
            ProjectCommand::Board(changes) => change_the_board(&changes)?,
            ProjectCommand::Connect(changes) => connected(&project::connect(&here, &changes)?),
            ProjectCommand::Disconnect => {
                let folder = shown(&project::leave_out(&here)?);
                format!("keelboard leaves {folder} alone from now on. Its asks and answers are kept. `keelboard join` puts it on the board for all projects, `keelboard connect` gives it a board of its own")
            }
            ProjectCommand::Start => start(&here)?,
            ProjectCommand::Stop => stop(&here)?,
            ProjectCommand::Upgrade(new) => upgrade(new)?,
        };
        say(&said);
        Ok(())
    }
}

fn join(folder: &Path, changes: &Changes) -> Result<String, ProjectError> {
    let member = project::join(folder, &changes.settings)?;
    on_the_board(&member)?;
    Ok(joined(&member))
}

fn join_with(folder: &Path, other: &Path) -> Result<String, ProjectError> {
    let (whole, part, was) = project::join_with(folder, other)?;
    on_the_board(&whole)?;
    let (name, folder) = (part.name(), shown(part.folder()));
    let left = match was {
        Was::New => String::new(),
        Was::Member => format!("\nWhat {name} has asked until now stays on the board under that name, and its agents no longer read the answers there. `keelboard join --apart` in {folder} brings all of it back"),
        Was::Part(before) => format!("\nUntil now it was one project with {before}. What it has asked as that stays there. `keelboard join --apart` in {folder} makes it {name} again, with what it had asked before"),
        Was::Own => format!("\nThe board that {name} had for itself isn't used here any more: its agents read no answers on it, to open questions either. All that is on it is kept. To have it back: `keelboard join --apart` in {folder}, and then `keelboard connect`"),
    };
    Ok(joined(&whole) + &left)
}

fn on_the_board(member: &Member) -> Result<(), ProjectError> {
    start_the_board()?;
    if let Err(e) = introduce(member) {
        eprintln!(
            "keelboard: the board doesn't know the project's name yet: {}",
            plain(&e.to_string())
        );
    }
    Ok(())
}

fn change_the_board(changes: &Changes) -> Result<String, ProjectError> {
    let (board, _) = project::change_the_board(changes)?;
    if changes.import.is_some() && !changes.settings.contains_key(PROJECT_NAME) {
        eprintln!("keelboard: asks from before there were several projects on a board belong to none now. `keelboard board {PROJECT_NAME}=<the name of the project's folder>` says whose they are");
    }
    Ok(connected(&board))
}

fn start(here: &Path) -> Result<String, ProjectError> {
    let board = match project::place(here) {
        Place::Own(project) => project,
        Place::Member(_) | Place::New(_) => return join(here, &Changes::default()),
        Place::LeftOut => return Err(ProjectError::LeftOut(shown(here))),
        // A terminal opens in the home folder, and after a restart of the computer the board is off.
        Place::Nowhere => {
            start_the_board()?;
            project::the_board().ok_or(ConnectError::NoHome)?
        }
    };
    Ok(match board.start().map_err(ConnectError::from)? {
        Started::Now | Started::Before => connected(&board),
        Started::Slowly => {
            let log = shown(&board.log_path());
            format!("the board is still starting. Its log is {log}")
        }
        Started::Elsewhere => format!(
            "{} runs elsewhere, such as in Docker, and is started there",
            board.whose()
        ),
    })
}

/// Also in a folder without a project: there is only one that can be meant.
fn stop(here: &Path) -> Result<String, ProjectError> {
    let board = match project::place(here) {
        Place::Own(project) => Some(project),
        _ => project::the_board(),
    };
    let Some(board) = board else {
        return Ok("there is no board yet".into());
    };
    let whose = board.whose();
    Ok(match board.stop()? {
        Stopped::Now => format!("{whose} is stopped. It starts again with the next session of Claude Code, the next call from another client, or `keelboard start`"),
        Stopped::Before => format!("{whose} wasn't running"),
    })
}

fn upgrade(new: Option<PathBuf>) -> Result<String, ProjectError> {
    let new = new.map_or_else(env::current_exe, Ok);
    let done = project::upgrade(&new.map_err(ProjectError::Lost)?, say)?;
    let program = shown(&done.program);
    let mut lines = vec![match done.before {
        None => format!(
            "The board for all projects was started again with {program}, which was there already."
        ),
        Some(before) => {
            let before = shown(&before);
            let back = match done.has_migrated {
                true => {
                    let backup = match done.has_backup {
                        true => ". The backup that was made just before is in `keelboard backups`",
                        false => "",
                    };
                    format!("It can't open the board any more, because the new one has changed its data{backup}")
                }
                false => format!("`keelboard upgrade {before}` goes back to it and keeps every answer, as long as no newer program has changed the database"),
            };
            format!("The board for all projects runs with the new program now, {program}.\nThe one before is {before} until the next upgrade. {back}.")
        }
    }];
    lines.extend(done.others.iter().map(|folder| {
        let folder = shown(folder);
        format!("{folder} has a board of its own, still with the old one: `keelboard stop`, then `keelboard start` in that folder.")
    }));
    Ok(lines.join("\n"))
}

/// What somebody has to know about a board, one thing on a line.
fn connected(board: &Project) -> String {
    let mut lines = vec![match board.is_the_board() {
        true => "for:     all projects".to_owned(),
        false => format!("project: {}", shown(board.folder())),
    }];
    lines.extend(board.address().map(|url| format!("board:   {url}")));
    if !board.is_the_board() {
        lines.extend(role(board.folder()));
    }
    if board.is_ours() {
        lines.push(format!("data:    {}", shown(board.place())));
    }
    lines.join("\n")
}

/// The same about a project on the one board.
fn joined(member: &Member) -> String {
    let mut lines = vec![
        format!("project: {}", shown(member.folder())),
        format!("name:    {}", member.name()),
    ];
    let parts = member.parts().into_iter();
    lines.extend(parts.map(|part| format!("with:    {}", shown(&part))));
    if let Ok(ClientConfig { address, .. }) = ClientConfig::for_project(member.folder()) {
        let board = address.authority();
        lines.push(format!("board:   http://{board}, for all projects"));
    }
    lines.extend(role(member.folder()));
    lines.join("\n")
}

fn role(folder: &Path) -> Option<String> {
    match ClientConfig::for_project(folder).ok()?.caller {
        Caller::Role(role) => Some(format!("role:    {role}")),
        Caller::Token(_) => None,
    }
}

/// Not `println!`, which panics on `| head`.
fn say(text: &str) {
    let text: Vec<_> = text.lines().map(plain).collect();
    let _ = writeln!(io::stdout(), "{}", text.join("\n"));
}
