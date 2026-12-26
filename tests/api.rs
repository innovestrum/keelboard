//! What the board page relies on, over real sockets: the board as JSON, the poll, answering and
//! removing, and every refusal with its status and code (ADR-0009). Who may call at all is in
//! `tests/door.rs`; here every request comes from the signed-in owner.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::io::Write;
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::sync::{Arc, Barrier, LazyLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use keelboard::http::{router, Board, HostPolicy};
use keelboard::store::MAX_DOC_BYTES;
use keelboard::{AnswerIn, Api, Config, Door, Limits, Role, Stopped, Store};
use serde_json::{json, Value};

#[path = "common/client.rs"]
mod client;
use client::{assert_refused, reply, Reply};
#[path = "common/lost.rs"]
mod lost;
use lost::without_file;
#[path = "common/owner.rs"]
mod owner;
use owner::Owner;
#[path = "common/serving.rs"]
mod serving;
use serving::{start, stop, Running};
#[path = "common/temp.rs"]
mod temp;
use temp::temp_dir;

const T1: &str = "2026-12-21T09:00:00Z";
const T2: &str = "2026-12-21T09:30:00Z";
/// Far below the poll's wait, far above what an answer that doesn't wait takes.
const SOON: Duration = Duration::from_secs(3);
const JSON: &str = "Content-Type: application/json";

static OWNER: LazyLock<Owner> =
    LazyLock::new(|| Owner::of(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("api-owner")));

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
    Api {
        door: Door::new(&OWNER.data_dir),
        ..Api::from(&Config::default())
    }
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

/// Signed in, on top of the `headers` given.
fn open(addr: SocketAddr, line: &str, headers: &[&str]) -> TcpStream {
    client::open(addr, line, &[headers, &[&OWNER.header()]].concat())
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
        (
            "answer",
            json!({ "choice": "a", "note": "", "for": T2, "askVersion": 1 }),
        ),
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
    store.remove("removed", None).unwrap();
    store.remove("acknowledged", None).unwrap();
    store.settle(&role(), "acknowledged", None, None).unwrap();
    let api = Api {
        project_name: Some("Guest shop".into()),
        ref_links: [("issue".into(), "https://tracker.example/{}".into())].into(),
        ..api()
    };
    let (server, _) = serve(store, api, Limits::from(&Config::default()));
    let sent = json!({ "choice": "a", "note": " only small ones ", "for": T1, "askVersion": 1 });
    let (status, _, saved) = post(server.addr, "/api/asks/open/answer", &sent);
    assert_eq!((status, &saved["note"]), (200, &json!("only small ones")));

    let (status, head, board) = get(server.addr, "/api/board");
    assert_eq!(status, 200);
    assert!(head.contains("content-type: application/json"), "{head}");
    assert!(head.contains("cache-control: no-store"), "{head}");
    let links = json!({ "issue": "https://tracker.example/{}" });
    let project = json!({ "guest-shop": { "name": "Guest shop", "refLinks": links } });
    assert_eq!(board["projects"], project);
    assert_eq!(board["cursor"], 9);
    // By `removedAt` and `settledAt` the page tells whether the agent has seen a removal.
    let has = |ask: &Value| ["withdrawnAt", "removedAt", "settledAt"].map(|at| ask[at].is_string());
    let asks = board["asks"].as_array().unwrap().iter();
    let shown: Vec<_> = asks
        .map(|a| {
            (
                a["id"].as_str().unwrap(),
                a["status"].as_str().unwrap(),
                has(a),
            )
        })
        .collect();
    let expected = [
        ("open", "open", [false; 3]),
        ("withdrawn", "withdrawn", [true, false, false]),
        ("removed", "removed", [false, true, false]),
        ("acknowledged", "settled", [false, true, true]),
    ];
    assert_eq!(shown, expected);
    assert_eq!(board["answers"], json!({ "open": saved }));
    stop(server);
}

#[test]
fn the_board_names_each_files_kind_and_only_hints_at_data() {
    let mut store = Store::open_in_memory().unwrap();
    let types = [
        "image/png",
        "audio/ogg",
        "video/mp4",
        "image/svg+xml",
        "image/gif",
    ];
    let files =
        types.map(|ty| json!({ "name": ty, "url": store.put_blob(b"x", ty).unwrap().id.url() }));
    let lost = files[4]["url"].as_str().unwrap().to_owned();
    let mut full = ask(T1);
    full["files"] = json!(files);
    full["data"] = json!({ "threshold": 118 });
    store.push(&role(), "full", full, None).unwrap();
    push(&mut store, "plain");
    let store = without_file(store, &lost);
    let (server, _) = serve(store, api(), Limits::from(&Config::default()));
    let (_, _, board) = get(server.addr, "/api/board");
    let files = board["asks"][0]["files"].as_array().unwrap();
    let kinds: Vec<_> = files.iter().map(|f| &f["kind"]).collect();
    assert_eq!(kinds, ["picture", "sound", "video", "download", "missing"]);
    assert_eq!(board["asks"][0]["data"], json!({ "threshold": 118 }));
    assert!(board["asks"][1].get("data").is_none(), "{board}");
    stop(server);
}

#[test]
fn a_bad_cursor_is_refused_and_one_from_another_board_answers_at_once() {
    let (server, _) = board_with(|s| push(s, "q"));
    for query in ["since=", "since=x", "since=-1", "since=+1", "sinse=1"]
        .into_iter()
        .chain(["since=1&since=2", "since=99999999999999999999"])
        .chain([
            "signIns=1",
            "&signIns=1",
            "since=1&signIns=",
            "since=1&signIns=x",
        ])
        .chain(["since=1&signIns=1&signIns=1", "signIns=1&since=1"])
        .chain([
            "since=1&beside=1",
            "since=1&signIns=1&beside=",
            "since=1&signIns=1&beside=x",
            "since=1&signIns=1&beside=1&beside=1",
        ])
    {
        let refused = get(server.addr, &format!("/api/board?{query}"));
        assert_refused(&refused, 400, "bad_cursor", query);
        let said = refused.2["message"].as_str().unwrap();
        assert!(
            said.contains("since=") && said.contains("signIns="),
            "{said}"
        );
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
            ask_version: 1,
            ..AnswerIn::default()
        };
        s.answer_ask("settled", given).unwrap();
        s.settle(&role(), "settled", Some(1), None).unwrap();
        s.withdraw(&role(), "withdrawn", 1, "moot").unwrap();
        s.remove("removed", None).unwrap();
        s.withdraw(&role(), "gone", 1, "moot").unwrap();
        s.delete_now("gone").unwrap();
    });
    let before = write(&board, |s| s.cursor().unwrap());
    let sent = json!({ "choice": "a", "note": "", "for": T1, "askVersion": 1 });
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

/// The page is behind by a correction. The same body is good again after a settling and a reopening, which
/// change nothing of what the owner saw.
#[test]
fn an_answer_to_a_text_that_was_corrected_since_is_refused_with_a_code_of_its_own() {
    let (server, board) = board_with(|s| push(s, "q"));
    let shown = |addr| get(addr, "/api/board").2["asks"][0]["version"].clone();
    assert_eq!(shown(server.addr), 1);
    let path = "/api/asks/q/answer";
    let seen =
        |version: i64| json!({ "choice": "a", "note": "x", "for": T1, "askVersion": version });
    write(&board, |s| {
        let mut doc = ask(T1);
        doc["options"][0]["label"] = json!("Remove them all");
        s.push(&role(), "q", doc, Some(1)).unwrap();
    });
    let before = write(&board, |s| s.cursor().unwrap());
    // The option that is gone is no reason of its own: the whole text is another one.
    for choice in ["a", "z", "later"] {
        let mut sent = seen(1);
        sent["choice"] = json!(choice);
        let refused = post(server.addr, path, &sent);
        assert_refused(&refused, 409, "ask_corrected", choice);
        assert_eq!(refused.2["version"], 2);
    }
    assert_eq!(write(&board, |s| s.cursor().unwrap()), before);
    assert_eq!(shown(server.addr), 2);
    assert_eq!(post(server.addr, path, &seen(2)).0, 200);
    write(&board, |s| {
        s.settle(&role(), "q", Some(1), None).unwrap();
        s.reopen("q").unwrap();
        assert_eq!(s.ask("q").unwrap().unwrap().version, 4);
    });
    assert_eq!(shown(server.addr), 2);
    assert_eq!(post(server.addr, path, &seen(2)).0, 200);
    stop(server);
}

#[test]
fn an_answer_takes_no_field_it_does_not_know() {
    let (server, board) = board_with(|s| push(s, "q"));
    let path = "/api/asks/q/answer";
    for (field, value) in [
        ("project", json!({ "x": 1 })),
        ("marks", json!([])),
        ("auth", json!("passkey")),
    ] {
        let mut sent = json!({ "choice": "a", "note": "", "for": T1, "askVersion": 1 });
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
        // A page of an older build, still open after an upgrade: it can't tell which text its owner saw.
        r#"{"choice":"a","note":"","for":"2026-12-21T09:00:00Z"}"#,
        r#"{"choice":"a","for":"2026-12-21T09:00:00Z","askVersion":"1"}"#,
        r#"{"choice":"a","for":"2026-12-21T09:00:00Z","askVersion":1,"data":[1]}"#,
        r#"{"choice":"a","for":"2026-12-21T09:00:00Z","askVersion":1,"template":{"name":"x","version":1}}"#,
    ] {
        let refused = post_with(server.addr, path, &[JSON], body);
        assert_refused(&refused, 400, "malformed", body);
    }
    for (sent, code) in [
        (
            json!({ "choice": "z", "for": T1, "askVersion": 1 }),
            "invalid",
        ),
        (
            json!({ "choice": null, "note": " ", "for": T1, "askVersion": 1 }),
            "empty",
        ),
    ] {
        assert_refused(&post(server.addr, path, &sent), 422, code, code);
    }
    assert!(write(&board, |s| s.answer("q").unwrap()).is_none());
    // An answer in the owner's own words, then "later" over it.
    for sent in [
        json!({ "note": "neither", "for": T1, "askVersion": 1 }),
        json!({ "choice": "later", "for": T1, "askVersion": 1 }),
    ] {
        assert_eq!(post(server.addr, path, &sent).0, 200, "{sent}");
    }
    let kinds = write(&board, |s| s.events_since(1, 9).unwrap());
    let kinds: Vec<_> = kinds.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(kinds, ["ask.answered", "ask.answered"]);
    stop(server);
}

#[test]
fn several_options_are_answered_with_a_list_and_an_empty_one_counts() {
    let (server, board) = board_with(|s| {
        push(s, "one");
        let mut ask = s.ask("one").unwrap().unwrap().doc;
        ask["several"] = json!(true);
        s.push(&role(), "many", ask, None).unwrap();
    });
    let to = |id: &str, more: Value| {
        let mut sent = json!({ "choice": null, "for": T1, "askVersion": 1 });
        for (name, value) in more.as_object().unwrap() {
            sent[name] = value.clone();
        }
        post(server.addr, &format!("/api/asks/{id}/answer"), &sent)
    };
    for choices in [json!(["a", "b"]), json!([])] {
        let saved = to("many", json!({ "choices": choices }));
        assert_eq!(
            (saved.0, &saved.2["choices"]),
            (200, &choices),
            "{}",
            saved.2
        );
    }
    assert_refused(&to("many", json!({})), 422, "empty", "nothing in it");
    assert_refused(&to("many", json!({ "choice": "a" })), 422, "invalid", "one");
    assert_refused(
        &to("one", json!({ "choices": ["a"] })),
        422,
        "invalid",
        "a list",
    );
    assert_refused(
        &to("many", json!({ "choices": "a" })),
        400,
        "malformed",
        "a text",
    );
    let kept = write(&board, |s| s.answer("many").unwrap()).unwrap();
    assert_eq!(kept.doc["choices"], json!([]));
    stop(server);
}

/// The page says so before it sends, and the board holds it for a page that gets it wrong.
#[test]
fn an_answer_is_refused_whole_if_what_a_template_made_does_not_fit() {
    let (server, board) = board_with(|s| push(s, "q"));
    let path = "/api/asks/q/answer";
    let sent = |more: Value| {
        let mut sent = json!({
            "choice": "a", "for": T1, "askVersion": 1, "words": "Two rows.", "data": { "rows": [1, 2] },
            "wordsFor": "a", "template": { "name": "table" }
        });
        let fields = more.as_object().unwrap().clone();
        sent.as_object_mut().unwrap().extend(fields);
        sent
    };
    for (more, status, code) in [
        (json!({ "words": "x".repeat(4001) }), 422, "too_long"),
        (
            json!({ "data": { "x": "y".repeat(16 * 1024) } }),
            413,
            "too_big",
        ),
        (json!({ "choice": "b" }), 422, "invalid"),
        (json!({ "choice": null }), 422, "invalid"),
        (
            json!({ "choice": null, "words": " ", "data": {} }),
            422,
            "empty",
        ),
        (json!({ "askVersion": 2 }), 409, "ask_corrected"),
    ] {
        assert_refused(&post(server.addr, path, &sent(more)), status, code, code);
    }
    assert!(write(&board, |s| s.answer("q").unwrap()).is_none());
    let (status, _, saved) = post(server.addr, path, &sent(json!({})));
    assert_eq!((status, &saved["words"]), (200, &json!("Two rows.")));
    let stored = write(&board, |s| s.answer("q").unwrap()).unwrap().doc;
    assert_eq!(stored["data"], json!({ "rows": [1, 2] }));
    stop(server);
}

/// The page sends all that is prepared with one call.
#[test]
fn several_answers_come_in_one_call_and_each_gets_its_own_reply() {
    let (server, board) = board_with(|s| {
        for id in [
            "one",
            "two",
            "corrected",
            "removed",
            "empty",
            "constructor",
            "made",
            "made-for-another",
        ] {
            push(s, id);
        }
        let mut doc = ask(T1);
        doc["title"] = json!("Corrected");
        s.push(&role(), "corrected", doc, Some(1)).unwrap();
        s.remove("removed", None).unwrap();
    });
    let before = write(&board, |s| s.cursor().unwrap());
    let given = |choice: &str| json!({ "choice": choice, "note": "x", "for": T1, "askVersion": 1 });
    // What a template made goes along, under the same rules as with one answer.
    let made = |choice: &str| {
        let mut made = given(choice);
        made["words"] = json!("Two rows.");
        made["data"] = json!({ "rows": [1, 2] });
        made["wordsFor"] = json!("a");
        made["template"] = json!({ "name": "table" });
        made
    };
    let mut sent = json!({ "answers": {
        "made": made("a"), "made-for-another": made("b"),
        "one": given("a"), "two": given("later"), "corrected": given("a"), "removed": given("a"),
        "gone": given("a"), "constructor": given("z"),
        "empty": { "choice": null, "note": " ", "for": T1, "askVersion": 1 },
    }});
    let (status, _, reply) = post(server.addr, "/api/answers", &sent);
    assert_eq!(status, 200, "{reply}");
    let saved = reply["saved"].as_object().unwrap();
    assert_eq!(Vec::from_iter(saved.keys()), ["made", "one", "two"]);
    assert_eq!(saved["made"]["words"], "Two rows.");
    let stored = write(&board, |s| s.answer("made").unwrap()).unwrap().doc;
    assert_eq!(stored["data"], json!({ "rows": [1, 2] }));
    let one = &saved["one"];
    assert_eq!(
        [&one["choice"], &one["for"], &one["auth"], &one["data"]],
        [&json!("a"), &json!(T1), &json!("owner-key"), &Value::Null]
    );
    let codes = reply["refused"].as_object().unwrap().iter();
    let codes: Vec<_> = codes
        .map(|(id, why)| (id.as_str(), why["code"].as_str().unwrap()))
        .collect();
    assert_eq!(
        codes,
        [
            ("constructor", "invalid"),
            ("corrected", "ask_corrected"),
            ("empty", "empty"),
            ("gone", "not_found"),
            ("made-for-another", "invalid"),
            ("removed", "removed")
        ]
    );
    assert_eq!(reply["refused"]["corrected"]["version"], 2);
    assert_eq!(write(&board, |s| s.cursor().unwrap()), before + 3);

    // The reply was lost, and the page sends it again: nothing new for the agent.
    assert_eq!(post(server.addr, "/api/answers", &sent).2, reply);
    assert_eq!(write(&board, |s| s.cursor().unwrap()), before + 3);

    // One that can't be read refuses the whole call: which of them the owner meant is a guess.
    for (field, value) in [("project", json!({ "x": 1 })), ("note", json!(1))] {
        sent["answers"]["one"] = given("b");
        sent["answers"]["two"][field] = value;
        let refused = post(server.addr, "/api/answers", &sent);
        assert_refused(&refused, 400, "malformed", field);
        sent["answers"]["two"] = given("later");
    }
    assert_eq!(write(&board, |s| s.cursor().unwrap()), before + 3);
    let none = post(server.addr, "/api/answers", &json!({ "answers": {} }));
    assert_eq!(
        (none.0, none.2),
        (200, json!({ "saved": {}, "refused": {} }))
    );
    stop(server);
}

/// One long text among them is refused by itself, as long as the call as a whole isn't too long to read.
#[test]
fn several_long_answers_fit_into_one_call_and_one_that_is_too_long_holds_up_no_other() {
    let (server, board) = board_with(|s| ["a", "b", "c"].into_iter().for_each(|id| push(s, id)));
    let note = |len| json!({ "note": "x".repeat(len), "for": T1, "askVersion": 1 });
    let sent = |c| json!({ "answers": { "a": note(60_000), "b": note(60_000), "c": note(c) } });
    let (status, _, reply) = post(server.addr, "/api/answers", &sent(MAX_DOC_BYTES));
    assert_eq!(status, 200, "{reply}");
    assert_eq!(reply["saved"].as_object().unwrap().len(), 2);
    assert_eq!(reply["refused"]["c"]["code"], "too_big");
    let refused = post(server.addr, "/api/answers", &sent(3 * MAX_DOC_BYTES));
    assert_refused(&refused, 413, "too_big", "the call as a whole");
    assert!(write(&board, |s| s.answer("c").unwrap()).is_none());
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
    let shown = &get(server.addr, "/api/board").2["asks"][0];
    assert_eq!(shown["status"], "removed");
    let events = write(&board, |s| s.events_since(1, 9).unwrap());
    assert_eq!(events.len(), 1, "a second removal changes nothing");
    let gone = post(server.addr, "/api/asks/none/remove", &json!({ "for": T1 }));
    assert_refused(&gone, 404, "not_found", "no such ask");
    stop(server);
}

// ---- reopening and deleting ----

/// An answered and settled ask.
fn settled(s: &mut Store, id: &str) {
    push(s, id);
    let given = AnswerIn {
        choice: Some("a".into()),
        for_created_at: T1.into(),
        ask_version: 1,
        ..AnswerIn::default()
    };
    let answer = s.answer_ask(id, given).unwrap().version;
    s.settle(&role(), id, Some(answer), Some("docs/log.md"))
        .unwrap();
}

/// When the page says that `id` ended.
fn ended_at(addr: SocketAddr, id: &str) -> Value {
    let board = get(addr, "/api/board").2;
    let asks = board["asks"].as_array().unwrap();
    let ask = asks.iter().find(|ask| ask["id"] == id).unwrap();
    let ended = [&ask["settledAt"], &ask["withdrawnAt"]];
    (*ended.iter().find(|at| at.is_string()).unwrap()).clone()
}

#[test]
fn a_reopening_takes_the_end_the_owner_saw_and_no_later_one() {
    let (server, board) = board_with(|s| {
        for id in ["q", "gone", "removed"] {
            settled(s, id);
        }
        push(s, "withdrawn");
        s.withdraw(&role(), "withdrawn", 1, "moot").unwrap();
        push(s, "taken");
        s.remove("taken", None).unwrap();
        let mut draft = ask(T1);
        draft["status"] = json!("draft");
        s.push(&role(), "draft", draft, None).unwrap();
    });
    let addr = server.addr;
    let reopen = |id: &str, body: &Value| post(addr, &format!("/api/asks/{id}/reopen"), body);
    let first = json!({ "endedAt": ended_at(addr, "q") });
    let withdrawn = json!({ "endedAt": ended_at(addr, "withdrawn") });
    write(&board, |s| s.delete_now("gone").unwrap());
    let before = write(&board, |s| s.cursor().unwrap());
    for (id, body, status, code) in [
        ("q", &json!({ "endedAt": T2 }), 409, "end_moved"),
        ("q", &json!({}), 400, "malformed"),
        ("q", &json!({ "endedAt": 1 }), 400, "malformed"),
        (
            "q",
            &json!({ "endedAt": T1, "choice": "a" }),
            400,
            "malformed",
        ),
        ("withdrawn", &withdrawn, 409, "closed"),
        ("taken", &first, 410, "removed"),
        ("draft", &first, 404, "not_found"),
        ("gone", &first, 404, "not_found"),
        ("none", &first, 404, "not_found"),
    ] {
        assert_refused(&reopen(id, body), status, code, &format!("{id} {body}"));
    }
    assert_eq!(write(&board, |s| s.cursor().unwrap()), before);
    for again in [false, true] {
        assert_eq!(reopen("q", &first).0, 204, "again: {again}");
    }
    let shown = get(addr, "/api/board").2;
    assert_eq!(shown["asks"][0]["status"], "open");
    assert_eq!(shown["answers"]["q"]["reopened"], true);
    assert_eq!(shown["answers"]["q"]["record"], "docs/log.md");
    let events = write(&board, move |s| s.events_since(before, 9).unwrap());
    assert_eq!(events.len(), 1, "a second reopening changes nothing");

    // Answered and settled once more: a click on the page from before must not undo that.
    let sent = json!({ "choice": "b", "note": "", "for": T1, "askVersion": 1 });
    assert_eq!(post(addr, "/api/asks/q/answer", &sent).0, 200);
    write(&board, |s| {
        s.settle(&role(), "q", Some(2), None).unwrap();
    });
    assert_refused(&reopen("q", &first), 409, "end_moved", "an old page");
    assert_eq!(get(addr, "/api/board").2["asks"][0]["status"], "settled");
    stop(server);
}

#[test]
fn a_deletion_takes_exactly_what_the_owner_was_shown() {
    let (server, board) = board_with(|s| {
        for id in ["one", "two", "again", "open", "unlisted"] {
            settled(s, id);
        }
        push(s, "withdrawn");
        s.withdraw(&role(), "withdrawn", 1, "moot").unwrap();
        push(s, "waiting");
        push(s, "taken");
        s.remove("taken", None).unwrap();
        let mut draft = ask(T1);
        draft["status"] = json!("draft");
        s.push(&role(), "draft", draft, None).unwrap();
    });
    let addr = server.addr;
    let shown = ["one", "two", "again", "open", "withdrawn"];
    let mut asks: serde_json::Map<_, _> = shown
        .into_iter()
        .map(|id| (id.to_owned(), ended_at(addr, id)))
        .collect();
    write(&board, |s| {
        for id in ["again", "open"] {
            s.reopen(id).unwrap();
        }
        let given = AnswerIn {
            choice: Some("b".into()),
            for_created_at: T1.into(),
            ask_version: 1,
            ..AnswerIn::default()
        };
        s.answer_ask("again", given).unwrap();
        s.settle(&role(), "again", Some(2), None).unwrap();
    });
    // Made up: none of these has ended, and the draft isn't even named.
    for id in ["waiting", "taken", "draft", "none"] {
        asks.insert(id.into(), json!(T1));
    }
    let body = json!({ "asks": asks });
    for bad in [
        json!({}),
        json!({ "asks": ["one"] }),
        json!({ "asks": { "one": 1 } }),
        json!({ "asks": {}, "all": true }),
    ] {
        let refused = post(addr, "/api/asks/delete", &bad);
        assert_refused(&refused, 400, "malformed", &bad.to_string());
    }
    let left = |addr| {
        let board = get(addr, "/api/board").2;
        let asks = board["asks"].as_array().unwrap().clone();
        asks.iter().map(|ask| ask["id"].clone()).collect::<Vec<_>>()
    };
    assert_eq!(left(addr).len(), 8, "a refused one deleted something");
    for again in [false, true] {
        let (status, _, out) = post(addr, "/api/asks/delete", &body);
        let kept = json!({ "kept": ["again", "open", "taken", "waiting"] });
        assert_eq!((status, &out), (200, &kept), "again: {again}");
        assert_eq!(
            left(addr),
            ["again", "open", "unlisted", "waiting", "taken"]
        );
    }
    let draft = write(&board, |s| s.ask("draft").unwrap());
    assert!(draft.is_some(), "a draft was deleted");
    stop(server);
}

/// Runs both at once and gives back what each got.
fn at_once<A: Send + 'static, B: Send + 'static>(
    one: impl FnOnce() -> A + Send + 'static,
    other: impl FnOnce() -> B + Send + 'static,
) -> (A, B) {
    let gate = Arc::new(Barrier::new(2));
    let theirs = Arc::clone(&gate);
    let other = std::thread::spawn(move || {
        theirs.wait();
        other()
    });
    gate.wait();
    let one = one();
    (one, other.join().unwrap())
}

/// Two browsers and an agent: whoever comes first, nothing is lost and nobody is told something else than
/// what happened.
#[test]
fn a_reopening_meets_a_deletion_and_a_settle_at_the_same_moment() {
    let (server, board) = board_with(|s| {
        for n in 0..20 {
            settled(s, &format!("q{n}"));
        }
    });
    let addr = server.addr;
    for n in 0..20 {
        let id = format!("q{n}");
        let end = ended_at(addr, &id);
        let reopen = {
            let (path, body) = (
                format!("/api/asks/{id}/reopen"),
                json!({ "endedAt": end.clone() }),
            );
            move || post(addr, &path, &body)
        };
        if n % 2 == 0 {
            let body = json!({ "asks": { &id: end } });
            let (reopened, deleted) =
                at_once(reopen, move || post(addr, "/api/asks/delete", &body));
            let there = write(&board, move |s| s.ask(&id).unwrap());
            match reopened.0 {
                204 => {
                    assert_eq!(deleted.2["kept"], json!([format!("q{n}")]));
                    assert_eq!(there.unwrap().doc["status"], "open");
                }
                _ => {
                    assert_refused(&reopened, 404, "not_found", "deleted first");
                    assert_eq!(deleted.2["kept"], json!([]));
                    assert!(there.is_none());
                }
            }
        } else {
            let (board, theirs) = (board.clone(), id.clone());
            let (reopened, again) = at_once(reopen, move || {
                write(&board, move |s| s.settle(&role(), &theirs, Some(1), None))
            });
            assert_eq!(reopened.0, 204);
            assert!(again.is_err(), "the old answer was locked again");
            let shown = get(addr, "/api/board").2;
            assert_eq!(shown["answers"][&id]["reopened"], true);
        }
    }
    stop(server);
}

// ---- who may call ----

const VALID: &str = r#"{"choice":"a","for":"2026-12-21T09:00:00Z","askVersion":1}"#;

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

// ---- the body limits ----

#[test]
fn an_oversized_body_is_refused_and_the_client_hears_why() {
    let (server, board) = board_with(|s| push(s, "q"));
    let path = "/api/asks/q/answer";
    let note = |len| json!({ "note": "x".repeat(len), "for": T1, "askVersion": 1 }).to_string();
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
    let body = format!("{}0\r\n\r\n", chunk.repeat(5));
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
    let several = format!(r#"{{"answers":{{"q":{VALID}}}}}"#);
    let late = post_with(server.addr, "/api/answers", &[JSON], &several);
    assert_refused(&late, 503, "stopping", "answers");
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
