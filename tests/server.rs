//! The server over real sockets: the Host/Origin guard, the health and blob routes, the connection
//! limits, and the stop lifecycle, in-process through `serve` and as the binary under a real SIGTERM.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout};
use std::sync::mpsc;
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, LazyLock, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use axum::routing::post;
use axum::Router;
use keelboard::http::{router, Board, HostPolicy};
use keelboard::{Api, BlobId, Config, Door, Limits, Role, Stopped, Store};
use serde_json::json;

#[path = "common/owner.rs"]
mod owner;
use owner::Owner;
#[path = "common/serving.rs"]
mod serving;
use serving::{fire, start, stop, Running, WAIT};
#[path = "common/temp.rs"]
mod temp;
use temp::temp_dir;

/// Files are for the signed-in owner; `tests/door.rs` has everybody else.
static OWNER: LazyLock<Owner> =
    LazyLock::new(|| Owner::of(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("server-owner")));

fn wal(db: &Path) -> PathBuf {
    let mut p = db.as_os_str().to_owned();
    p.push("-wal");
    PathBuf::from(p)
}

/// The defaults, with the drain given.
fn drain(drain: Duration) -> Limits {
    Limits {
        drain,
        ..Limits::from(&Config::default())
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
        Api::from(&Config::default()),
    );
    start(app, board, drain(Duration::from_secs(5)))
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
    let blob = format!("/_blob/{}", "0".repeat(32));
    assert_eq!(
        get(server.addr, &blob, &["Host: rebind.evil.example"]).0,
        421
    );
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
                .call_once(move |store| {
                    entered_tx.send(()).unwrap();
                    gate.lock().unwrap().recv().unwrap();
                    let role = Role::new("engineering").unwrap();
                    store.push(&role, "q8-1", ask(), None).unwrap();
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
        "title": "Drain", "question": "Does the write land?", "status": "open",
        "createdAt": "2026-12-21T10:00:00.000Z", "role": "engineering",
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
    let server = start(app, board.clone(), drain(WAIT));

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
    let server = start(app, board.clone(), drain(WAIT));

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
    let server = start(app, board.clone(), drain(Duration::from_millis(300)));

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

// ---- the connection limits ----

const SHORT: Duration = Duration::from_millis(300);
const LONG: Duration = Duration::from_secs(60);
const HALF_SENT: &str = "GET /healthz HTTP/1.1\r\nHost: 127.0.0.1";

fn limited(header_timeout: Duration, max_connections: usize, drain: Duration) -> Running {
    let board = Board::new(Store::open_in_memory().unwrap());
    let app = router(
        board.clone(),
        HostPolicy::new(&[]),
        Api::from(&Config::default()),
    );
    let limits = Limits {
        header_timeout,
        write_timeout: LONG,
        max_connections,
        drain,
    };
    start(app, board, limits)
}

/// What the server sent before closing `s`; panics if `s` is still open after `within`.
fn read_until_closed(s: &mut TcpStream, within: Duration) -> String {
    s.set_read_timeout(Some(within)).unwrap();
    let mut out = Vec::new();
    match s.read_to_end(&mut out) {
        Ok(_) => {}
        Err(e) if e.kind() == ErrorKind::ConnectionReset => {}
        Err(e) => panic!("still open after {within:?}: {e}"),
    }
    String::from_utf8(out).unwrap()
}

#[test]
fn a_silent_half_sent_or_idle_connection_is_closed_after_the_header_timeout() {
    let server = limited(SHORT, 256, WAIT);
    let keep_alive = "GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
    for (sent, answered) in [("", false), (HALF_SENT, false), (keep_alive, true)] {
        let mut s = TcpStream::connect(server.addr).unwrap();
        s.write_all(sent.as_bytes()).unwrap();
        let t0 = Instant::now();
        let out = read_until_closed(&mut s, Duration::from_secs(5));
        assert!(
            t0.elapsed() >= SHORT / 2,
            "{sent:?} closed at once: {out:?}"
        );
        assert_eq!(
            out.starts_with("HTTP/1.1 200"),
            answered,
            "{sent:?}: {out:?}"
        );
    }
    assert_eq!(get(server.addr, "/healthz", &["Host: localhost"]).0, 200);
    assert_eq!(stop(server), Stopped::Drained);
}

#[test]
fn over_the_cap_a_client_waits_for_a_slot_and_is_then_served() {
    let server = limited(LONG, 2, WAIT);
    let mut held: Vec<TcpStream> = (0..2)
        .map(|_| TcpStream::connect(server.addr).unwrap())
        .collect();
    let (answer_tx, answer) = mpsc::channel();
    let addr = server.addr;
    std::thread::spawn(move || {
        answer_tx
            .send(get(addr, "/healthz", &["Host: localhost"]))
            .unwrap();
    });
    assert_eq!(
        answer.recv_timeout(Duration::from_millis(500)),
        Err(RecvTimeoutError::Timeout),
        "the third client was served or refused while both slots were held"
    );
    held.pop();
    assert_eq!(answer.recv_timeout(WAIT).unwrap(), (200, "ok\n".into()));
    drop(held);
    stop(server);
}

#[test]
fn drain_is_bounded_with_stuck_connections_open() {
    let server = limited(LONG, 256, SHORT);
    let _silent = TcpStream::connect(server.addr).unwrap();
    let mut half = TcpStream::connect(server.addr).unwrap();
    half.write_all(HALF_SENT.as_bytes()).unwrap();
    // Answered only once both connections above are accepted.
    assert_eq!(get(server.addr, "/healthz", &["Host: localhost"]).0, 200);
    let t0 = Instant::now();
    assert_eq!(
        stop(server),
        Stopped::DrainTimedOut,
        "the stuck connections held the drain"
    );
    assert!(
        t0.elapsed() < Duration::from_secs(3),
        "stop took {:?}",
        t0.elapsed()
    );
}

/// Reads one keep-alive answer to `GET /healthz`, leaving the connection open and idle.
fn health_kept_alive(addr: SocketAddr) -> TcpStream {
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(WAIT)).unwrap();
    s.write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .unwrap();
    let mut out = Vec::new();
    let mut buf = [0; 512];
    while !out.ends_with(b"\r\n\r\nok\n") {
        let n = s.read(&mut buf).unwrap();
        assert!(n > 0, "closed before the answer: {out:?}");
        out.extend_from_slice(&buf[..n]);
    }
    s
}

#[test]
fn a_stop_while_a_client_waits_for_a_slot_drains_at_once() {
    let server = limited(LONG, 1, WAIT);
    let _idle = health_kept_alive(server.addr);
    let mut waiting = TcpStream::connect(server.addr).unwrap();
    // Before the stop: macOS refuses socket options on a connection already reset.
    waiting.set_read_timeout(Some(WAIT)).unwrap();
    waiting
        .write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .unwrap();
    let t0 = Instant::now();
    assert_eq!(stop(server), Stopped::Drained);
    assert!(
        t0.elapsed() < Duration::from_secs(3),
        "stop took {:?}",
        t0.elapsed()
    );
    let mut out = Vec::new();
    match waiting.read_to_end(&mut out) {
        Ok(_) => assert!(
            out.is_empty(),
            "a client still waiting at the stop was served"
        ),
        Err(e) => assert_eq!(e.kind(), ErrorKind::ConnectionReset, "{e}"),
    }
}

// ---- blobs ----

/// The head (lowercased) and the body of `GET path`, read to the close.
fn fetch(addr: SocketAddr, path: &str) -> (String, Vec<u8>) {
    fetch_with(addr, &format!("GET {path}"), &[&OWNER.header()])
}

fn fetch_with(addr: SocketAddr, line: &str, headers: &[&str]) -> (String, Vec<u8>) {
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(WAIT)).unwrap();
    let headers: String = headers.iter().map(|h| format!("{h}\r\n")).collect();
    let req = format!("{line} HTTP/1.1\r\nHost: localhost\r\n{headers}Connection: close\r\n\r\n");
    s.write_all(req.as_bytes()).unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).unwrap();
    let split = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8(out[..split].to_vec()).unwrap();
    (head.to_ascii_lowercase(), out[split + 4..].to_vec())
}

fn blob_app(blobs: &[(&[u8], &str)], limits: Limits) -> (Running, Vec<String>) {
    let mut store = Store::open_in_memory().unwrap();
    let urls = blobs
        .iter()
        .map(|(bytes, ty)| store.put_blob(bytes, ty).unwrap().id.url())
        .collect();
    (serve_blobs(store, limits), urls)
}

fn serve_blobs(store: Store, limits: Limits) -> Running {
    let board = Board::new(store);
    let app = router(
        board.clone(),
        HostPolicy::new(&[]),
        Api {
            door: Door::new(&OWNER.data_dir),
            ..Api::from(&Config::default())
        },
    );
    start(app, board, limits)
}

const INERT: [&str; 2] = [
    "x-content-type-options: nosniff",
    "content-security-policy: default-src 'none'; sandbox",
];

/// Nothing runs from such a reply, and each header is there once.
fn assert_inert(head: &str, case: &str) {
    for line in INERT {
        assert_eq!(head.matches(line).count(), 1, "{case}: {line} in {head}");
    }
}

#[test]
fn a_blob_is_served_with_a_type_that_cannot_run() {
    let svg: &[u8] = b"<svg xmlns='http://www.w3.org/2000/svg' onload='alert(1)'/>";
    let (server, urls) = blob_app(
        &[(b"\x89PNG", "image/png"), (svg, "image/svg+xml")],
        drain(WAIT),
    );
    let (head, body) = fetch(server.addr, &urls[0]);
    assert!(head.starts_with("http/1.1 200"), "{head}");
    for line in [
        "content-type: image/png",
        "content-disposition: inline",
        "accept-ranges: bytes",
    ] {
        assert!(head.contains(line), "{line} missing from {head}");
    }
    assert_inert(&head, "a picture");
    assert_eq!(body, b"\x89PNG");

    let (head, body) = fetch(server.addr, &urls[1]);
    assert!(
        head.contains("content-type: application/octet-stream"),
        "{head}"
    );
    assert!(head.contains("content-disposition: attachment"), "{head}");
    assert_eq!(body, svg);

    for missing in [
        format!("/_blob/{}", "0".repeat(32)),
        urls[0].to_ascii_uppercase().replace("/_BLOB/", "/_blob/"),
        "/_blob/..%2fboard.db".into(),
        "/_blob/".into(),
    ] {
        let (head, _) = fetch(server.addr, &missing);
        assert!(head.starts_with("http/1.1 404"), "{missing}: {head}");
    }
    stop(server);
}

/// The status, the `Content-Range` and the body.
fn part_of(reply: &(String, Vec<u8>)) -> (&str, Option<&str>, &[u8]) {
    let (head, body) = reply;
    let place = head.lines().find_map(|l| l.strip_prefix("content-range: "));
    (&head["http/1.1 ".len()..][..3], place, body)
}

#[test]
fn a_player_gets_the_part_it_asks_for() {
    let clip: Vec<u8> = (0..=249).collect();
    let (server, urls) = blob_app(&[(&clip, "video/mp4"), (b"<p>", "text/html")], drain(WAIT));
    let auth = OWNER.header();
    let get = format!("GET {}", urls[0]);
    let ask = |headers: &[&str]| fetch_with(server.addr, &get, &[&[&*auth], headers].concat());

    for (range, place, bytes) in [
        ("bytes=0-", "bytes 0-249/250", &clip[..]),
        ("bytes=0-1", "bytes 0-1/250", &clip[..2]),
        ("bytes=100-199", "bytes 100-199/250", &clip[100..200]),
        ("bytes=240-9999", "bytes 240-249/250", &clip[240..]),
        ("bytes=-10", "bytes 240-249/250", &clip[240..]),
    ] {
        let reply = ask(&[&format!("Range: {range}")]);
        assert_eq!(part_of(&reply), ("206", Some(place), bytes), "{range}");
        assert_inert(&reply.0, range);
        for line in [
            "content-type: video/mp4",
            "content-disposition: inline",
            "accept-ranges: bytes",
            &format!("content-length: {}\r\n", bytes.len()),
        ] {
            assert!(reply.0.contains(line), "{range}: no {line} in {}", reply.0);
        }
    }
    for range in ["bytes=250-", "bytes=900-901", "bytes=-0"] {
        let reply = ask(&[&format!("Range: {range}")]);
        let (status, place, body) = part_of(&reply);
        assert_eq!((status, place), ("416", Some("bytes */250")), "{range}");
        assert_eq!(body, b"the range is outside the file\n");
        assert_inert(&reply.0, range);
    }
    let whole = ("200", None, &clip[..]);
    for headers in [
        &["Range: bytes=0-1,5-6"][..],
        &["Range: bytes=0-1", "Range: bytes=5-6"],
        &["Range: bytes=9-1"],
        &["Range: seconds=1-2"],
        &["Range: \u{e9}"],
        // The board gives out no mark of a version, so none can match.
        &["Range: bytes=0-1", "If-Range: \"abc\""],
        &[
            "Range: bytes=0-1",
            "If-Range: Wed, 23 Dec 2026 00:00:00 GMT",
        ],
    ] {
        let reply = ask(headers);
        assert_eq!(part_of(&reply), whole, "{headers:?}");
        assert_inert(&reply.0, headers[0]);
    }

    // Only `GET` knows ranges.
    let head = fetch_with(
        server.addr,
        &format!("HEAD {}", urls[0]),
        &[&auth, "Range: bytes=0-1"],
    );
    assert_eq!(part_of(&head), ("200", None, &b""[..]));
    assert!(head.0.contains("content-length: 250"), "{}", head.0);
    assert_inert(&head.0, "HEAD");

    // A part of a file that could carry script is a part of a download.
    let html = format!("GET {}", urls[1]);
    let html = fetch_with(server.addr, &html, &[&auth, "Range: bytes=0-1"]);
    assert_eq!(part_of(&html), ("206", Some("bytes 0-1/3"), &b"<p"[..]));
    for line in ["application/octet-stream", "attachment"] {
        assert!(html.0.contains(line), "no {line} in {}", html.0);
    }
    assert_inert(&html.0, "a part of a download");
    stop(server);
}

#[test]
fn a_refused_or_damaged_blob_is_no_part_and_runs_nothing_either() {
    let dir = temp_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let mut store = Store::open(dir.join("board.db")).unwrap();
    let [short, long, lost] = [(); 3].map(|()| store.put_blob(&[7; 100], "video/mp4").unwrap().id);
    let file = |id: BlobId| dir.join("blobs").join(id.to_string());
    let server = serve_blobs(store, drain(WAIT));
    std::fs::write(file(short), [8; 60]).unwrap();
    std::fs::write(file(long), [8; 101]).unwrap();
    std::fs::remove_file(file(lost)).unwrap();

    let auth = OWNER.header();
    let unknown = format!("/_blob/{}", "0".repeat(32));
    for (path, auth, status) in [
        (short.url(), &*auth, "500"),
        (long.url(), &auth, "500"),
        (lost.url(), &auth, "404"),
        (unknown, &auth, "404"),
        ("/_blob/%ff".into(), &auth, "400"),
        (short.url(), "Accept: */*", "401"),
    ] {
        // The part itself is still there in the damaged files, but nobody knows of what.
        for headers in [&[auth][..], &[auth, "Range: bytes=0-9"]] {
            let reply = fetch_with(server.addr, &format!("GET {path}"), headers);
            let (got, place, _) = part_of(&reply);
            assert_eq!((got, place), (status, None), "{path} {headers:?}");
            assert_inert(&reply.0, &path);
        }
    }
    let path = short.url();
    let absolute = format!("GET http://evil.example{path}");
    for (line, header, status) in [
        (format!("GET {path}"), "Origin: http://evil.example", "403"),
        (absolute, "Accept: */*", "421"),
    ] {
        let reply = fetch_with(server.addr, &line, &[&auth, header]);
        assert_eq!(part_of(&reply).0, status, "{line}");
        assert_inert(&reply.0, &line);
    }
    stop(server);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_client_that_stops_reading_a_blob_is_cut_after_the_write_timeout() {
    // Far more than the loopback socket buffers hold, so the server's writes block.
    let big = vec![b'x'; 32 << 20];
    let limits = Limits {
        header_timeout: LONG,
        write_timeout: Duration::from_secs(1),
        max_connections: 1,
        drain: WAIT,
    };
    let (server, urls) = blob_app(&[(&big, "image/png")], limits);
    let auth = OWNER.header();
    let ask = format!(
        "GET {} HTTP/1.1\r\nHost: localhost\r\n{auth}\r\n\r\n",
        urls[0]
    );

    // A slow reader that keeps reading gets it all: each pause is under the timeout.
    let mut slow = TcpStream::connect(server.addr).unwrap();
    slow.set_read_timeout(Some(WAIT)).unwrap();
    slow.write_all(ask.as_bytes()).unwrap();
    let (mut got, mut buf) = (0, vec![0; 1 << 20]);
    while got < big.len() {
        if got < 4 << 20 {
            std::thread::sleep(Duration::from_millis(300));
        }
        let n = slow.read(&mut buf).unwrap();
        assert!(n > 0, "the slow reader was cut after {got} bytes");
        got += n;
    }
    drop(slow);

    // A stalled one holds the only slot until the timeout cuts it; then the next client is served.
    let mut stalled = TcpStream::connect(server.addr).unwrap();
    stalled.write_all(ask.as_bytes()).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let t0 = Instant::now();
    assert_eq!(get(server.addr, "/healthz", &["Host: localhost"]).0, 200);
    assert!(
        t0.elapsed() >= Duration::from_millis(500),
        "served at once: the stalled reader didn't hold its slot"
    );
    let mut rest = Vec::new();
    match stalled.read_to_end(&mut rest) {
        Ok(_) => {}
        Err(e) => assert_eq!(e.kind(), ErrorKind::ConnectionReset, "{e}"),
    }
    assert!(
        rest.len() < big.len(),
        "the stalled reader got the whole blob"
    );
    stop(server);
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

fn wait_exit(child: &mut Child) -> std::process::ExitStatus {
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

/// Starts the binary and reads the address from its startup line.
fn listening(cmd: &mut std::process::Command) -> (Child, BufReader<ChildStdout>, SocketAddr) {
    let mut child = cmd.spawn().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    stdout.read_line(&mut line).unwrap();
    let addr = line
        .split_whitespace()
        .skip_while(|w| *w != "on")
        .nth(1)
        .unwrap_or_else(|| panic!("no address in {line:?}"))
        .parse()
        .unwrap();
    (child, stdout, addr)
}

#[cfg(unix)]
fn sigterm(child: &Child) {
    let kill = std::process::Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(kill.success());
}

#[cfg(unix)]
#[test]
fn binary_stops_cleanly_on_sigterm() {
    let dir = temp_dir();
    let (mut child, mut stdout, addr) = listening(&mut binary(&dir));
    assert_eq!(get(addr, "/healthz", &["Host: localhost"]).0, 200);

    sigterm(&child);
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

/// Withdraws an ask as if at `now`.
fn withdrawn_at(store: Store, id: &str, now: &'static str) -> Store {
    let role = Role::new("ops").unwrap();
    let ask = json!({
        "title": id, "question": "q", "status": "open", "createdAt": "2020-01-01T00:00:00Z", "role": "ops"
    });
    let mut store = store.with_clock(move || now.into());
    store.push(&role, id, ask, None).unwrap();
    store.withdraw(&role, id, 1, "moot").unwrap();
    store
}

/// A board that was off when their time ran out clears them as it starts.
#[test]
fn binary_clears_overdue_asks_at_the_start_and_only_those() {
    let dir = temp_dir();
    let store = Store::open(dir.join("board.db")).unwrap();
    let store = withdrawn_at(store, "overdue", "2020-01-01T00:00:00.000Z");
    withdrawn_at(store, "recent", "2999-01-01T00:00:00.000Z");
    let owner = Owner::of(&dir).header();
    let (mut child, _stdout, addr) = listening(&mut binary(&dir));
    let deadline = Instant::now() + WAIT;
    let board = loop {
        let (_, board) = get(addr, "/api/board", &["Host: localhost", &owner]);
        if !board.contains("overdue") || Instant::now() > deadline {
            break board;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(!board.contains("overdue"), "{board}");
    assert!(board.contains("recent"), "{board}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn binary_drain_is_bounded_on_sigterm_with_stuck_connections_open() {
    let dir = temp_dir();
    let (mut child, mut stdout, addr) = listening(
        binary(&dir)
            .env("KEELBOARD_DRAIN_SECS", "1")
            .env("KEELBOARD_HEADER_TIMEOUT_SECS", "60"),
    );
    let _silent = TcpStream::connect(addr).unwrap();
    let mut half = TcpStream::connect(addr).unwrap();
    half.write_all(HALF_SENT.as_bytes()).unwrap();
    assert_eq!(get(addr, "/healthz", &["Host: localhost"]).0, 200);

    let t0 = Instant::now();
    sigterm(&child);
    let status = wait_exit(&mut child);
    let mut rest = String::new();
    stdout.read_to_string(&mut rest).unwrap();
    assert!(
        t0.elapsed() < Duration::from_secs(5),
        "stop took {:?}",
        t0.elapsed()
    );
    assert!(status.success(), "{status}: {rest}");
    assert!(rest.contains("store closed"), "{rest}");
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
    let err = start_fails(binary(&dir).env("KEELBOARD_MAX_CONNECTIONS", "0"));
    assert!(err.contains("KEELBOARD_MAX_CONNECTIONS"), "{err}");
    let err = start_fails(binary(&dir).env("KEELBOARD_LANGUAGE", "ua"));
    assert!(err.contains("KEELBOARD_LANGUAGE"), "{err}");
    assert!(err.contains("en, uk, ru"), "{err}");
    let lost = "issue=https://tracker.example/issues/";
    let err = start_fails(binary(&dir).env("KEELBOARD_REF_LINKS", lost));
    assert!(err.contains("KEELBOARD_REF_LINKS"), "{err}");
    assert!(err.contains(lost), "{err}");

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
