//! The boards of this computer: the one for all projects (ADR-0025), and those that a project has for itself
//! (ADR-0022). Whose is which is written down in the user's own folder, `~/.keelboard`, and never read out of a
//! project's files: a cloned repository can't change it. Which project a folder is, [`place`](place()) says.

use std::collections::BTreeMap;
use std::fs::{self, DirBuilder};
use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::archive::{self, ArchiveError};
use crate::client::text::shown;
use crate::config::{
    check_board, check_connection, home_folder, port_of, ConnectionError, Settings, DATA_DIR,
    DB_FILE, OUTSIDE_PORT, PORT, PROJECT_DIR, PROJECT_NAME, URL,
};
use crate::data_dir::DirLock;

mod place;
mod running;
mod upgrade;

pub(crate) use place::{enter, other_apps, would_be};
pub use place::{join, join_with, leave_out, part, place, Member, Place, Was};
pub(crate) use running::PASSED_ON;
pub use running::{StartError, Started, StopError, Stopped};
pub use upgrade::{upgrade, UpgradeError, Upgraded};

const FOLDER: &str = ".keelboard";
const RECORD: &str = "board.json";
/// The one board of this computer. No key of a project has a `_`.
const THE_BOARD: &str = "_board";
/// Claude Code makes its worktrees there, and they come and go.
const WORKTREES: &str = ".claude/worktrees";
/// Each project has an even one, and the next for its outside door.
const PORTS: std::ops::RangeInclusive<u16> = 8080..=8998;
/// Longer than a board takes to stop and to start.
const TURN: Duration = Duration::from_secs(30);

/// What `board.json` holds, and `project.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Record {
    project: PathBuf,
    settings: Settings,
    /// Left out, or disconnected from the board of its own. The asks are kept for the next time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    off: bool,
    /// The key of the project that this folder is a part of, by the owner's word (ADR-0025).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    part_of: Option<String>,
}

impl Record {
    fn new(project: PathBuf) -> Self {
        Record {
            project,
            settings: Settings::new(),
            off: false,
            part_of: None,
        }
    }
}

/// A project that has a board of its own, or had one. The one for all projects is one too, of its own folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// Its folder in `~/.keelboard`.
    dir: PathBuf,
    record: Record,
}

#[derive(Debug, Error)]
pub enum ConnectError {
    #[error("HOME isn't set, and the connections are written down there")]
    NoHome,
    #[error("{0} can't be a project: every folder in it would be connected too")]
    TooWide(String),
    #[error("{0} is no project: neither the home folder nor / nor a temporary folder is one")]
    NoProject(String),
    #[error(
        "{0} is on no board, so nothing can be one project with it: `keelboard join` there first"
    )]
    NoWhole(String),
    #[error("both folders are one project already: {0}")]
    OneProject(String),
    #[error("{0} is a project of its own already")]
    NoPart(String),
    #[error("{path}: {source}")]
    File { path: String, source: io::Error },
    #[error("{0} can't be read, so it isn't known whose board that is. Mend it, or move its folder away")]
    Broken(String),
    #[error("another command is at it. Try it again")]
    Taken,
    #[error(transparent)]
    Setting(#[from] ConnectionError),
    #[error(
        "no port from 8080 to 8999 is free: name one, `keelboard connect KEELBOARD_PORT=<port>`"
    )]
    NoPort,
    #[error("there is a board already, in {0}, and an import only fills an empty one")]
    HasBoard(String),
    #[error("the import: {0}")]
    Import(ArchiveError),
    #[error(transparent)]
    Stop(#[from] StopError),
    #[error("the board didn't start: {0}. {1}")]
    Start(StartError, &'static str),
    /// With nothing changed.
    #[error(transparent)]
    Session(#[from] StartError),
}

/// What one `connect` changes. A setting without a value is taken out.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Changes {
    pub settings: BTreeMap<String, Option<String>>,
    pub import: Option<PathBuf>,
}

fn at(path: &Path) -> impl FnOnce(io::Error) -> ConnectError + '_ {
    move |source| ConnectError::File {
        path: shown(path),
        source,
    }
}

pub(crate) fn root(home: &Path) -> PathBuf {
    home.join(FOLDER)
}

/// The one of `known` that `folder` belongs to: the nearest, from the folder upwards.
fn nearest<T>(folder: &Path, known: Vec<T>, record: impl Fn(&T) -> &Record) -> Option<T> {
    let above = known
        .into_iter()
        .filter(|one| folder.starts_with(&record(one).project));
    above.max_by_key(|one| record(one).project.components().count())
}

/// Each project that has a board of its own, and each record that can't be read.
fn all(root: &Path) -> (Vec<Project>, Vec<PathBuf>) {
    let (known, broken) = read_all(root, RECORD);
    let known = known.into_iter();
    let known = known.map(|(dir, record)| Project { dir, record });
    (known.collect(), broken)
}

/// The records of that name, each with the folder it is in, and those that can't be read.
fn read_all(root: &Path, name: &str) -> (Vec<(PathBuf, Record)>, Vec<PathBuf>) {
    let (mut known, mut broken) = (Vec::new(), Vec::new());
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        let dir = entry.path();
        let path = dir.join(name);
        match fs::read(&path) {
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) => {}
            text => match text
                .ok()
                .and_then(|text| serde_json::from_slice(&text).ok())
            {
                Some(record) => known.push((dir, record)),
                None => broken.push(path),
            },
        }
    }
    (known, broken)
}

/// Connects the project of `folder`, or changes how it is connected, and starts its board.
pub fn connect(folder: &Path, changes: &Changes) -> Result<Project, ConnectError> {
    let home = home_folder().ok_or(ConnectError::NoHome)?;
    let home = fs::canonicalize(&home).map_err(at(&home))?;
    let folder = place::folder_of(&root(&home), folder)?;
    if home.starts_with(&folder) {
        return Err(ConnectError::TooWide(shown(&folder)));
    }
    let root = root(&home);
    make(&root)?;
    let _turn = turn(&root)?;
    let known = whole(&root)?;
    let old = nearest(&folder, known.clone(), |project| &project.record);
    let new = match &old {
        Some(old) => old.clone(),
        None => Project {
            dir: place::dir_of(&root, &folder)?,
            record: Record {
                settings: named(&folder),
                ..Record::new(folder)
            },
        },
    };
    put_up(old, new, changes, &known)
}

/// The one board of this computer, if it was ever started or named.
pub fn the_board() -> Option<Project> {
    let dir = root(&fs::canonicalize(home_folder()?).ok()?).join(THE_BOARD);
    Project::read(&dir)
}

/// Changes the one board and starts it. Whether it is new comes with it.
pub fn change_the_board(changes: &Changes) -> Result<(Project, bool), ConnectError> {
    let home = home_folder().ok_or(ConnectError::NoHome)?;
    let root = root(&fs::canonicalize(&home).map_err(at(&home))?);
    make(&root)?;
    let _turn = turn(&root)?;
    let known = whole(&root)?;
    let dir = root.join(THE_BOARD);
    let old = Project::read(&dir);
    let is_new = old.is_none();
    let new = old.clone().unwrap_or_else(|| Project {
        record: Record::new(dir.clone()),
        dir,
    });
    let board = put_up(old, new, changes, &known)?;
    Ok((board, is_new))
}

fn make(dir: &Path) -> Result<(), ConnectError> {
    make_private(dir).map_err(at(dir))
}

fn make_private(dir: &Path) -> io::Result<()> {
    let mut private = DirBuilder::new();
    private.recursive(true).mode(0o700).create(dir)
}

/// Every board that is known, or why one can't be read.
fn whole(root: &Path) -> Result<Vec<Project>, ConnectError> {
    let (known, broken) = all(root);
    match broken.first() {
        Some(path) => Err(ConnectError::Broken(shown(path))),
        None => Ok(known),
    }
}

/// Writes `new` down with `changes` and starts it in place of `old`. If that fails, all is as before.
fn put_up(
    old: Option<Project>,
    mut new: Project,
    changes: &Changes,
    known: &[Project],
) -> Result<Project, ConnectError> {
    new.record.off = false;
    new.change(changes, known)?;
    if old.as_ref() == Some(&new) && changes.import.is_none() {
        let started = new.start();
        started.map_err(|e| ConnectError::Start(e, "Its settings are as they were"))?;
        return Ok(new);
    }
    if changes.import.is_some() && new.data().join(DB_FILE).exists() {
        return Err(ConnectError::HasBoard(shown(&new.dir)));
    }
    make(&new.dir)?;
    // Held to the end: a session that opens meanwhile would start the board as it was before.
    let held = turn(&new.dir)?;
    if let Some(old) = old.as_ref().filter(|old| old.is_ours()) {
        old.stop_in_turn(&held)?;
    }
    let filled = match &changes.import {
        Some(file) => new.fill(file),
        None => Ok(()),
    };
    if let Err(e) = filled.and_then(|()| new.write()) {
        new.undo(old, &held);
        return Err(e);
    }
    if let Err(e) = new.start_in_turn(&held) {
        new.undo(old, &held);
        return Err(ConnectError::Start(e, "All is as it was before"));
    }
    Ok(new)
}

/// Those that change something in `dir` take turns: two that connect could choose the same port.
fn turn(dir: &Path) -> Result<DirLock, ConnectError> {
    let started = Instant::now();
    loop {
        match DirLock::exclusive(dir).map_err(at(dir))? {
            Some(lock) => return Ok(lock),
            None if started.elapsed() > TURN => return Err(ConnectError::Taken),
            None => thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// `folder`, or in a worktree of Claude Code's the project that it is one of.
fn project_folder(folder: &Path) -> PathBuf {
    let mut above = folder.ancestors().skip(1);
    let worktrees = above.find(|above| above.ends_with(WORKTREES));
    let project = worktrees.and_then(|worktrees| worktrees.ancestors().nth(2));
    project.unwrap_or(folder).to_owned()
}

/// What a new board starts with.
fn named(folder: &Path) -> Settings {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    Settings::from([(PROJECT_NAME.into(), name.into_owned())])
}

/// The first port that nobody has, and neither the one after it, for the outside door.
fn free_port(known: &[Project], is_free: impl Fn(u16) -> bool) -> Option<u16> {
    let taken: Vec<u16> = known.iter().flat_map(Project::ports).collect();
    let is_free = |port: &u16| !taken.contains(port) && is_free(*port);
    let mut ports = PORTS.step_by(2);
    ports.find(|port| is_free(port) && is_free(&(port + 1)))
}

/// Binding alone isn't enough on a Mac: there it works beside a program that listens on all addresses.
fn is_free(port: u16) -> bool {
    let limit = Duration::from_millis(200);
    let mut own = [Ipv4Addr::LOCALHOST.into(), Ipv6Addr::LOCALHOST.into()].into_iter();
    let nobody =
        own.all(|ip| TcpStream::connect_timeout(&SocketAddr::new(ip, port), limit).is_err());
    nobody && TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok()
}

/// Written beside and renamed: a reader finds the old one or the new one.
fn write(dir: &Path, name: &str, record: &Record) -> Result<(), ConnectError> {
    let (path, beside) = (dir.join(name), dir.join(format!(".{name}")));
    let text = serde_json::to_vec_pretty(record).map_err(io::Error::other);
    let written = text.and_then(|text| fs::write(&beside, text));
    written
        .and_then(|()| fs::rename(&beside, &path))
        .map_err(at(&path))
}

impl Project {
    fn read(dir: &Path) -> Option<Project> {
        let text = fs::read(dir.join(RECORD)).ok()?;
        let record = serde_json::from_slice(&text).ok()?;
        let dir = dir.to_owned();
        Some(Project { dir, record })
    }

    /// Whether it is the one for all projects.
    pub fn is_the_board(&self) -> bool {
        self.dir.ends_with(THE_BOARD)
    }

    /// For a sentence about it.
    pub(crate) fn whose(&self) -> String {
        match self.is_the_board() {
            true => "the board for all projects".into(),
            false => format!("the board of {}", shown(self.folder())),
        }
    }

    /// The project's own folder.
    pub fn folder(&self) -> &Path {
        &self.record.project
    }

    /// Where all of its board is.
    pub fn place(&self) -> &Path {
        &self.dir
    }

    fn data(&self) -> PathBuf {
        self.dir.join("data")
    }

    /// Whether its board is started from here, and not in Docker for example.
    pub fn is_ours(&self) -> bool {
        !self.record.settings.contains_key(URL)
    }

    /// What the board gets, and the commands that look into its data. None if it runs elsewhere.
    pub fn for_the_board(&self) -> Option<Settings> {
        let mut settings = self.record.settings.clone();
        let data = self.data().to_str()?.to_owned();
        settings.insert(DATA_DIR.into(), data);
        self.is_ours().then_some(settings)
    }

    /// Its home door's.
    pub fn address(&self) -> Option<String> {
        let settings = &self.record.settings;
        let ours = || Some(format!("http://127.0.0.1:{}", settings.get(PORT)?));
        settings.get(URL).cloned().or_else(ours)
    }

    /// What a caller of the board goes by.
    pub fn for_a_caller(&self) -> Settings {
        let mut settings = self.record.settings.clone();
        settings.extend(self.address().map(|url| (URL.into(), url)));
        let folder = self.folder().to_string_lossy().into_owned();
        settings.insert(PROJECT_DIR.into(), folder);
        settings
    }

    /// Those of a board elsewhere too, which may be off right now.
    fn ports(&self) -> Vec<u16> {
        let settings = &self.record.settings;
        let ports = [PORT, OUTSIDE_PORT].map(|name| settings.get(name)?.parse().ok());
        let elsewhere = settings.get(URL).and_then(|url| port_of(url));
        ports.into_iter().flatten().chain(elsewhere).collect()
    }

    fn change(&mut self, changes: &Changes, known: &[Project]) -> Result<(), ConnectError> {
        let settings = &mut self.record.settings;
        // What is imported goes into a board of its own, also if the project had one elsewhere until now.
        if changes.import.is_some() {
            settings.remove(URL);
        }
        for (name, value) in &changes.settings {
            match value {
                Some(value) => settings.insert(name.clone(), value.clone()),
                None => settings.remove(name),
            };
        }
        if !settings.contains_key(URL) && !settings.contains_key(PORT) {
            let port = free_port(known, is_free).ok_or(ConnectError::NoPort)?;
            settings.insert(PORT.into(), port.to_string());
        }
        Ok(match self.is_the_board() {
            true => check_board(&self.record.settings),
            false => check_connection(&self.record.settings),
        }?)
    }

    /// The same project, as `board.json` has it now.
    fn as_written(&self) -> Option<Project> {
        Self::read(&self.dir)
    }

    fn write(&self) -> Result<(), ConnectError> {
        write(&self.dir, RECORD, &self.record)
    }

    fn fill(&self, export: &Path) -> Result<(), ConnectError> {
        let quota = crate::Config::from_vars(self.record.settings.clone())
            .map_err(ConnectionError::from)?
            .blob_quota;
        let filled = archive::import(&self.data(), quota, export);
        filled.map(drop).map_err(ConnectError::Import)
    }

    /// Back to `old` as well as it goes. What is new was made by this call, so nothing else is lost with it.
    fn undo(&self, old: Option<Project>, held: &DirLock) {
        let undone = match old {
            Some(old) => old
                .write()
                .map(|()| old.record.off || old.start_in_turn(held).is_ok()),
            None => self.forget().map(|()| true).map_err(at(&self.dir)),
        };
        if let Err(e) = undone {
            eprintln!("keelboard: {e}");
        }
    }

    /// Of a board that didn't start, all but what is known of the project itself.
    fn forget(&self) -> io::Result<()> {
        let _ = fs::remove_file(self.dir.join(RECORD));
        let _ = fs::remove_file(self.log_path());
        match fs::remove_dir_all(self.data()) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        // With something of the project in it, it stays.
        let _ = fs::remove_dir(&self.dir);
        Ok(())
    }

    /// Ends the connection and stops the board. What it holds stays.
    pub fn disconnect(self) -> Result<(), ConnectError> {
        let held = turn(&self.dir)?;
        // It may have been changed until now.
        let mut now = self.as_written().unwrap_or(self);
        if now.is_ours() {
            now.stop_in_turn(&held)?;
        }
        now.record.off = true;
        now.write()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(folder: &str, settings: &[(&str, &str)]) -> Project {
        let settings = settings.iter().map(|(k, v)| ((*k).into(), (*v).into()));
        Project {
            dir: "/h/.keelboard/x".into(),
            record: Record {
                settings: settings.collect(),
                ..Record::new(folder.into())
            },
        }
    }

    #[test]
    fn a_folder_belongs_to_the_nearest_connected_one_above_it() {
        let known = || vec![project("/w/shop", &[]), project("/w/shop/api", &[])];
        let of = |folder: &str| {
            let found = nearest(Path::new(folder), known(), |project| &project.record);
            found.map(|project| project.record.project)
        };
        for (folder, belongs) in [
            ("/w/shop", "/w/shop"),
            ("/w/shop/src/deep", "/w/shop"),
            ("/w/shop/.claude/worktrees/x", "/w/shop"),
            ("/w/shop/api/src", "/w/shop/api"),
        ] {
            assert_eq!(of(folder), Some(belongs.into()), "{folder}");
        }
        for folder in ["/w", "/w/shop-2", "/w/shopping/api"] {
            assert_eq!(of(folder), None, "{folder}");
        }
    }

    #[test]
    fn a_worktree_of_claude_code_is_the_project_it_is_one_of() {
        for (folder, project) in [
            ("/w/shop/.claude/worktrees/calm-owl", "/w/shop"),
            ("/w/shop/.claude/worktrees/calm-owl/src", "/w/shop"),
            ("/w/shop/.claude/worktrees", "/w/shop/.claude/worktrees"),
            ("/w/shop/worktrees/x", "/w/shop/worktrees/x"),
        ] {
            assert_eq!(project_folder(Path::new(folder)), Path::new(project));
        }
    }

    #[test]
    fn a_port_is_one_that_no_project_has_and_where_nobody_listens() {
        let known = [
            project("/a", &[(PORT, "8080")]),
            // Its board is off, so nobody listens there now.
            project("/b", &[(PORT, "9000"), (OUTSIDE_PORT, "8083")]),
            // In Docker, and off too.
            project("/c", &[(URL, "http://127.0.0.1:8084")]),
        ];
        assert_eq!(free_port(&[], |_| true), Some(8080));
        assert_eq!(free_port(&known, |_| true), Some(8086));
        assert_eq!(free_port(&known, |port| port != 8087), Some(8088));
        assert_eq!(free_port(&[], |_| false), None);
    }
}
