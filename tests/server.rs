//! The server over real sockets: the Host/Origin guard, the health route, and the stop lifecycle,
//! in-process through `serve` and as the binary under a real SIGTERM.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use axum::routing::post;
use axum::Router;
use keelboard::http::{router, Board, HostPolicy};
use keelboard::server::serve;
use keelboard::{Role, Stopped, Store};
use serde_json::json;
use tokio::sync::oneshot;

/// A fresh directory per test under the system temp dir; removed by the test that made it.
fn temp_dir() -> PathBuf {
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

fn wal(db: &Path) -> PathBuf {
    let mut p = db.as_os_str().to_owned();
    p.push("-wal");
    PathBuf::from(p)
}

struct Running {
    addr: SocketAddr,
    stop: oneshot::Sender<()>,
    /// Signals once `serve` has seen the stop.
    fired: mpsc::Receiver<()>,
    done: mpsc::Receiver<Stopped>,
}

/// Serves `app` on a free loopback port in its own runtime, shut down the way `server::run` does it.
fn start(app: Router, board: Board, drain: Duration) -> Running {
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
            serve(listener, app, &board, drain, shutdown).await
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

/// One HTTP/1.x request with exactly the headers given; returns the status code and the body.
fn request(addr: SocketAddr, head: &str) -> (u16, String) {
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    s.write_all(format!("{head}\r\nConnection: close\r\n\r\n").as_bytes())
        .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    let status = out.split(' ').nth(1).unwrap().parse().unwrap();
    let body = out.split_once("\r\n\r\n").unwrap().1.to_owned();
    (status, body)
}

fn get(addr: SocketAddr, path: &str, headers: &[&str]) -> (u16, String) {
    let mut head = format!("GET {path} HTTP/1.1");
    for h in headers {
        head.push_str("\r\n");
        head.push_str(h);
    }
    request(addr, &head)
}

fn board_app() -> Running {
    let board = Board::new(Store::open_in_memory().unwrap());
    let app = router(
        board.clone(),
        HostPolicy::new(&["mac.tailnet.ts.net".into()]),
    );
    start(app, board, Duration::from_secs(5))
}

const WAIT: Duration = Duration::from_secs(10);

/// Sends the stop and waits until `serve` has seen it.
fn fire(server: Running) -> (mpsc::Receiver<Stopped>, SocketAddr) {
    server.stop.send(()).unwrap();
    server.fired.recv_timeout(WAIT).unwrap();
    (server.done, server.addr)
}

fn stop(server: Running) -> Stopped {
    fire(server).0.recv_timeout(WAIT).unwrap()
}

#[test]
fn health_answers_on_loopback_names() {
    let server = board_app();
    let port = server.addr.port();
    for host in [
        format!("127.0.0.1:{port}"),
        format!("localhost:{port}"),
        "mac.tailnet.ts.net".into(),
    ] {
        assert_eq!(
            get(server.addr, "/healthz", &[&format!("Host: {host}")]),
            (200, "ok\n".into()),
            "{host}"
        );
    }
    assert_eq!(stop(server), Stopped::Drained);
}

#[test]
fn foreign_host_is_refused_on_every_path() {
    let server = board_app();
    for path in ["/healthz", "/no-such-route"] {
        let (status, _) = get(server.addr, path, &["Host: rebind.evil.example:8080"]);
        assert_eq!(status, 421, "{path}");
    }
    let (status, _) = request(server.addr, "GET /healthz HTTP/1.0");
    assert_eq!(status, 421, "no Host at all");
    let (status, _) = get(
        server.addr,
        "http://evil.example/healthz",
        &["Host: localhost"],
    );
    assert_eq!(status, 421, "absolute URI naming a foreign host");
    stop(server);
}

#[test]
fn foreign_origin_is_refused_own_origin_passes() {
    let server = board_app();
    let port = server.addr.port();
    let host = format!("Host: 127.0.0.1:{port}");
    for (origin, want) in [
        ("https://evil.example".to_owned(), 403),
        ("null".into(), 403),
        (format!("http://127.0.0.1:{port}"), 200),
        ("https://mac.tailnet.ts.net".into(), 200),
    ] {
        let (status, _) = get(
            server.addr,
            "/healthz",
            &[&host, &format!("Origin: {origin}")],
        );
        assert_eq!(status, want, "{origin}");
    }
    stop(server);
}

/// Routes whose store write waits at a gate while holding the store, and say when they got there:
/// `/write` answers after the write, `/write-detached` at once, leaving the call running.
fn gated_write(board: &Board) -> (Router, mpsc::Receiver<()>, mpsc::Sender<()>) {
    let (entered_tx, entered) = mpsc::channel();
    let (release, gate) = mpsc::channel::<()>();
    let gate = Arc::new(Mutex::new(gate));
    let board = board.clone();
    let write = move || {
        let (board, entered_tx, gate) = (board.clone(), entered_tx.clone(), gate.clone());
        async move {
            board
                .call(move |store| {
                    entered_tx.send(()).unwrap();
                    gate.lock().unwrap().recv().unwrap();
                    store.push(Role::Engineering, "q8-1", ask(), None).unwrap();
                })
                .await
                .unwrap();
        }
    };
    let detached = write.clone();
    let app = Router::new()
        .route(
            "/write",
            post(move || {
                let write = write();
                async move {
                    write.await;
                    "written\n"
                }
            }),
        )
        .route(
            "/write-detached",
            post(move || {
                tokio::spawn(detached());
                async { "accepted\n" }
            }),
        );
    (app, entered, release)
}

fn ask() -> serde_json::Value {
    json!({
        "issue": 8, "title": "Drain", "ask": "Does the write land?", "status": "open",
        "createdAt": "2026-12-21T10:00:00.000Z", "coordinator": "engineering",
        "context": ["A stop arrives mid-write."],
        "options": [{ "key": "a", "label": "Yes" }], "recommended": "a"
    })
}

fn post_to(addr: SocketAddr, path: &str) -> JoinHandle<(u16, String)> {
    let head = format!("POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0");
    std::thread::spawn(move || request(addr, &head))
}

/// The store after a drain: closed cleanly, no WAL left, and the gated write in it.
fn assert_write_landed(board: &Board, db: &Path) {
    let store = board.take().expect("no call holds the store after a drain");
    store.shutdown().unwrap();
    assert!(
        !wal(db).exists(),
        "a clean close checkpoints and removes the WAL"
    );
    let reopened = Store::open(db).unwrap();
    assert!(
        reopened.ask("q8-1").unwrap().is_some(),
        "the drained write is in the database"
    );
}

#[test]
fn stop_mid_write_drains_it_and_closes_the_store() {
    let dir = temp_dir();
    let db = dir.join("board.db");
    let board = Board::new(Store::open(&db).unwrap());
    let (app, entered, release) = gated_write(&board);
    let server = start(app, board.clone(), WAIT);

    let client = post_to(server.addr, "/write");
    entered.recv_timeout(WAIT).unwrap();
    let (done, _) = fire(server);
    // The stop has been seen while the write holds the store; the write must still land and be answered.
    release.send(()).unwrap();

    assert_eq!(client.join().unwrap(), (200, "written\n".into()));
    assert_eq!(done.recv_timeout(WAIT).unwrap(), Stopped::Drained);
    assert_write_landed(&board, &db);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_store_call_that_outlived_its_request_is_drained_too() {
    let dir = temp_dir();
    let db = dir.join("board.db");
    let board = Board::new(Store::open(&db).unwrap());
    let (app, entered, release) = gated_write(&board);
    let server = start(app, board.clone(), WAIT);

    assert_eq!(
        post_to(server.addr, "/write-detached").join().unwrap().0,
        200
    );
    entered.recv_timeout(WAIT).unwrap();
    let (done, _) = fire(server);
    // No connection is open, but a call still holds the store: the drain must wait for it.
    assert!(
        done.recv_timeout(Duration::from_millis(300)).is_err(),
        "serve returned while a store call was running"
    );
    release.send(()).unwrap();

    assert_eq!(done.recv_timeout(WAIT).unwrap(), Stopped::Drained);
    assert_write_landed(&board, &db);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn drain_is_bounded_by_a_hung_request() {
    let dir = temp_dir();
    let db = dir.join("board.db");
    let board = Board::new(Store::open(&db).unwrap());
    let (app, entered, release) = gated_write(&board);
    let server = start(app, board.clone(), Duration::from_millis(300));

    let _client = post_to(server.addr, "/write");
    entered.recv_timeout(WAIT).unwrap();
    let t0 = Instant::now();
    assert_eq!(stop(server), Stopped::DrainTimedOut);
    assert!(
        t0.elapsed() < Duration::from_secs(5),
        "stop took {:?}",
        t0.elapsed()
    );

    // The hung call still holds the store, so nothing may close it under the call's feet.
    assert!(
        board.take().is_none(),
        "the hung call still holds the store"
    );
    release.send(()).unwrap();
    let deadline = Instant::now() + WAIT;
    let store = loop {
        if let Some(store) = board.take() {
            break store;
        }
        assert!(Instant::now() < deadline, "the store was never released");
        std::thread::sleep(Duration::from_millis(20));
    };
    store.shutdown().unwrap();
    Store::open(&db).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}

// ---- the binary ----

fn binary(dir: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_keelboard"));
    cmd.env_clear()
        .env("KEELBOARD_DATA_DIR", dir)
        .env("KEELBOARD_PORT", "0")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    cmd
}

fn wait_exit(child: &mut std::process::Child) -> std::process::ExitStatus {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() > deadline {
            child.kill().unwrap();
            panic!("keelboard did not exit");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(unix)]
#[test]
fn binary_stops_cleanly_on_sigterm() {
    let dir = temp_dir();
    let mut child = binary(&dir).spawn().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    stdout.read_line(&mut line).unwrap();
    let addr: SocketAddr = line
        .split_whitespace()
        .skip_while(|w| *w != "on")
        .nth(1)
        .unwrap_or_else(|| panic!("no address in {line:?}"))
        .parse()
        .unwrap();
    assert_eq!(get(addr, "/healthz", &["Host: localhost"]).0, 200);

    let kill = std::process::Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(kill.success());
    let status = wait_exit(&mut child);
    let mut rest = String::new();
    stdout.read_to_string(&mut rest).unwrap();
    assert!(status.success(), "{status}: {rest}");
    assert!(rest.contains("store closed"), "{rest}");

    let db = dir.join("board.db");
    assert!(!wal(&db).exists(), "SIGTERM closes SQLite, leaving no WAL");
    Store::open(&db).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}

fn start_fails(cmd: &mut std::process::Command) -> String {
    let mut child = cmd.spawn().unwrap();
    let status = wait_exit(&mut child);
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    assert_eq!(status.code(), Some(1), "{stderr}");
    stderr
}

#[test]
fn binary_refuses_to_start_on_bad_config_busy_port_or_bad_data_dir() {
    let dir = temp_dir();
    let err = start_fails(binary(&dir).env("KEELBOARD_PORT", "eighty"));
    assert!(err.contains("KEELBOARD_PORT"), "{err}");

    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    let err = start_fails(binary(&dir).env("KEELBOARD_PORT", &port));
    assert!(err.contains("bind 127.0.0.1:"), "{err}");

    let file = dir.join("not-a-dir");
    std::fs::write(&file, b"").unwrap();
    let err = start_fails(&mut binary(&file));
    assert!(err.contains("data dir"), "{err}");
    std::fs::remove_dir_all(dir).unwrap();
}
