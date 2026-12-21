//! TODO(#35): axum 0.9 released → delete this module and its two hyper deps, and serve through
//! `axum::serve` with its header-read timeout and `ListenerExt::limit_connections`
//! (tokio-rs/axum#3478, #3489), its listener wrapped so each stream keeps its `WriteStall`.
//! axum 0.8.9 exposes neither limit, so until then the accept loop is ours. The silent and half-sent connection tests in `tests/server.rs` gate that move.
//!
//! hyper's plain HTTP/1 builder on purpose: hyper-util's protocol-detecting one doesn't time out a
//! connection that sends nothing (hyperium/hyper#3756).

use std::future::Future;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::server::graceful::GracefulShutdown;
use hyper_util::service::TowerToHyperService;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;

use super::stall::WriteStall;
use super::Limits;

/// What `axum::serve(listener, app).with_graceful_shutdown(stop)` does, with the request limits:
/// serves until `stop`, then closes the listener and waits for every connection to finish the
/// request it is on.
pub(super) async fn serve<F>(
    listener: TcpListener,
    app: Router,
    limits: Limits,
    stop: F,
) -> io::Result<()>
where
    F: Future<Output = ()> + Send,
{
    let mut http = http1::Builder::new();
    http.timer(TokioTimer::new())
        .header_read_timeout(limits.header_timeout);
    let slots = Arc::new(Semaphore::new(limits.max_connections));
    let graceful = GracefulShutdown::new();
    tokio::pin!(stop);
    loop {
        // The slot comes before `accept`: over the cap, new clients wait in the listen backlog.
        let (slot, stream) = tokio::select! {
            () = &mut stop => break,
            next = async {
                let slot = Arc::clone(&slots).acquire_owned().await;
                (slot, accept(&listener).await)
            } => next,
        };
        let slot = slot.expect("the connection semaphore is never closed");
        let service = TowerToHyperService::new(app.clone());
        let io = TokioIo::new(WriteStall::new(stream, limits.write_timeout));
        let conn = graceful.watch(http.serve_connection(io, service));
        tokio::spawn(async move {
            // A connection error (a timeout, a reset) ends only that connection.
            let _ = conn.await;
            drop(slot);
        });
    }
    drop(listener);
    graceful.shutdown().await;
    Ok(())
}

/// The next connection. Errors on one connection are skipped; others (out of file descriptors)
/// pause accepting for a second, as `axum::serve` does, rather than end the server.
async fn accept(listener: &TcpListener) -> TcpStream {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => return stream,
            Err(e) if is_connection_error(&e) => {}
            Err(e) => {
                eprintln!("keelboard: accept: {e}");
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
    }
}

fn is_connection_error(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::ConnectionRefused
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::ConnectionReset
    )
}
