//! The process lifecycle: open the store, bind, serve until told to stop, drain, close the store.

use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use axum::Router;
use thiserror::Error;
use tokio::net::TcpListener;
use tokio::sync::oneshot;

use crate::access::{Access, AccessError};
use crate::api::Api;
use crate::config::{Config, ConfigError};
use crate::data_dir::{self, DirLock};
use crate::http::{self, Board, HostPolicy};
use crate::store::Store;

// TODO(#35): axum 0.9 released → back to `axum::serve`; see the module.
mod accept;
mod stall;

/// Why the process could not start or stop cleanly; `main` prints it and exits 1.
#[derive(Debug, Error)]
pub enum ServerError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error("data dir {path}: {source}")]
    DataDir { path: PathBuf, source: io::Error },
    #[error("an import into {0} is running")]
    Importing(PathBuf),
    /// Starting would show an empty board where the owner expects the restored one.
    #[error("an import into {0} did not finish: run it again, or empty the directory to start a new board")]
    UnfinishedImport(PathBuf),
    #[error(transparent)]
    Access(#[from] AccessError),
    #[error("store {path}: {source}")]
    Store { path: PathBuf, source: crate::Error },
    #[error("bind {addr}: {source}")]
    Bind { addr: SocketAddr, source: io::Error },
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// What a client may hold: a connection, the time to send a request head, the time a response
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

/// Serves `app` within `limits` until `shutdown` resolves, then stops accepting and gives in-flight
/// requests, and the `board` calls they started, `limits.drain` to finish; waiting polls are answered
/// at once. A timed-out drain leaves the rest to the runtime's shutdown.
pub async fn serve<F>(
    listener: TcpListener,
    app: Router,
    board: &Board,
    limits: Limits,
    shutdown: F,
) -> io::Result<Stopped>
where
    F: Future<Output = ()> + Send + 'static,
{
    let (fired_tx, fired_rx) = oneshot::channel();
    let polled = board.clone();
    let graceful = async move {
        shutdown.await;
        polled.end_waits();
        let _ = fired_tx.send(());
    };
    let mut server = tokio::spawn(accept::serve(listener, app, limits, graceful));
    if fired_rx.await.is_err() {
        // The server ended on its own, before any stop.
        return server
            .await
            .map_err(io::Error::other)?
            .map(|()| Stopped::Drained);
    }
    let drained = async {
        (&mut server).await.map_err(io::Error::other)??;
        board.idle().await;
        Ok::<_, io::Error>(())
    };
    match tokio::time::timeout(limits.drain, drained).await {
        Ok(result) => result.map(|()| Stopped::Drained),
        Err(_) => {
            server.abort();
            Ok(Stopped::DrainTimedOut)
        }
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
    // Held until the store is closed: an import refuses a data dir a server uses.
    let _lock = claim(&config.data_dir)?;
    // Opened again for each request; a damaged one stops the start, before the store is migrated.
    drop(Access::open(&config.data_dir)?);
    let path = config.db_path();
    let store = Store::open(&path).map_err(|source| ServerError::Store {
        path: path.clone(),
        source,
    })?;
    let store = store.with_blob_quota(config.blob_quota);
    let board = Board::new(store);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let stopped = runtime.block_on(listen(config, &board));
    // Drop the tasks a timed-out drain left behind; don't wait on a store call still running.
    runtime.shutdown_background();
    let stopped = stopped?;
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

async fn listen(config: &Config, board: &Board) -> Result<Stopped, ServerError> {
    let stop = stop_signal()?;
    let addr = SocketAddr::new(config.bind, config.port);
    let listener = TcpListener::bind(addr)
        .await
        .map_err(|source| ServerError::Bind { addr, source })?;
    println!(
        "keelboard {} listening on {} (store {})",
        env!("CARGO_PKG_VERSION"),
        listener.local_addr()?,
        config.db_path().display()
    );
    let app = http::router(
        board.clone(),
        HostPolicy::new(&config.allowed_hosts),
        Api::from(config),
    );
    let drain = config.drain;
    let sweeper = tokio::spawn(sweep(board.clone(), SWEEP_EVERY));
    let stop = async move {
        stop.await;
        // A call it has started still finishes: the drain waits for the store.
        sweeper.abort();
        println!("keelboard stopping: draining requests for up to {drain:?}");
    };
    let stopped = serve(listener, app, board, Limits::from(config), stop).await?;
    if stopped == Stopped::DrainTimedOut {
        println!("keelboard: drain timed out, open requests were cut");
    }
    Ok(stopped)
}

/// How far past its seven days an ended ask, or a file in no ask, can stay.
const SWEEP_EVERY: Duration = Duration::from_secs(60 * 60);

/// Clears overdue asks and files (ADR-0012), first at the start and then `every` so often. A failed
/// round costs nothing but time: the next one finds the same ones.
async fn sweep(board: Board, every: Duration) {
    loop {
        match board.call(Store::expire).await {
            Ok(Ok(_)) => {}
            Ok(Err(e)) => eprintln!("keelboard: clearing old asks: {e}"),
            Err(e) => eprintln!("keelboard: clearing old asks: {e}"),
        }
        tokio::time::sleep(every).await;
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
    use crate::Role;

    /// The ask's time runs out while the board is up and nobody calls it: the next round clears it, and
    /// an open page hears of it.
    #[tokio::test]
    async fn a_running_board_clears_an_ask_once_its_time_is_over() {
        let clock = Arc::new(Mutex::new("2026-12-01T10:00:00.000Z"));
        let read = Arc::clone(&clock);
        let store = Store::open_in_memory().unwrap();
        let mut store = store.with_clock(move || read.lock().unwrap().to_string());
        let role = Role::new("ops").unwrap();
        let ask = json!({
            "title": "t", "question": "q", "status": "open", "createdAt": "2026-12-01T09:00:00Z", "role": "ops"
        });
        store.push(&role, "q", ask, None).unwrap();
        store.withdraw(&role, "q", 1, "moot").unwrap();
        let cursor = store.cursor().unwrap();
        let board = Board::new(store);
        let sweeper = tokio::spawn(sweep(board.clone(), Duration::from_millis(10)));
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
}
