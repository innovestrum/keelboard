//! What the board page relies on, over real sockets: the board as JSON, the poll, answering and
//! removing, and every refusal with its status and code (ADR-0009).

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use axum::http::HeaderMap;
use keelboard::api::OwnerGate;
use keelboard::http::{router, Board, HostPolicy};
use keelboard::store::MAX_DOC_BYTES;
use keelboard::{AnswerIn, Api, Config, Limits, Role, Stopped, Store};
use serde_json::{json, Value};

#[path = "common/serving.rs"]
mod serving;
use serving::{start, stop, Running, WAIT};
#[path = "common/temp.rs"]
mod temp;
use temp::temp_dir;

const T1: &str = "2026-12-21T09:00:00Z";
const T2: &str = "2026-12-21T09:30:00Z";
/// Far below the poll's wait, far above what an answer that doesn't wait takes.
const SOON: Duration = Duration::from_secs(3);
const JSON: &str = "Content-Type: application/json";

fn role() -> Role {
    Role::new("engineering").unwrap()
}

fn ask(created: &str) -> Value {
    json!({
        "title": "Guest orders", "question": "Do we keep them?", "status": "open",
        "createdAt": created, "role": "engineering",
        "options": [{ "key": "a", "label": "Keep" }, { "key": "b", "label": "Remove" }]
    })
}

fn push(store: &mut Store, id: &str) {
    store.push(&role(), id, ask(T1), None).unwrap();
}

fn api() -> Api {
    Api::from(&Config::default())
}

fn serve(store: Store, api: Api, limits: Limits) -> (Running, Board) {
    let board = Board::new(store);
    let app = router(board.clone(), HostPolicy::new(&[]), api);
    (start(app, board.clone(), limits), board)
}

/// A server over an in-memory board that `fill` has written to.
fn board_with(fill: impl FnOnce(&mut Store)) -> (Running, Board) {
    let mut store = Store::open_in_memory().unwrap();
    fill(&mut store);
    serve(store, api(), Limits::from(&Config::default()))
}

/// Runs `f` on the board as another client of the same server would.
fn write<T: Send + 'static>(board: &Board, f: impl FnOnce(&mut Store) -> T + Send + 'static) -> T {
    let rt = tokio::runtime::Builder::new_current_thread().build();
    rt.unwrap().block_on(board.call_once(f)).unwrap()
}

/// Status, lowercased head and JSON body (null when there is none).
type Reply = (u16, String, Value);

fn reply(mut s: TcpStream) -> Reply {
    s.set_read_timeout(Some(WAIT)).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    let (head, body) = out.split_once("\r\n\r\n").unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    let body = serde_json::from_str(body).unwrap_or(Value::Null);
    (status, head.to_ascii_lowercase(), body)
}

fn open(addr: SocketAddr, line: &str, headers: &[&str]) -> TcpStream {
    let mut s = TcpStream::connect(addr).unwrap();
    let mut head = format!("{line} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n");
    for h in headers {
        head.push_str(h);
        head.push_str("\r\n");
    }
    s.write_all((head + "\r\n").as_bytes()).unwrap();
    s
}

fn get(addr: SocketAddr, path: &str) -> Reply {
    reply(open(addr, &format!("GET {path}"), &[]))
}

fn post_with(addr: SocketAddr, path: &str, headers: &[&str], body: &str) -> Reply {
    let length = format!("Content-Length: {}", body.len());
    let headers = [headers, &[&length]].concat();
    let mut s = open(addr, &format!("POST {path}"), &headers);
    s.write_all(body.as_bytes()).unwrap();
    reply(s)
}

fn post(addr: SocketAddr, path: &str, body: &Value) -> Reply {
    post_with(addr, path, &[JSON], &body.to_string())
}

fn assert_refused(reply: &Reply, status: u16, code: &str, case: &str) {
    let got = (reply.0, reply.2["code"].as_str().unwrap_or_default());
    assert_eq!(got, (status, code), "{case}: {reply:?}");
    assert!(reply.2["message"].is_string(), "{case}: {reply:?}");
}

// ---- reading ----

/// Neither in what the page reads nor in what wakes it, and its id is one the page has never heard of.
#[test]
fn a_draft_is_not_on_the_page_and_wakes_no_poll() {
    let (server, board) = board_with(|s| push(s, "open"));
    let before = get(server.addr, "/api/board").2;
    let waiting = poll(server.addr, &before["cursor"]);
    let mut doc = ask(T2);
    doc["status"] = json!("draft");
    write(&board, move |s| s.push(&role(), "q", doc, None).unwrap());
    std::thread::sleep(Duration::from_millis(300));
    assert!(!waiting.is_finished(), "a draft woke the page");
    let during = get(server.addr, "/api/board").2;
    assert_eq!(
        (&during["asks"], &during["cursor"]),
        (&before["asks"], &before["cursor"])
    );
    for (route, body) in [
        ("answer", json!({ "choice": "a", "note": "", "for": T2 })),
        ("remove", json!({ "for": T2 })),
        ("remove", json!({ "for": T1 })),
    ] {
        let refused = post(server.addr, &format!("/api/asks/q/{route}"), &body);
        assert_refused(&refused, 404, "not_found", route);
    }
    write(&board, |s| s.publish(&role(), "q", 1).unwrap());
    let woken = waiting.join().unwrap().2;
    assert_eq!(woken["asks"][1]["id"], "q");
    assert_eq!(woken["asks"][1]["status"], "open");
    stop(server);
}

#[test]
fn the_board_shows_open_and_ended_asks_and_answers() {
    let mut store = Store::open_in_memory().unwrap();
    for id in ["open", "withdrawn", "removed", "acknowledged"] {
        push(&mut store, id);
    }
    store.withdraw(&role(), "withdrawn", 1, "moot").unwrap();
    store.remove("removed").unwrap();
    store.remove("acknowledged").unwrap();
    store.settle(&role(), "acknowledged", None, None).unwrap();
    let api = Api {
        project_name: Some("Guest shop".into()),
        ..api()
    };
    let (server, _) = serve(store, api, Limits::from(&Config::default()));
    let sent = json!({ "choice": "a", "note": " only small ones ", "for": T1 });
    let (status, _, saved) = post(server.addr, "/api/asks/open/answer", &sent);
    assert_eq!((status, &saved["note"]), (200, &json!("only small ones")));

    let (status, head, board) = get(server.addr, "/api/board");
    assert_eq!(status, 200);
    assert!(head.contains("content-type: application/json"), "{head}");
    assert!(head.contains("cache-control: no-store"), "{head}");
    assert_eq!(board["name"], "Guest shop");
    assert_eq!(board["cursor"], 9);
    let shown = |n: usize| (&board["asks"][n]["id"], &board["asks"][n]["status"]);
    assert_eq!(shown(0), (&json!("open"), &json!("open")));
    assert_eq!(shown(1), (&json!("withdrawn"), &json!("withdrawn")));
    assert_eq!(board["asks"].as_array().unwrap().len(), 2);
    assert_eq!(board["answers"], json!({ "open": saved }));
    stop(server);
}

#[test]
fn the_board_names_each_files_kind_and_only_hints_at_project_data() {
    let (server, _) = board_with(|s| {
        let mut files = Vec::new();
        for ty in ["image/png", "audio/ogg", "video/webm", "image/svg+xml"] {
            files.push(json!({ "name": ty, "url": s.put_blob(b"x", ty).unwrap().id.url() }));
        }
        files.push(json!({ "name": "gone", "url": format!("/_blob/{}", "0".repeat(32)) }));
        let mut full = ask(T1);
        full["files"] = files.into();
        full["project"] = json!({ "secretish": 118 });
        s.push(&role(), "full", full, None).unwrap();
        push(s, "plain");
    });
    let (_, _, board) = get(server.addr, "/api/board");
    let files = board["asks"][0]["files"].as_array().unwrap();
    let kinds: Vec<_> = files.iter().map(|f| &f["kind"]).collect();
    assert_eq!(kinds, ["picture", "sound", "video", "download", "missing"]);
    assert_eq!(board["asks"][0]["hasProject"], true);
    assert_eq!(board["asks"][1]["hasProject"], false);
    assert!(!board.to_string().contains("secretish"), "{board}");
    stop(server);
}

#[test]
fn a_bad_cursor_is_refused_and_one_from_another_board_answers_at_once() {
    let (server, _) = board_with(|s| push(s, "q"));
    for query in ["since=", "since=x", "since=-1", "since=+1", "sinse=1"]
        .into_iter()
        .chain(["since=1&since=2", "since=99999999999999999999"])
    {
        let refused = get(server.addr, &format!("/api/board?{query}"));
        assert_refused(&refused, 400, "bad_cursor", query);
    }
    for query in ["", "?", "?since=0", "?since=999"] {
        let t0 = Instant::now();
        let (status, _, board) = get(server.addr, &format!("/api/board{query}"));
        assert_eq!((status, &board["cursor"]), (200, &json!(1)), "{query}");
        assert!(t0.elapsed() < SOON, "{query} waited");
    }
    stop(server);
}

// ---- the poll ----

fn poll(addr: SocketAddr, since: &Value) -> JoinHandle<Reply> {
    let path = format!("/api/board?since={since}");
    std::thread::spawn(move || get(addr, &path))
}

#[test]
fn a_poll_waits_for_a_change_and_wakes_on_it() {
    let (server, board) = board_with(|s| push(s, "first"));
    let waiting = poll(server.addr, &json!(1));
    std::thread::sleep(Duration::from_millis(300));
    assert!(!waiting.is_finished(), "answered with nothing new");
    let t0 = Instant::now();
    write(&board, |s| push(s, "second"));
    let (_, _, woken) = waiting.join().unwrap();
    assert!(t0.elapsed() < SOON, "slept through the change");
    assert_eq!(woken["cursor"], 2);
    assert_eq!(woken["asks"][1]["id"], "second");
    stop(server);
}

#[test]
fn a_quiet_poll_ends_with_the_same_cursor() {
    let mut store = Store::open_in_memory().unwrap();
    push(&mut store, "q");
    let api = Api {
        poll_wait: Duration::from_millis(300),
        ..api()
    };
    let (server, _) = serve(store, api, Limits::from(&Config::default()));
    let t0 = Instant::now();
    let (status, _, board) = get(server.addr, "/api/board?since=1");
    assert_eq!((status, &board["cursor"]), (200, &json!(1)));
    assert!(t0.elapsed() >= Duration::from_millis(300), "didn't wait");
    stop(server);
}

/// A change that lands after a reply was read and before the next poll arrives has nobody waiting
/// for its announcement. Every other write here lands in that gap, the rest race the poll.
#[test]
fn a_change_between_two_polls_is_not_missed() {
    let (server, board) = board_with(|_| {});
    let mut cursor = json!(0);
    for n in 1..=100 {
        let waiting = (n % 2 == 0).then(|| poll(server.addr, &cursor));
        write(&board, move |s| push(s, &format!("q{n}")));
        let waiting = waiting.unwrap_or_else(|| poll(server.addr, &cursor));
        let t0 = Instant::now();
        let (_, _, seen) = waiting.join().unwrap();
        assert!(t0.elapsed() < SOON, "ask {n} was missed");
        cursor = seen["cursor"].clone();
        assert_eq!(cursor, n);
        assert_eq!(seen["asks"].as_array().unwrap().len(), n);
    }
    stop(server);
}

#[test]
fn a_stop_answers_an_open_poll_instead_of_waiting_for_it() {
    let (server, _) = board_with(|s| push(s, "q"));
    let waiting = poll(server.addr, &json!(1));
    std::thread::sleep(Duration::from_millis(300));
    let t0 = Instant::now();
    assert_eq!(stop(server), Stopped::Drained);
    assert!(t0.elapsed() < SOON, "the poll held the stop");
    assert_eq!(waiting.join().unwrap().0, 200);
}

#[test]
fn a_poll_whose_client_left_frees_its_connection() {
    let mut store = Store::open_in_memory().unwrap();
    push(&mut store, "q");
    let limits = Limits {
        max_connections: 1,
        ..Limits::from(&Config::default())
    };
    let (server, _) = serve(store, api(), limits);
    let waiting = open(server.addr, "GET /api/board?since=1", &[]);
    std::thread::sleep(Duration::from_millis(300));
    drop(waiting);
    let t0 = Instant::now();
    assert_eq!(get(server.addr, "/healthz").0, 200);
    assert!(t0.elapsed() < SOON, "the abandoned poll held the only slot");
    stop(server);
}

// ---- answering and removing ----

#[test]
fn an_answer_to_an_ask_that_is_no_longer_the_one_seen_is_refused() {
    let (server, board) = board_with(|s| {
        // As on a board restored from an export: another ask than the page has under this id.
        s.push(&role(), "replaced", ask(T2), None).unwrap();
        for id in ["settled", "withdrawn", "removed", "gone"] {
            push(s, id);
        }
        let given = AnswerIn {
            choice: Some("b".into()),
            for_created_at: T1.into(),
            ..AnswerIn::default()
        };
        s.answer_ask("settled", given).unwrap();
        s.settle(&role(), "settled", Some(1), None).unwrap();
        s.withdraw(&role(), "withdrawn", 1, "moot").unwrap();
        s.remove("removed").unwrap();
        s.withdraw(&role(), "gone", 1, "moot").unwrap();
        s.delete_now("gone").unwrap();
    });
    let before = write(&board, |s| s.cursor().unwrap());
    let sent = json!({ "choice": "a", "note": "", "for": T1 });
    for (id, status, code) in [
        ("replaced", 409, "stale"),
        ("settled", 409, "closed"),
        ("withdrawn", 409, "closed"),
        ("removed", 410, "removed"),
        ("gone", 404, "not_found"),
    ] {
        let refused = post(server.addr, &format!("/api/asks/{id}/answer"), &sent);
        assert_refused(&refused, status, code, id);
    }
    let seen = json!({ "for": T1 });
    let refused = post(server.addr, "/api/asks/settled/remove", &seen);
    assert_refused(&refused, 409, "closed", "removing a settled ask");
    assert_eq!(write(&board, |s| s.cursor().unwrap()), before);
    stop(server);
}

#[test]
fn an_answer_takes_only_choice_note_and_for() {
    let (server, board) = board_with(|s| push(s, "q"));
    let path = "/api/asks/q/answer";
    for (field, value) in [("project", json!({ "x": 1 })), ("marks", json!([]))] {
        let mut sent = json!({ "choice": "a", "note": "", "for": T1 });
        sent[field] = value;
        let refused = post(server.addr, path, &sent);
        assert_refused(&refused, 400, "malformed", field);
        let message = refused.2["message"].as_str().unwrap();
        assert!(message.contains(field), "{message}");
    }
    for body in [
        "",
        "{",
        "[]",
        r#"{"choice":"a"}"#,
        r#"{"choice":1,"for":""}"#,
    ] {
        let refused = post_with(server.addr, path, &[JSON], body);
        assert_refused(&refused, 400, "malformed", body);
    }
    for (sent, code) in [
        (json!({ "choice": "z", "for": T1 }), "invalid"),
        (json!({ "choice": null, "note": " ", "for": T1 }), "empty"),
    ] {
        assert_refused(&post(server.addr, path, &sent), 422, code, code);
    }
    assert!(write(&board, |s| s.answer("q").unwrap()).is_none());
    // An answer in the owner's own words, then "later" over it.
    for sent in [
        json!({ "note": "neither", "for": T1 }),
        json!({ "choice": "later", "for": T1 }),
    ] {
        assert_eq!(post(server.addr, path, &sent).0, 200, "{sent}");
    }
    let kinds = write(&board, |s| s.events_since(1, 9).unwrap());
    let kinds: Vec<_> = kinds.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(kinds, ["ask.answered", "ask.answered"]);
    stop(server);
}

#[test]
fn a_removal_takes_the_ask_the_owner_saw_and_no_newer_one() {
    let (server, board) = board_with(|s| push(s, "q"));
    let path = "/api/asks/q/remove";
    let newer = post(server.addr, path, &json!({ "for": T2 }));
    assert_refused(&newer, 409, "stale", "another ask under the id");
    for body in [json!({}), json!({ "for": T1, "choice": "a" })] {
        let refused = post(server.addr, path, &body);
        assert_refused(&refused, 400, "malformed", "body");
    }
    assert_eq!(get(server.addr, "/api/board").2["asks"][0]["id"], "q");
    for again in [false, true] {
        let removed = post(server.addr, path, &json!({ "for": T1 }));
        assert_eq!(removed.0, 204, "again: {again}");
    }
    assert_eq!(get(server.addr, "/api/board").2["asks"], json!([]));
    let events = write(&board, |s| s.events_since(1, 9).unwrap());
    assert_eq!(events.len(), 1, "a second removal changes nothing");
    let gone = post(server.addr, "/api/asks/none/remove", &json!({ "for": T1 }));
    assert_refused(&gone, 404, "not_found", "no such ask");
    stop(server);
}

// ---- who may call ----

const VALID: &str = r#"{"choice":"a","for":"2026-12-21T09:00:00Z"}"#;

#[test]
fn a_request_from_another_page_is_refused_before_it_reads_or_writes() {
    let (server, board) = board_with(|s| push(s, "q"));
    let path = "/api/asks/q/answer";
    for site in ["cross-site", "same-site", "garbage"] {
        let header = format!("Sec-Fetch-Site: {site}");
        let read = reply(open(server.addr, "GET /api/board", &[&header]));
        assert_refused(&read, 403, "foreign", site);
        let twice = ["Sec-Fetch-Site: same-origin", &header, JSON];
        for headers in [&twice[1..], &twice[..]] {
            let refused = post_with(server.addr, path, headers, VALID);
            assert_refused(&refused, 403, "foreign", site);
        }
    }
    let origin = "Origin: https://evil.example";
    let (status, ..) = post_with(server.addr, path, &[JSON, origin], "");
    assert_eq!(status, 403, "a foreign Origin");
    // What a form on another page can send; anything else needs a preflight, which isn't approved.
    for ty in ["text/plain", "application/x-www-form-urlencoded"] {
        let header = format!("Content-Type: {ty}");
        let refused = post_with(server.addr, path, &[&header], VALID);
        assert_refused(&refused, 415, "not_json", ty);
    }
    let untyped = post_with(server.addr, path, &[], VALID);
    assert_refused(&untyped, 415, "not_json", "no type");
    let (_, head, _) = reply(open(server.addr, &format!("OPTIONS {path}"), &[]));
    assert!(!head.contains("access-control-allow"), "{head}");
    assert!(write(&board, |s| s.answer("q").unwrap()).is_none());

    let own = ["Sec-Fetch-Site: same-origin", JSON];
    assert_eq!(post_with(server.addr, path, &own, VALID).0, 200);
    let typed = open(server.addr, "GET /api/board", &["Sec-Fetch-Site: none"]);
    assert_eq!(reply(typed).0, 200);
    stop(server);
}

#[test]
fn the_owner_gate_stands_before_every_route() {
    struct Shut;
    impl OwnerGate for Shut {
        fn admits(&self, _: &HeaderMap) -> bool {
            false
        }
    }
    let mut store = Store::open_in_memory().unwrap();
    push(&mut store, "q");
    let api = Api {
        gate: Arc::new(Shut),
        ..api()
    };
    let (server, board) = serve(store, api, Limits::from(&Config::default()));
    let read = get(server.addr, "/api/board");
    assert_refused(&read, 401, "not_owner", "read");
    for (path, body) in [("answer", VALID), ("remove", r#"{"for":""}"#)] {
        let path = format!("/api/asks/q/{path}");
        let refused = post_with(server.addr, &path, &[JSON], body);
        assert_refused(&refused, 401, "not_owner", &path);
    }
    assert_eq!(write(&board, |s| s.cursor().unwrap()), 1);
    stop(server);
}

// ---- the body limits ----

#[test]
fn an_oversized_body_is_refused_and_the_client_hears_why() {
    let (server, board) = board_with(|s| push(s, "q"));
    let path = "/api/asks/q/answer";
    let note = |len| json!({ "note": "x".repeat(len), "for": T1 }).to_string();
    let spare = MAX_DOC_BYTES - note(0).len();
    // The first fits as a request, but not as the stored answer, which also has its time.
    for len in [spare, spare + 1, 8 * MAX_DOC_BYTES] {
        let refused = post_with(server.addr, path, &[JSON], &note(len));
        assert_refused(&refused, 413, "too_big", &len.to_string());
    }
    let mut chunked = open(
        server.addr,
        &format!("POST {path}"),
        &[JSON, "Transfer-Encoding: chunked"],
    );
    let chunk = format!("{MAX_DOC_BYTES:x}\r\n{}\r\n", "x".repeat(MAX_DOC_BYTES));
    let body = format!("{chunk}{chunk}0\r\n\r\n");
    chunked.write_all(body.as_bytes()).unwrap();
    assert_refused(&reply(chunked), 413, "too_big", "no length given");
    assert!(write(&board, |s| s.answer("q").unwrap()).is_none());
    assert_eq!(post_with(server.addr, path, &[JSON], &note(60_000)).0, 200);
    stop(server);
}

#[test]
fn a_body_that_trickles_in_is_cut_after_the_body_timeout() {
    let mut store = Store::open_in_memory().unwrap();
    push(&mut store, "q");
    let api = Api {
        body_timeout: Duration::from_millis(500),
        ..api()
    };
    let (server, board) = serve(store, api, Limits::from(&Config::default()));
    let length = format!("Content-Length: {}", VALID.len());
    let mut slow = open(server.addr, "POST /api/asks/q/answer", &[JSON, &length]);
    let t0 = Instant::now();
    // Never a pause as long as the timeout: it bounds the whole body.
    for byte in &VALID.as_bytes()[..8] {
        slow.write_all(&[*byte]).unwrap();
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_refused(&reply(slow), 408, "too_slow", "trickle");
    assert!(t0.elapsed() < SOON);
    assert!(write(&board, |s| s.answer("q").unwrap()).is_none());
    stop(server);
}

// ---- a store that isn't free ----

#[test]
fn a_call_that_comes_after_the_store_was_closed_says_so() {
    let (server, board) = board_with(|s| push(s, "q"));
    board.take().unwrap().shutdown().unwrap();
    let late = post_with(server.addr, "/api/asks/q/answer", &[JSON], VALID);
    assert_refused(&late, 503, "stopping", "answer");
    let read = get(server.addr, "/api/board");
    assert_refused(&read, 503, "stopping", "read");
    stop(server);
}

#[test]
fn a_write_waits_for_a_held_database_without_holding_up_the_rest() {
    let dir = temp_dir();
    let db = dir.join("board.db");
    let mut store = Store::open(&db).unwrap();
    push(&mut store, "q");
    let (server, board) = serve(store, api(), Limits::from(&Config::default()));
    let addr = server.addr;
    let answer =
        move || std::thread::spawn(move || post_with(addr, "/api/asks/q/answer", &[JSON], VALID));
    let mut other = rusqlite::Connection::open(&db).unwrap();
    let immediate = rusqlite::TransactionBehavior::Immediate;

    let held = other.transaction_with_behavior(immediate).unwrap();
    let waiting: Vec<_> = (0..4).map(|_| answer()).collect();
    std::thread::sleep(Duration::from_millis(300));
    let t0 = Instant::now();
    assert_eq!(get(addr, "/healthz").0, 200);
    assert_eq!(get(addr, "/api/board").2["answers"], json!({}));
    assert!(t0.elapsed() < Duration::from_secs(1), "{:?}", t0.elapsed());
    assert!(waiting.iter().all(|w| !w.is_finished()));
    held.rollback().unwrap();
    for w in waiting {
        assert_eq!(w.join().unwrap().0, 200, "saved once the lock was free");
    }

    let before = write(&board, |s| s.cursor().unwrap());
    let held = other.transaction_with_behavior(immediate).unwrap();
    let seen = json!({ "for": T1 });
    let removal = std::thread::spawn(move || post(addr, "/api/asks/q/remove", &seen));
    for refused in [answer(), removal] {
        assert_refused(&refused.join().unwrap(), 503, "busy", "held past the wait");
    }
    held.rollback().unwrap();
    assert_eq!(write(&board, |s| s.cursor().unwrap()), before);
    drop(other);
    stop(server);
    std::fs::remove_dir_all(dir).unwrap();
}
