//! An app served in-process on a loopback port, for the tests that need a real socket.

#![allow(dead_code)] // compiled into each test file that names it, and `tests/cli.rs` always says where

use std::net::SocketAddr;
use std::sync::mpsc;
use std::time::Duration;

use axum::Router;
use keelboard::http::Board;
use keelboard::server::serve;
use keelboard::{Limits, Stopped};
use tokio::sync::oneshot;

// `computer.rs` has it too, and a test file can have both: then each copy takes a block of ports of its own.
#[allow(clippy::duplicate_mod)]
#[path = "port.rs"]
mod port;
use port::free_port;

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
    start_at("127.0.0.1:0".parse().unwrap(), app, board, limits)
}

/// At port 0 it takes one that stays its own while it is stopped. The system would give its own to somebody else.
pub fn start_at(mut addr: SocketAddr, app: Router, board: Board, limits: Limits) -> Running {
    if addr.port() == 0 {
        addr.set_port(free_port());
    }
    let listener = std::net::TcpListener::bind(addr).unwrap();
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
            serve(vec![(listener, app)], &board, limits, shutdown).await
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
