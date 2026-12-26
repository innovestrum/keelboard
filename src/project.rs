//! Which project of this computer has which board (ADR-0022). A connection is written down in the user's own
//! folder, `~/.keelboard`, and never read out of a project's files: a cloned repository can't make one.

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
    check_connection, home_folder, port_of, role_of, ConnectionError, Settings, DATA_DIR, DB_FILE,
    OUTSIDE_PORT, PORT, PROJECT_DIR, PROJECT_NAME, URL,
};
use crate::data_dir::DirLock;

mod running;

pub use running::{StartError, Started, StopError, Stopped};

const FOLDER: &str = ".keelboard";
const RECORD: &str = "board.json";
/// Claude Code makes its worktrees there, and they come and go.
const WORKTREES: &str = ".claude/worktrees";
/// Each project has an even one, and the next for its outside door.
const PORTS: std::ops::RangeInclusive<u16> = 8080..=8998;
/// Longer than a board takes to stop and to start.
const TURN: Duration = Duration::from_secs(30);

/// What `board.json` holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Record {
    project: PathBuf,
    settings: Settings,
    /// Disconnected. The asks are kept for the next time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    off: bool,
}

/// A project that has a board, or had one.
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
    #[error("this project has a board already, in {0}, and an import only fills an empty one")]
    HasBoard(String),
    #[error("the import: {0}")]
    Import(ArchiveError),
    #[error(transparent)]
    Stop(#[from] StopError),
    #[error("the board didn't start: {0}. {1}")]
    Start(StartError, &'static str),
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

/// The connected project that `folder` belongs to: the nearest one, from the folder upwards.
pub fn of(folder: &Path) -> Option<Project> {
    let root = home_folder()?.join(FOLDER);
    let (known, broken) = all(&root);
    for path in broken {
        eprintln!("keelboard: {} can't be read", shown(&path));
    }
    // One that was disconnected doesn't fall to a connected folder above it.
    nearest(&fs::canonicalize(folder).ok()?, known).filter(|project| !project.record.off)
}

fn nearest(folder: &Path, known: Vec<Project>) -> Option<Project> {
    let above = known
        .into_iter()
        .filter(|project| folder.starts_with(&project.record.project));
    above.max_by_key(|project| project.record.project.components().count())
}

/// Each project that is written down, and each record that can't be read.
fn all(root: &Path) -> (Vec<Project>, Vec<PathBuf>) {
    let (mut known, mut broken) = (Vec::new(), Vec::new());
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        let dir = entry.path();
        let path = dir.join(RECORD);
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
                Some(record) => known.push(Project { dir, record }),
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
    let folder = project_folder(&fs::canonicalize(folder).map_err(at(folder))?);
    if home.starts_with(&folder) {
        return Err(ConnectError::TooWide(shown(&folder)));
    }
    let root = home.join(FOLDER);
    let mut private = DirBuilder::new();
    private.recursive(true).mode(0o700);
    private.create(&root).map_err(at(&root))?;
    let _turn = turn(&root)?;
    let (known, broken) = all(&root);
    if let Some(path) = broken.first() {
        return Err(ConnectError::Broken(shown(path)));
    }
    let old = nearest(&folder, known.clone());
    let mut new = match &old {
        Some(old) => old.clone(),
        None => Project {
            dir: free_folder(&root, &role_of(&folder).to_string()),
            record: Record {
                settings: named(&folder),
                project: folder,
                off: false,
            },
        },
    };
    new.record.off = false;
    new.change(changes, &known)?;
    if old.as_ref() == Some(&new) && changes.import.is_none() {
        let started = new.start();
        started.map_err(|e| ConnectError::Start(e, "The project stays connected"))?;
        return Ok(new);
    }
    if changes.import.is_some() && new.data().join(DB_FILE).exists() {
        return Err(ConnectError::HasBoard(shown(&new.dir)));
    }
    private.create(&new.dir).map_err(at(&new.dir))?;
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

/// Two projects can have folders of the same name.
fn free_folder(root: &Path, name: &str) -> PathBuf {
    let numbered = (2..).map(|n| root.join(format!("{name}-{n}")));
    let mut names = std::iter::once(root.join(name)).chain(numbered);
    let free = names.find(|dir| !dir.exists());
    free.expect("there is always another number")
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

impl Project {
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

    /// What a caller of the board goes by.
    pub fn for_a_caller(&self) -> Settings {
        let mut settings = self.record.settings.clone();
        if let Some(port) = settings.get(PORT).filter(|_| self.is_ours()) {
            let url = format!("http://127.0.0.1:{port}");
            settings.insert(URL.into(), url);
        }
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
        Ok(check_connection(settings)?)
    }

    /// The same project, as `board.json` has it now.
    fn as_written(&self) -> Option<Project> {
        let text = fs::read(self.dir.join(RECORD)).ok()?;
        let record = serde_json::from_slice(&text).ok()?;
        let dir = self.dir.clone();
        Some(Project { dir, record })
    }

    /// Written beside and renamed: a reader finds the old one or the new one.
    fn write(&self) -> Result<(), ConnectError> {
        let (path, beside) = (self.dir.join(RECORD), self.dir.join(".board.json"));
        let text = serde_json::to_vec_pretty(&self.record).map_err(io::Error::other);
        let written = text.and_then(|text| fs::write(&beside, text));
        written
            .and_then(|()| fs::rename(&beside, &path))
            .map_err(at(&path))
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
            None => fs::remove_dir_all(&self.dir)
                .map(|()| true)
                .map_err(at(&self.dir)),
        };
        if let Err(e) = undone {
            eprintln!("keelboard: {e}");
        }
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
                project: folder.into(),
                settings: settings.collect(),
                off: false,
            },
        }
    }

    #[test]
    fn a_folder_belongs_to_the_nearest_connected_one_above_it() {
        let known = || vec![project("/w/shop", &[]), project("/w/shop/api", &[])];
        let of = |folder: &str| {
            let found = nearest(Path::new(folder), known());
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
