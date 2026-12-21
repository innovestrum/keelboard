//! An app served in-process on a loopback port: what `tests/server.rs` and `tests/api.rs` share.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use axum::Router;
use keelboard::http::Board;
use keelboard::server::serve;
use keelboard::{Limits, Stopped};
use tokio::sync::oneshot;

/// A fresh directory per test under the system temp dir; removed by the test that made it.
pub fn temp_dir() -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "keelboard-test-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub const WAIT: Duration = Duration::from_secs(10);

pub struct Running {
    pub addr: SocketAddr,
    pub stop: oneshot::Sender<()>,
    /// Signals once `serve` has seen the stop.
    pub fired: mpsc::Receiver<()>,
    pub done: mpsc::Receiver<Stopped>,
}

/// Serves `app` on a free loopback port in its own runtime, shut down the way `server::run` does it.
pub fn start(app: Router, board: Board, limits: Limits) -> Running {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel::<()>();
    let (fired_tx, fired) = mpsc::channel();
    let (done_tx, done) = mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let result = rt.block_on(async move {
            let listener = tokio::net::TcpListener::from_std(listener).unwrap();
            let shutdown = async move {
                let _ = stopped.await;
                fired_tx.send(()).unwrap();
            };
            serve(listener, app, &board, limits, shutdown).await
        });
        rt.shutdown_background();
        done_tx.send(result.unwrap()).unwrap();
    });
    Running {
        addr,
        stop,
        fired,
        done,
    }
}

/// Sends the stop and waits until `serve` has seen it.
pub fn fire(server: Running) -> (mpsc::Receiver<Stopped>, SocketAddr) {
    server.stop.send(()).unwrap();
    server.fired.recv_timeout(WAIT).unwrap();
    (server.done, server.addr)
}

pub fn stop(server: Running) -> Stopped {
    fire(server).0.recv_timeout(WAIT).unwrap()
}
