//! The process lifecycle: open the store, bind, serve until told to stop, drain, close the store.

use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use axum::Router;
use thiserror::Error;
use tokio::net::TcpListener;
use tokio::sync::{watch, Mutex};
use tokio::task::JoinSet;

use crate::access::{Access, AccessError};
use crate::api::{Api, Door};
use crate::backup::{BackupError, Backups, State};
use crate::config::{Config, ConfigError};
use crate::data_dir::{self, BoardLock, DirLock, BOARD_FILE};
use crate::hook::is_in_message;
use crate::http::{self, Board, HostPolicy};
use crate::model::ProjectKey;
use crate::store::Store;
use crate::wake::{self, Waker};

// TODO(#35): axum 0.9 released → back to `axum::serve`; see the module.
mod accept;
mod stall;

/// In the first line that a board says, once it is there for everybody.
pub(crate) const LISTENING: &str = " listening on ";

/// Why the process could not start or stop cleanly; `main` prints it and exits 1.
#[derive(Debug, Error)]
pub enum ServerError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    /// Such a board was open to other devices, on the port that asks for no key now.
    #[error(
        "KEELBOARD_ALLOWED_HOSTS lets other devices in, and they need a door of their own now, with a key: \
         set KEELBOARD_OUTSIDE_PORT=8081 too, and move the tunnel, the proxy or the published port there. \
         The other port no longer asks for a key and is for this computer only. Nothing was changed. \
         https://github.com/innovestrum/keelboard/blob/main/docs/run.md#let-other-devices-in"
    )]
    NoOutsideDoor,
    #[error("data dir {path}: {source}")]
    DataDir { path: PathBuf, source: io::Error },
    /// Two would write into one database, and nobody could tell which one a caller means.
    #[error("another board has the data in {0} already")]
    TwoBoards(PathBuf),
    #[error("an import into {0} is running")]
    Importing(PathBuf),
    /// Starting would show an empty board where the owner expects the restored one.
    #[error("an import into {0} did not finish: run it again, or empty the directory to start a new board")]
    UnfinishedImport(PathBuf),
    #[error(transparent)]
    Access(#[from] AccessError),
    #[error("store {path}: {source}")]
    Store { path: PathBuf, source: crate::Error },
    /// Its agents would look for them among those without a project in their id.
    #[error("KEELBOARD_PROJECT_NAME is the project {0} now, and the board has asks of that one from when it wasn't. Its agents could no longer reach them. Set the name back. It can be changed once those asks have ended and are deleted in the archive")]
    AsksOfItsOwn(ProjectKey),
    /// Migrating anyway would leave no way back to the build that was running until now.
    #[error("this build would change the database for good, and the backup before that failed: {0}. The database is as it was")]
    NoBackup(BackupError),
    #[error("bind {addr}: {source}")]
    Bind { addr: SocketAddr, source: io::Error },
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// What a client may hold, at each door: a connection, the time to send a request head, the time a response
/// may stall unread, the stop drain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub header_timeout: Duration,
    pub write_timeout: Duration,
    pub max_connections: usize,
    pub drain: Duration,
}

impl From<&Config> for Limits {
    fn from(config: &Config) -> Self {
        Limits {
            header_timeout: config.header_timeout,
            write_timeout: config.write_timeout,
            max_connections: config.max_connections,
            drain: config.drain,
        }
    }
}

/// How a stop ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    /// Every in-flight request finished.
    Drained,
    /// The drain ran out; the requests still open were cut.
    DrainTimedOut,
}

/// Serves the `doors` of `board`, each within `limits`, until `shutdown` resolves, then stops accepting and
/// gives in-flight requests, and the `board` calls they started, `limits.drain` to finish; waiting polls are
/// answered at once. A timed-out drain leaves the rest to the runtime's shutdown.
pub async fn serve(
    doors: Vec<(TcpListener, Router)>,
    board: &Board,
    limits: Limits,
    shutdown: impl Future<Output = ()>,
) -> io::Result<Stopped> {
    let stopping = watch::Sender::new(false);
    let mut servers = JoinSet::new();
    for (listener, app) in doors {
        let mut stopping = stopping.subscribe();
        let stop = async move { drop(stopping.wait_for(|stopping| *stopping).await) };
        servers.spawn(accept::serve(listener, app, limits, stop));
    }
    tokio::select! {
        () = shutdown => {}
        // One ended on its own, before any stop. The others go with it.
        Some(ended) = servers.join_next() => {
            return ended.map_err(io::Error::other)?.map(|()| Stopped::Drained);
        }
    }
    board.end_waits();
    stopping.send_replace(true);
    let drained = async {
        while let Some(ended) = servers.join_next().await {
            ended.map_err(io::Error::other)??;
        }
        board.idle().await;
        Ok::<_, io::Error>(())
    };
    match tokio::time::timeout(limits.drain, drained).await {
        Ok(result) => result.map(|()| Stopped::Drained),
        Err(_) => Ok(Stopped::DrainTimedOut),
    }
}

/// SIGTERM (`docker stop`) or SIGINT (Ctrl-C). Registered before the caller binds, so a stop that
/// arrives as soon as the port is open is still a graceful one.
#[cfg(unix)]
fn stop_signal() -> io::Result<impl Future<Output = ()> + Send + 'static> {
    use tokio::signal::unix::{signal, SignalKind};
    let mut term = signal(SignalKind::terminate())?;
    let mut int = signal(SignalKind::interrupt())?;
    Ok(async move {
        tokio::select! {
            _ = term.recv() => {}
            _ = int.recv() => {}
        }
    })
}

#[cfg(not(unix))]
fn stop_signal() -> io::Result<impl Future<Output = ()> + Send + 'static> {
    Ok(async {
        let _ = tokio::signal::ctrl_c().await;
    })
}

/// The whole process: everything `main` does after reading the environment.
pub fn run(config: &Config) -> Result<Stopped, ServerError> {
    if config.lacks_outside_door() {
        return Err(ServerError::NoOutsideDoor);
    }
    // Held until the store is closed: an import refuses a data dir a server uses.
    let _lock = claim(&config.data_dir)?;
    let mut only = the_only_one(&config.data_dir)?;
    // Opened again for each request; a damaged one stops the start, before a backup is made or the store
    // migrated.
    drop(Access::open(&config.data_dir)?);
    let mut backups = Backups::new(config);
    backups.before_migration().map_err(ServerError::NoBackup)?;
    let path = config.db_path();
    let mut store = Store::open(&path).map_err(|source| ServerError::Store {
        path: path.clone(),
        source,
    })?;
    if let Some(name) = config.project_name.as_deref() {
        let failed = |source| ServerError::Store {
            path: path.clone(),
            source,
        };
        let own = ProjectKey::of_name(name);
        if store.has_asks_of(&own).map_err(failed)? {
            return Err(ServerError::AsksOfItsOwn(own));
        }
        store.meet_own(name).map_err(failed)?;
    }
    let store = store.with_blob_quota(config.blob_quota);
    let waker = store.last_answer().map(|last| Waker::new(config, last));
    let waker = waker.map_err(|source| ServerError::Store {
        path: path.clone(),
        source,
    })?;
    let board = Board::new(store).with_waker(waker.map(Arc::new));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let stopped = runtime.block_on(listen(config, &board, backups, &mut only));
    // Drop the tasks a timed-out drain left behind; don't wait on a store call still running.
    runtime.shutdown_background();
    let stopped = stopped?;
    if let Some(waker) = board.waker() {
        // What an agent took during the drain.
        waker.note();
    }
    close(&board, &path)?;
    Ok(stopped)
}

fn claim(dir: &Path) -> Result<DirLock, ServerError> {
    let locked = std::fs::create_dir_all(dir).and_then(|()| DirLock::shared(dir));
    let lock = locked
        .map_err(|source| ServerError::DataDir {
            path: dir.to_owned(),
            source,
        })?
        .ok_or_else(|| ServerError::Importing(dir.to_owned()))?;
    if data_dir::import_unfinished(dir) {
        return Err(ServerError::UnfinishedImport(dir.to_owned()));
    }
    Ok(lock)
}

fn the_only_one(dir: &Path) -> Result<BoardLock, ServerError> {
    let lock = BoardLock::take(dir).map_err(|source| ServerError::DataDir {
        path: dir.join(BOARD_FILE),
        source,
    })?;
    lock.ok_or_else(|| ServerError::TwoBoards(dir.to_owned()))
}

async fn bound(addr: SocketAddr) -> Result<TcpListener, ServerError> {
    let listener = TcpListener::bind(addr).await;
    listener.map_err(|source| ServerError::Bind { addr, source })
}

/// The doors of ADR-0019, all open before one of them serves.
async fn doors(
    config: &Config,
    board: &Board,
    only: &mut BoardLock,
) -> Result<Vec<(TcpListener, Router)>, ServerError> {
    let home = bound(SocketAddr::new(config.home_bind, config.port)).await?;
    let outside = match config.outside_port {
        Some(port) => Some(bound(SocketAddr::new(config.bind, port)).await?),
        None => None,
    };
    only.is_open(home.local_addr()?.port())?;
    println!(
        "keelboard {}{LISTENING}{} (store {})",
        env!("CARGO_PKG_VERSION"),
        home.local_addr()?,
        config.db_path().display()
    );
    let hosts = HostPolicy::new(&config.allowed_hosts);
    let at_home = Api {
        door: Door::home(&config.data_dir, outside.is_some()),
        ..Api::from(config)
    };
    let mut doors = vec![(home, http::router(board.clone(), hosts.clone(), at_home))];
    if let Some(outside) = outside {
        println!(
            "keelboard: the outside door, which asks for a key, is on {}",
            outside.local_addr()?
        );
        let app = http::router(board.clone(), hosts, Api::from(config));
        doors.push((outside, app));
    }
    Ok(doors)
}

async fn listen(
    config: &Config,
    board: &Board,
    backups: Backups,
    only: &mut BoardLock,
) -> Result<Stopped, ServerError> {
    let stop = stop_signal()?;
    let doors = doors(config, board, only).await?;
    let drain = config.drain;
    let backups = Arc::new(Mutex::new(backups));
    let rounds = tokio::spawn(rounds(board.clone(), Arc::clone(&backups), PACE));
    let wakes = board.shared_waker();
    let wakes = wakes.map(|waker| tokio::spawn(wake::run(board.clone(), waker)));
    let stopping = Arc::new(OnceLock::new());
    let stopped_at = Arc::clone(&stopping);
    let stop = async move {
        stop.await;
        // What it has started still finishes: the drain waits for the store, and then for a backup.
        rounds.abort();
        // One that is being started is written down, and the next board looks what has become of it.
        wakes.inspect(tokio::task::JoinHandle::abort);
        let _ = stopped_at.set(Instant::now());
        println!("keelboard stopping: draining requests for up to {drain:?}");
    };
    let stopped = serve(doors, board, Limits::from(config), stop).await?;
    if stopped == Stopped::DrainTimedOut {
        println!("keelboard: drain timed out, open requests were cut");
        return Ok(stopped);
    }
    let spent = stopping.get().map_or(Duration::ZERO, Instant::elapsed);
    let left = drain.saturating_sub(spent);
    if tokio::time::timeout(left, backups.lock()).await.is_err() {
        println!("keelboard: a backup was cut, the next start makes another");
    }
    Ok(stopped)
}

/// How far past its seven days an ended ask, or a file in no ask, can stay, and how late a backup can be.
const PACE: Pace = Pace {
    every: Duration::from_secs(60 * 60),
    stuck_after: Duration::from_secs(2 * 60 * 60),
};

#[derive(Clone, Copy)]
struct Pace {
    every: Duration,
    /// A network disk that no longer answers can hold a backup for good, and then no round would ever
    /// tell the owner.
    stuck_after: Duration,
}

/// Clears overdue asks and files, takes back old questions of chats (ADR-0012), then looks after the backups
/// (ADR-0013), so that a new one has nothing overdue in it, and tells the owner's page how they stand. First at
/// the start and then `every` so often. A failed round costs nothing but time: the next one finds the same work.
async fn rounds(board: Board, backups: Arc<Mutex<Backups>>, pace: Pace) {
    loop {
        let clear = |store: &mut Store| {
            store.expire()?;
            store.give_up_old(is_in_message)
        };
        match board.call(clear).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => eprintln!("keelboard: clearing old asks: {e}"),
            Err(e) => eprintln!("keelboard: clearing old asks: {e}"),
        }
        let mut held = Arc::clone(&backups).lock_owned().await;
        let stuck = held.stuck();
        // The lock goes along: a stop that takes it has waited for the backup.
        let mut round = tokio::task::spawn_blocking(move || {
            let done = held.round();
            (held, done)
        });
        let done = match tokio::time::timeout(pace.stuck_after, &mut round).await {
            Ok(done) => done,
            Err(_) => {
                eprintln!(
                    "keelboard: a backup has been running for {:?}",
                    pace.stuck_after
                );
                board.set_backups(stuck);
                round.await
            }
        };
        match done {
            Ok((held, done)) => {
                if let Err(e) = &done {
                    eprintln!("keelboard: backing up to {}: {e}", held.dir().display());
                }
                let told = board.backups().state == State::Stopped;
                if let Some(health) = held.health(&done, told) {
                    board.set_backups(health);
                }
            }
            Err(e) => eprintln!("keelboard: backing up: {e}"),
        }
        tokio::time::sleep(pace.every).await;
    }
}

fn close(board: &Board, path: &Path) -> Result<(), ServerError> {
    match board.take() {
        Some(store) => {
            store.shutdown().map_err(|source| ServerError::Store {
                path: path.to_owned(),
                source,
            })?;
            println!("keelboard stopped: store closed");
        }
        // A call outlived the drain: SQLite rolls its open transaction back from the WAL on the next start.
        None => println!(
            "keelboard stopped: a store call outlived the drain, store left to WAL recovery"
        ),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use serde_json::json;

    use super::*;
    use crate::backup::Why;
    use crate::{Health, Role};

    const QUICK: Pace = Pace {
        every: Duration::from_millis(10),
        stuck_after: Duration::from_secs(60),
    };
    const WAIT: Duration = Duration::from_secs(10);

    fn ask() -> serde_json::Value {
        json!({
            "title": "t", "question": "q", "status": "open", "createdAt": "2026-12-01T09:00:00Z", "role": "ops"
        })
    }

    /// The ask's time runs out while the board is up and nobody calls it: the next round clears it, and
    /// an open page hears of it.
    #[tokio::test]
    async fn a_running_board_clears_an_ask_once_its_time_is_over() {
        let clock = Arc::new(Mutex::new("2026-12-01T10:00:00.000Z"));
        let read = Arc::clone(&clock);
        let store = Store::open_in_memory().unwrap();
        let mut store = store.with_clock(move || read.lock().unwrap().to_string());
        let role = Role::new("ops").unwrap();
        store.push(&role, "q", ask(), None).unwrap();
        store.withdraw(&role, "q", 1, "moot").unwrap();
        let cursor = store.cursor().unwrap();
        let board = Board::new(store);
        let nowhere = Config {
            data_dir: PathBuf::from("no-such-board"),
            ..Config::default()
        };
        let backups = Arc::new(tokio::sync::Mutex::new(Backups::new(&nowhere)));
        let sweeper = tokio::spawn(rounds(board.clone(), backups, QUICK));
        board.moved_from(cursor, Duration::from_millis(100)).await;
        let there = |s: &mut Store| s.ask("q").unwrap().is_some();
        assert!(board.call_once(there).await.unwrap(), "cleared too early");

        *clock.lock().unwrap() = "2026-12-08T10:00:00.000Z";
        let waited = std::time::Instant::now();
        board.moved_from(cursor, Duration::from_secs(10)).await;
        assert!(waited.elapsed() < Duration::from_secs(5), "no poll woke");
        assert!(!board.call_once(there).await.unwrap());
        sweeper.abort();
    }

    /// The third day counts from the last that anybody did to it, and an ask of an agent's own never goes by itself.
    #[tokio::test]
    async fn a_question_of_a_chat_goes_after_three_days_without_an_answer() {
        const QUESTION: &str = "claude-0123456789abcdef-1";
        const OPTIONS: &str = "claude-0123456789abcdee-1";
        const TAKEN_ON: &str = "claude-0123456789abcdea-1";
        const LATER: &str = "claude-0123456789abcded-1";
        const ANSWERED: &str = "claude-0123456789abcdec-1";
        const DIALOG: &str = "claude-0123456789abcdeb-1";
        let clock = Arc::new(Mutex::new("2026-12-01T10:00:00.000Z"));
        let read = Arc::clone(&clock);
        let store = Store::open_in_memory().unwrap();
        let mut store = store.with_clock(move || read.lock().unwrap().to_string());
        let role = Role::new("ops").unwrap();
        for id in [QUESTION, OPTIONS, TAKEN_ON, LATER, ANSWERED, "own"] {
            store.push(&role, id, ask(), None).unwrap();
        }
        let with = |refs: serde_json::Value| {
            let mut ask = ask();
            ask["refs"] = refs;
            ask
        };
        let dialog = with(json!({ "call": "0123" }));
        store.push(&role, DIALOG, dialog, None).unwrap();
        for (id, choice) in [(LATER, Some("later")), (ANSWERED, None)] {
            let answer = crate::AnswerIn {
                choice: choice.map(Into::into),
                note: "Hm".into(),
                for_created_at: "2026-12-01T09:00:00Z".into(),
                ask_version: 1,
                ..crate::AnswerIn::default()
            };
            store.answer_ask(id, answer).unwrap();
        }
        *clock.lock().unwrap() = "2026-12-02T10:00:00.000Z";
        let options = with(json!({ "hookVersion": "2" }));
        store.push(&role, OPTIONS, options, Some(1)).unwrap();
        let other = with(json!({ "topic": "x" }));
        store.push(&role, TAKEN_ON, other, Some(1)).unwrap();

        let board = Board::new(store);
        let nowhere = Config {
            data_dir: PathBuf::from("no-such-board"),
            ..Config::default()
        };
        let backups = Arc::new(tokio::sync::Mutex::new(Backups::new(&nowhere)));
        let sweeper = tokio::spawn(rounds(board.clone(), backups, QUICK));
        for (now, gone) in [
            ("2026-12-04T09:59:59.999Z", &[][..]),
            ("2026-12-04T10:00:00.000Z", &[QUESTION]),
            ("2026-12-05T10:00:00.000Z", &[QUESTION, OPTIONS]),
            ("2026-12-10T10:00:00.000Z", &[QUESTION, OPTIONS]),
        ] {
            *clock.lock().unwrap() = now;
            tokio::time::sleep(30 * QUICK.every).await;
            let withdrawn = |s: &mut Store| s.list(None, Some("withdrawn")).unwrap();
            let withdrawn = board.call_once(withdrawn).await.unwrap();
            let ids: Vec<_> = withdrawn.iter().map(|ask| &*ask.id).collect();
            assert_eq!(ids, gone, "{now}");
        }
        let last = |s: &mut Store| s.events_since(0, 100).unwrap().pop().unwrap();
        let last = board.call_once(last).await.unwrap();
        assert_eq!((&*last.kind, &*last.actor), ("ask.withdrawn", "@board"));
        sweeper.abort();
    }

    /// A board with one ask and a folder for its backups that isn't there yet.
    fn board_in(name: &str) -> (PathBuf, Board, Config) {
        let root = std::env::temp_dir().join(format!("keelboard-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let config = Config {
            data_dir: root.join("data"),
            backup_dir: Some(root.join("folder")),
            ..Config::default()
        };
        std::fs::create_dir_all(&config.data_dir).unwrap();
        let mut store = Store::open(config.db_path()).unwrap();
        let role = Role::new("ops").unwrap();
        store.push(&role, "q", ask(), None).unwrap();
        (root, Board::new(store), config)
    }

    /// What an open page waits for.
    async fn change(board: &Board) -> Health {
        let cursor = board.call_once(|s| s.cursor().unwrap()).await.unwrap();
        let beside = board.beside();
        assert!(board.moved_or_changed_beside(cursor, beside, WAIT).await);
        board.backups()
    }

    #[tokio::test]
    async fn an_open_page_hears_that_the_backups_have_stopped_and_that_they_work_again() {
        let (root, board, config) = board_in("rounds");
        assert_eq!(board.backups(), Health::default(), "nothing is known yet");
        let backups = Arc::new(tokio::sync::Mutex::new(Backups::new(&config)));
        let rounds = tokio::spawn(rounds(board.clone(), backups, QUICK));
        let health = change(&board).await;
        assert_eq!(health.trouble.unwrap().why, Why::Missing);
        let beside = board.beside();
        tokio::time::sleep(10 * QUICK.every).await;
        assert_eq!(board.beside(), beside, "each round woke the pages");
        std::fs::create_dir(root.join("folder")).unwrap();
        assert_eq!(change(&board).await.state, State::Working);
        rounds.abort();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The first round hangs in its clock until the test lets it go.
    #[tokio::test]
    async fn a_round_that_runs_changes_nothing_until_it_has_run_for_too_long() {
        let (root, board, config) = board_in("stuck");
        std::fs::create_dir(root.join("folder")).unwrap();
        let (go_on, held) = std::sync::mpsc::channel::<()>();
        let held = Mutex::new(held);
        let backups = Backups::new(&config).with_clock(move || {
            // Only the first call waits: after that nobody holds the other end.
            let _ = held.lock().unwrap().recv();
            std::time::SystemTime::now()
        });
        let backups = Arc::new(tokio::sync::Mutex::new(backups));
        let pace = Pace {
            stuck_after: Duration::from_millis(500),
            ..QUICK
        };
        let rounds = tokio::spawn(rounds(board.clone(), backups, pace));
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(board.backups(), Health::default(), "it is still running");
        let health = change(&board).await;
        assert_eq!(health.trouble.unwrap().why, Why::Stuck);
        // A request gets its answer all the while.
        board.call_once(|s| s.ping().unwrap()).await.unwrap();
        drop(go_on);
        assert_eq!(change(&board).await.state, State::Working);
        rounds.abort();
        std::fs::remove_dir_all(root).unwrap();
    }
}
