//! The agents' commands (ADR-0015): the real binary against a real board over a real socket, and what an
//! agent goes by when something is in the way: the exit code, the one line of JSON, and nothing that a
//! terminal would obey.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Child, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use keelboard::{Access, Role};
use keelboard::{Problem, ProblemWhen, Store};
use serde_json::{json, Value};

#[path = "common/agents.rs"]
mod agents;
use agents::{ask, keelboard, mode, showing, Served};
#[path = "common/proxy.rs"]
mod proxy;
use proxy::{says, Act, Proxy};
#[path = "common/serving.rs"]
mod serving;
#[path = "common/temp.rs"]
mod temp;
#[path = "common/template.rs"]
mod template;
use template::{from_page, one_template, template_file};
#[path = "common/unread.rs"]
mod unread;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot really\0\xff";

/// What a command left behind.
#[derive(Debug)]
struct Done {
    code: i32,
    /// Its one line on standard output.
    out: Value,
    err: String,
}

impl Served {
    fn eng(&self, args: &[&str]) -> Done {
        done(self.command("engineering", args).output().unwrap())
    }

    /// The same command through `proxy`.
    fn via(&self, proxy: &Proxy, args: &[&str]) -> Done {
        let mut command = self.command("engineering", args);
        command.env("KEELBOARD_URL", format!("http://{}", proxy.addr));
        done(command.output().unwrap())
    }

    /// A wait that has got to the board: it has read the inbox once, and has asked to be told.
    fn waiting(&self, args: &[&str]) -> Child {
        self.watched(args).0
    }

    /// The same, and what it asks the board.
    fn watched(&self, args: &[&str]) -> (Child, Proxy) {
        let proxy = Proxy::new(self.addr, |_, _| Act::Pass);
        let mut command = self.command("engineering", args);
        command.env("KEELBOARD_URL", format!("http://{}", proxy.addr));
        let child = command.spawn().unwrap();
        until(|| proxy.seen().len() >= 2);
        (child, proxy)
    }

    /// Until the wait behind `proxy` has heard of the last thing the owner did, and waits on.
    fn hears(&self, proxy: &Proxy) {
        let role = Role::new("engineering").unwrap();
        let cursor = self.store(move |s| s.owner_cursor(&role).unwrap());
        let next = format!("inbox/peek?since={cursor}");
        until(|| calls(proxy).last() == Some(&next));
    }

    /// Puts up an ask with two options.
    fn has(&self, id: &str) {
        self.write("plain.json", &ask());
        assert_eq!(
            self.eng(&["create-or-update-ask", id, "plain.json"]).code,
            0
        );
    }
}

fn until(come: impl Fn() -> bool) {
    let started = Instant::now();
    while !come() {
        assert!(started.elapsed() < Duration::from_secs(20), "it never came");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The calls that came through `proxy`: `inbox?since=3`.
fn calls(proxy: &Proxy) -> Vec<String> {
    let call = |request: Vec<u8>| {
        let request = String::from_utf8(request).unwrap();
        let path = request.split(' ').nth(1).unwrap();
        path.strip_prefix("/api/agent/").unwrap().to_owned()
    };
    proxy.seen().into_iter().map(call).collect()
}

fn done(out: Output) -> Done {
    let text = String::from_utf8(out.stdout).unwrap();
    let line = text.strip_suffix('\n').unwrap_or_default();
    assert!(!line.contains(char::is_control), "{text:?}");
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(!err.contains("panicked"), "{err}");
    Done {
        code: out.status.code().unwrap(),
        out: serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {text:?} {err:?}")),
        err,
    }
}

fn ended(child: Child) -> Done {
    done(child.wait_with_output().unwrap())
}

fn refused(done: &Done, code: i32, name: &str) {
    assert_eq!(
        (done.code, &done.out["code"]),
        (code, &json!(name)),
        "{done:?}"
    );
    assert!(done.err.contains(name), "{done:?}");
}

// ---- the round ----

#[test]
fn an_ask_with_two_files_goes_up_is_waited_for_and_settled() {
    let board = Served::new();
    fs::write(board.dir.join("before.png"), PNG).unwrap();
    fs::write(board.dir.join("after.JPG"), b"jpeg").unwrap();
    let files = json!([{ "name": "Before", "path": "before.png" }, { "name": "After", "path": "after.JPG" }]);
    board.write("ask.json", &showing(files));
    let up = board.eng(&["create-or-update-ask", "look", "ask.json"]);
    assert_eq!((up.code, &*up.err), (0, ""), "{up:?}");
    // What an agent hands to the owner in the chat.
    let page = format!("http://{}/#look", board.addr);
    assert_eq!(
        up.out,
        json!({ "id": "look", "version": 1, "state": "open", "long": [], "page": page })
    );

    let nothing = board.eng(&["read-answers"]);
    assert_eq!(nothing.out, json!({ "cursor": 0, "asks": [] }));
    let wait = board.waiting(&["read-answers", "--wait", "1m"]);
    board.answer("look", "a", "Only small ones.");
    let news = ended(wait);
    assert_eq!(news.code, 0, "{news:?}");
    let entry = &news.out["asks"][0];
    assert_eq!(
        (&entry["label"], &entry["note"]),
        (&json!("Keep"), &json!("Only small ones."))
    );

    let record = [
        "settle-answer",
        "look",
        "--answer",
        "1",
        "--record",
        "docs/12.md",
    ];
    let locked = board.eng(&record);
    assert_eq!((locked.code, &locked.out["state"]), (0, &json!("settled")));
    assert_eq!(locked.out["answer"]["record"], "docs/12.md");
    assert_eq!(board.eng(&["read-answers"]).out["asks"], json!([]));
    assert_eq!(board.eng(&["list-asks"]).out["asks"][0]["state"], "settled");
    assert!(!board.dir.join("data").exists(), "a command opened a store");
}

/// `data` names a file by its path wherever an address is to stand, and keeps what only looks like one.
#[test]
fn data_names_files_by_their_path() {
    let board = Served::new();
    fs::write(board.dir.join("north.png"), PNG).unwrap();
    fs::write(board.dir.join("rows.json"), b"[1]").unwrap();
    let mut ask = showing(json!([{ "name": "North", "path": "north.png" }]));
    let route = json!({ "path": "M0 0L9 9", "colour": "red" });
    ask["data"] = json!({
        "beds": [{ "photo": { "path": "north.png" } }, { "photo": null }],
        "rows": { "path": "rows.json" }, "sound": { "path": "north.png", "type": "audio/webm" },
        "route": route, "nested": { "path": { "path": "north.png" } }
    });
    board.write("data.json", &ask);
    let up = board.eng(&["create-or-update-ask", "q", "data.json"]);
    assert_eq!(
        (up.code, &up.out["downloads"]),
        (0, &json!(["rows.json"])),
        "{up:?}"
    );
    let read = board.eng(&["list-asks", "q", "--files", "saved"]).out;
    let (data, north) = (&read["ask"]["data"], &read["ask"]["files"][0]["url"]);
    assert_eq!(
        [&data["beds"][0]["photo"], &data["nested"]["path"]],
        [north, north]
    );
    assert_eq!(data["route"], route);
    let saved = read["saved"].as_array().unwrap();
    assert_eq!(saved.len(), 3, "{read}");
    let rows = saved
        .iter()
        .find(|file| file["url"] == data["rows"])
        .unwrap();
    let rows = board.dir.join(rows["path"].as_str().unwrap());
    assert_eq!(fs::read(rows).unwrap(), b"[1]");

    ask["data"]["rows"] = json!({ "path": "no.json" });
    board.write("data.json", &ask);
    let missing = board.eng(&["create-or-update-ask", "other", "data.json"]);
    assert_eq!(
        (missing.code, &missing.out["code"]),
        (2, &json!("bad_file")),
        "{missing:?}"
    );
    ask["data"]["rows"] = json!({ "path": "rows.json", "type": 1 });
    board.write("data.json", &ask);
    let wrong = board.eng(&["create-or-update-ask", "other", "data.json"]);
    assert!(wrong.out.to_string().contains("/data: type"), "{wrong:?}");
}

/// The page may tell it before the agent begins to wait. Told once, it must not end every later wait, or an
/// agent that waits in a loop would spin until it has corrected the ask.
#[test]
fn a_wait_ends_for_a_problem_the_agent_has_not_had_and_not_for_one_it_has() {
    let board = Served::new();
    board.store(|s| {
        let old = std::mem::replace(s, Store::open_in_memory().unwrap());
        *s = old.with_templates(one_template("beds", &json!({})));
    });
    let mut broken = ask();
    broken["template"] = json!("beds");
    board.write("broken.json", &broken);
    assert_eq!(
        board
            .eng(&["create-or-update-ask", "q", "broken.json"])
            .code,
        0
    );
    let tell = |what: &'static str| {
        board.store(move |s| {
            let ask = s.ask("q").unwrap().unwrap();
            let created = ask.doc["createdAt"].as_str().unwrap();
            let problem = Problem {
                what: what.into(),
                line: Some(2),
                when: ProblemWhen::InUse,
            };
            s.note_problem("q", created, 1, problem).unwrap();
        });
    };
    let seen = |done: &Done| {
        let ask = &done.out["asks"][0];
        assert_eq!(ask["kind"], "problem", "{done:?}");
        (done.code, ask["problems"]["seen"].as_array().unwrap().len())
    };
    let waits: [&[&str]; 2] = [
        &["read-answers", "--wait", "1m"],
        &["read-answers", "--wait", "1m", "--quiet", "1s"],
    ];
    // Before the wait, and during it.
    tell("before a wait");
    assert_eq!(seen(&board.eng(waits[0])), (0, 1));
    tell("before a wait for quiet");
    assert_eq!(seen(&board.eng(waits[1])), (0, 2));
    let waiting = board.waiting(waits[0]);
    tell("during a wait");
    assert_eq!(seen(&ended(waiting)), (0, 3));
    // The board gave it out, and the reply got lost on the way.
    tell("in a lost reply");
    let cut = Proxy::new(board.addr, |n, _| match n {
        0 => Act::Cut(40),
        _ => Act::Pass,
    });
    assert_eq!(seen(&board.via(&cut, waits[0])), (0, 4));
    for quiet in [&[][..], &["--quiet", "1s"]] {
        let again = [&["read-answers", "--wait", "1s"], quiet].concat();
        assert_eq!(seen(&board.eng(&again)), (6, 4));
    }
}

#[test]
fn a_draft_is_read_with_its_files_by_another_role_and_published() {
    let board = Served::new();
    fs::write(board.dir.join("shot.png"), PNG).unwrap();
    fs::write(board.dir.join("prices.csv"), b"a,b\n").unwrap();
    // One file in two places is sent once, and `type` beats the name.
    let mut ask = showing(json!([
        { "name": "Shot", "path": "shot.png" },
        { "name": "Prices", "path": "prices.csv" },
        { "name": "Shot again", "path": "shot.png" },
        { "name": "Sound", "path": "shot.png", "type": "audio/webm" },
    ]));
    ask["data"] = json!({ "map": "upload:1" });
    let mut push = board.command(
        "engineering",
        &["create-or-update-ask", "q", "-", "--draft"],
    );
    let mut push = push.stdin(Stdio::piped()).spawn().unwrap();
    let mut stdin = push.stdin.take().unwrap();
    stdin.write_all(ask.to_string().as_bytes()).unwrap();
    drop(stdin);
    let up = ended(push);
    assert_eq!((up.code, &up.out["state"]), (0, &json!("draft")), "{up:?}");
    assert_eq!(up.out["downloads"], json!(["prices.csv"]));
    assert!(up.err.contains("prices.csv"), "{up:?}");

    let review = ["list-asks", "q", "--files", "review/q"];
    let read = done(board.command("product", &review).output().unwrap());
    assert_eq!(read.code, 0, "{read:?}");
    let files = &read.out["ask"]["files"];
    assert_eq!(files[0]["url"], files[2]["url"]);
    assert_eq!(read.out["ask"]["data"]["map"], files[1]["url"]);
    let saved = read.out["saved"].as_array().unwrap();
    assert_eq!(saved.len(), 3);
    // In the order of the ask, each once.
    let expected = [(0, ".png", PNG), (1, ".bin", b"a,b\n"), (3, ".weba", PNG)];
    for (file, (n, end, bytes)) in saved.iter().zip(expected) {
        assert_eq!(file["url"], files[n]["url"]);
        let path = file["path"].as_str().unwrap();
        assert!(
            path.starts_with("review/q/") && path.ends_with(end),
            "{path}"
        );
        assert_eq!(fs::read(board.dir.join(path)).unwrap(), bytes);
    }
    assert_eq!(fs::read_dir(board.dir.join("review/q")).unwrap().count(), 3);

    let publish = ["create-or-update-ask", "q", "--publish", "--version", "1"];
    assert_eq!(board.eng(&publish).out["state"], "open");
    // What was read goes back as a correction: its files are on the board.
    let mut again = read.out["ask"].clone();
    again["title"] = json!("Better");
    again["status"] = json!("open");
    board.write("again.json", &again);
    let better = board.eng(&["create-or-update-ask", "q", "again.json", "--version", "1"]);
    assert_eq!(
        (better.code, &better.out["version"]),
        (0, &json!(2)),
        "{better:?}"
    );
}

/// The board can lose a file between the two calls.
#[test]
fn a_file_the_board_no_longer_has_is_named_and_the_ask_still_comes() {
    let board = Served::new();
    fs::write(board.dir.join("shot.png"), PNG).unwrap();
    board.write(
        "ask.json",
        &showing(json!([{ "name": "n", "path": "shot.png" }])),
    );
    assert_eq!(
        board.eng(&["create-or-update-ask", "q", "ask.json"]).code,
        0
    );
    let gone = Proxy::new(board.addr, |_, request| match request.contains("&file=") {
        true => says("404 Not Found", r#"{"code":"not_found","message":"gone"}"#),
        false => Act::Pass,
    });
    let read = board.via(&gone, &["list-asks", "q", "--files", "out"]);
    assert_eq!(
        (read.code, &read.out["saved"][0]["missing"]),
        (0, &json!(true))
    );
    assert!(read.err.contains("no longer has"), "{read:?}");
}

// ---- exit codes ----

#[test]
fn what_is_wrong_with_the_ask_is_2_and_nothing_goes_up() {
    let board = Served::new();
    let bad = |name: &str, ask: &Value| {
        board.write("bad.json", ask);
        let refusal = board.eng(&["create-or-update-ask", "q", "bad.json"]);
        refused(&refusal, 2, name);
        refusal
    };
    let mut untitled = ask();
    untitled["title"] = json!(1);
    assert!(bad("invalid", &untitled).err.contains("/title"));
    let mut long = ask();
    long["title"] = json!("x".repeat(901));
    assert_eq!(bad("too_long", &long).out["texts"][0]["limit"], 900);
    bad("bad_ask", &json!(["not", "an", "ask"]));
    let entry = |entry: Value| showing(json!([entry]));
    bad("bad_ask", &entry(json!({ "name": "n", "path": 1 })));
    bad(
        "bad_ask",
        &entry(json!({ "name": "n", "path": "x", "url": "/_blob/0" })),
    );
    bad(
        "bad_ask",
        &entry(json!({ "name": "n", "path": "x", "type": 1 })),
    );

    fs::write(board.dir.join("empty.png"), "").unwrap();
    // Sparse: it has the size and takes no space.
    let big = fs::File::create(board.dir.join("big.png")).unwrap();
    big.set_len(954 << 20).unwrap();
    for (path, code, hint) in [
        ("nowhere.png", "bad_file", "nowhere.png"),
        ("empty.png", "bad_file", "is empty"),
        ("board", "bad_file", "not a file"),
        ("big.png", "bad_ask", "953 MiB"),
    ] {
        let refusal = bad(code, &entry(json!({ "name": "n", "path": path })));
        assert!(refusal.err.contains(hint), "{refusal:?}");
    }
    fs::write(board.dir.join("broken.json"), "{\"title\": ").unwrap();
    refused(
        &board.eng(&["create-or-update-ask", "q", "broken.json"]),
        2,
        "bad_ask",
    );
    refused(
        &board.eng(&["create-or-update-ask", "q", "nowhere.json"]),
        2,
        "bad_ask",
    );
    refused(&board.eng(&["list-asks", "q&file=x"]), 2, "bad_ask");
    let mut draft = ask();
    draft["status"] = json!("open");
    board.write("open.json", &draft);
    refused(
        &board.eng(&["create-or-update-ask", "q", "open.json", "--draft"]),
        2,
        "bad_ask",
    );
    assert_eq!(board.eng(&["list-asks"]).out["asks"], json!([]));

    let usage = board.eng(&["create-or-update-ask", "q"]);
    refused(&usage, 2, "usage");
    assert!(
        usage.err.contains("create-or-update-ask <id> <ask.json>"),
        "{usage:?}"
    );
}

/// The board refuses before it has all of it, and the client is still sending.
#[test]
fn a_push_over_the_boards_limit_hears_why() {
    let board = Served::taking(1 << 20);
    fs::write(board.dir.join("big.png"), vec![7; 40 << 20]).unwrap();
    board.write(
        "ask.json",
        &showing(json!([{ "name": "n", "path": "big.png" }])),
    );
    let refusal = board.eng(&["create-or-update-ask", "q", "ask.json"]);
    refused(&refusal, 2, "uploads_too_big");
    assert_eq!(refusal.out["limit"], 1 << 20);
}

/// It would send all 40 MiB for nothing. This board says no at once and then counts what still comes.
#[test]
fn a_push_stops_sending_once_the_refusal_is_there() {
    let board = Served::new();
    fs::write(board.dir.join("big.png"), vec![7; 40 << 20]).unwrap();
    let files = json!([{ "name": "n", "path": "big.png" }]);
    board.write("ask.json", &showing(files));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let counting = std::thread::spawn(move || {
        let (mut client, _) = listener.accept().unwrap();
        client.read_exact(&mut [0; 100]).unwrap();
        let body = r#"{"code":"uploads_too_big","message":"m"}"#;
        let head = "HTTP/1.1 413 Content Too Large\r\nContent-Length: ";
        write!(client, "{head}{}\r\n\r\n{body}", body.len()).unwrap();
        let (mut sent, mut chunk) = (0, [0; 64 * 1024]);
        while let Ok(n @ 1..) = client.read(&mut chunk) {
            sent += n;
        }
        sent
    });
    let mut push = board.command("engineering", &["create-or-update-ask", "q", "ask.json"]);
    push.env("KEELBOARD_URL", format!("http://{addr}"));
    refused(&done(push.output().unwrap()), 2, "uploads_too_big");
    let sent = counting.join().unwrap();
    assert!(sent < 20 << 20, "{sent} bytes were sent");
}

#[test]
fn a_refusal_as_things_stand_is_3_and_brings_what_the_agent_needs() {
    let board = Served::new();
    board.has("q");
    refused(
        &board.eng(&["settle-answer", "q", "--answer", "1"]),
        3,
        "not_answered",
    );
    board.answer("q", "a", "");
    board.answer("q", "b", "Changed my mind.");
    let moved = board.eng(&["settle-answer", "q", "--answer", "1", "--record", "r"]);
    refused(&moved, 3, "answer_moved");
    let answer = &moved.out["answer"];
    assert_eq!(
        (&answer["answerVersion"], &answer["choice"]),
        (&json!(2), &json!("b"))
    );
    assert_eq!(answer["note"], "Changed my mind.");
    let withdraw = ["withdraw-ask", "q", "--version", "1", "--reason", "moot"];
    refused(&board.eng(&withdraw), 3, "answered");
}

#[test]
fn an_answer_from_elsewhere_goes_up_with_its_evidence() {
    let board = Served::new();
    board.has("q");
    let bare = board.eng(&["relay-owner-words", "q", "--version", "1", "--choice", "a"]);
    refused(&bare, 2, "no_evidence");
    let relay = ["relay-owner-words", "q", "--version", "1", "--choice", "a"];
    let evidence = [
        "--quote",
        "--yes, keep them",
        "--link",
        "the team's chat, 9:12",
    ];
    let done = board.eng(&[&relay[..], &evidence[..], &["--record", "docs/12.md"]].concat());
    assert_eq!((done.code, &done.out["state"]), (0, &json!("settled")));
    let answer = &done.out["answer"];
    assert_eq!(answer["note"], "--yes, keep them");
    assert_eq!(answer["via"]["link"], "the team's chat, 9:12");
    assert_eq!(
        (&answer["auth"], &answer["record"]),
        (&json!("relayed"), &json!("docs/12.md"))
    );

    for (id, keys, want) in [("many", "b, a", json!(["a", "b"])), ("no", "", json!([]))] {
        board.has(id);
        board.store(move |s| {
            let mut ask = s.ask(id).unwrap().unwrap();
            ask.doc["several"] = true.into();
            let role = Role::new("engineering").unwrap();
            s.push(&role, id, ask.doc, Some(1)).unwrap();
        });
        let relay = [
            "relay-owner-words",
            id,
            "--version",
            "2",
            "--quote",
            "so I said",
        ];
        let done = board.eng(&[&relay[..], &["--choices", keys]].concat());
        assert_eq!((done.code, &done.out["answer"]["choices"]), (0, &want));
    }

    board.has("friday");
    let later = [
        "relay-owner-words",
        "friday",
        "--version",
        "1",
        "--later",
        "--quote",
    ];
    let done = board.eng(&[&later[..], &["On Friday", "--record", "docs/12.md"]].concat());
    assert_eq!((done.code, &done.out["state"]), (0, &json!("later")));
}

#[test]
fn a_removal_is_acknowledged_only_when_said_so() {
    let board = Served::new();
    board.has("q");
    board.store(|s| s.remove("q", None).unwrap());
    let inbox = board.eng(&["read-answers", "--wait", "1m"]);
    assert_eq!(
        (inbox.code, &inbox.out["asks"][0]["kind"]),
        (0, &json!("removed"))
    );
    refused(
        &board.eng(&["settle-answer", "q", "--answer", "1"]),
        3,
        "removed",
    );
    assert_eq!(board.eng(&["settle-answer", "q", "--removed"]).code, 0);
}

#[test]
fn a_board_that_fails_is_1_and_one_that_is_older_is_5() {
    let board = Served::new();
    let failing = Proxy::new(board.addr, |_, _| {
        says(
            "500 Internal Server Error",
            r#"{"code":"internal","message":"m"}"#,
        )
    });
    refused(&board.via(&failing, &["list-asks"]), 1, "internal");
    assert_eq!(failing.seen().len(), 1, "sent again");
    let older = Proxy::new(board.addr, |_, _| Act::Rename("/inbox", "/not-yet"));
    refused(&board.via(&older, &["read-answers"]), 5, "unknown_call");
}

/// Whoever answers with a redirect would get the token with the next request.
#[test]
fn a_redirect_is_not_followed_and_another_service_is_no_board() {
    let board = Served::new();
    let elsewhere = TcpListener::bind("127.0.0.1:0").unwrap();
    elsewhere.set_nonblocking(true).unwrap();
    let to = elsewhere.local_addr().unwrap();
    let redirects = Proxy::new(board.addr, move |_, _| {
        Act::Say(format!(
            "HTTP/1.1 307 Temporary Redirect\r\nLocation: http://{to}/\r\nContent-Length: 0\r\n\r\n"
        ))
    });
    refused(&board.via(&redirects, &["list-asks"]), 5, "not_a_board");
    assert!(elsewhere.accept().is_err(), "the redirect was followed");
    for (status, body) in [
        ("404 Not Found", "nothing here"),
        ("200 OK", "<html>"),
        ("200 OK", "[]"),
    ] {
        let other = Proxy::new(board.addr, move |_, _| says(status, body));
        refused(&board.via(&other, &["list-asks"]), 5, "not_a_board");
    }
}

// ---- the token ----

#[test]
fn a_token_that_is_missing_open_to_others_or_not_one_is_5_and_never_shown() {
    let board = Served::new();
    let nobody = Proxy::new(board.addr, |_, _| Act::Pass);
    let token = fs::read_to_string(board.dir.join("engineering")).unwrap();
    let secret = token.trim();
    let owners = secret.replace("kbr_", "kbo_");
    let with = |vars: &[(&str, &str)]| {
        let mut command = keelboard(&board.dir, &["list-asks"]);
        command.env("KEELBOARD_URL", format!("http://{}", nobody.addr));
        let done = done(command.envs(vars.iter().copied()).output().unwrap());
        refused(&done, 5, "bad_token");
        let shown = format!("{done:?}");
        assert!(!shown.contains(&secret[4..]), "{shown}");
        done
    };
    assert!(with(&[]).err.contains("KEELBOARD_TOKEN_FILE"));
    with(&[
        ("KEELBOARD_TOKEN", secret),
        ("KEELBOARD_TOKEN_FILE", "engineering"),
    ]);
    with(&[("KEELBOARD_TOKEN", &secret[..60])]);
    assert!(with(&[("KEELBOARD_TOKEN", &owners)]).err.contains("owner"));
    with(&[("KEELBOARD_TOKEN_FILE", "nowhere")]);
    for open in [0o640, 0o604, 0o620] {
        mode(&board.dir.join("engineering"), open);
        let refusal = with(&[("KEELBOARD_TOKEN_FILE", "engineering")]);
        assert!(refusal.err.contains("chmod 600"), "{refusal:?}");
    }
    // The two variables mixed up: the token stands where its file's path belongs.
    with(&[("KEELBOARD_TOKEN_FILE", secret)]);
    with(&[("KEELBOARD_TOKEN_FILE", &owners)]);
    assert!(nobody.seen().is_empty(), "something was sent");
    // Or in the place of an argument.
    mode(&board.dir.join("engineering"), 0o600);
    board.write("ask.json", &ask());
    for args in [
        &["create-or-update-ask", "q", secret][..],
        &["create-or-update-ask", secret, "ask.json", "--version", "1"],
        &[
            "create-or-update-ask",
            secret,
            "--publish",
            "--version",
            "1",
        ],
        &["settle-answer", secret, "--removed"],
        &["withdraw-ask", secret, "--version", "1", "--reason", "x"],
        &["list-asks", secret],
        &["list-asks", secret, "--files", "x"],
        &[secret],
        &["read-answers", secret],
    ] {
        let out = board.command("engineering", args).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        let shown = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
        assert!(!shown.contains(&secret[4..]), "{shown}");
    }
    let far = keelboard(&board.dir, &["list-asks"])
        .env("KEELBOARD_URL", "http://192.0.2.1:8080")
        .env("KEELBOARD_TOKEN", secret)
        .output();
    refused(&done(far.unwrap()), 5, "bad_setting");
}

#[test]
fn a_token_that_ends_is_5_during_a_wait_too() {
    let board = Served::new();
    let wait = board.waiting(&["read-answers", "--wait", "1m"]);
    let mut access = Access::open(&board.dir.join("board")).unwrap();
    access.revoke(&Role::new("engineering").unwrap()).unwrap();
    refused(&ended(wait), 5, "no_token");
    refused(&board.eng(&["list-asks"]), 5, "no_token");
}

// ---- waiting ----

#[test]
fn a_wait_ends_with_its_time_and_says_where_the_next_one_starts() {
    let board = Served::new();
    board.has("q");
    board.answer("q", "a", "");
    assert_eq!(board.eng(&["settle-answer", "q", "--answer", "1"]).code, 0);
    let started = Instant::now();
    let over = board.eng(&["read-answers", "--wait", "2s"]);
    assert_eq!((over.code, &over.out["asks"]), (6, &json!([])), "{over:?}");
    let took = started.elapsed();
    assert!(
        took >= Duration::from_secs(2) && took < Duration::from_secs(8),
        "{took:?}"
    );
    assert_eq!(over.err, "");

    // Reopened, it stays in the inbox, and there is nothing to do before the next answer.
    board.store(|s| s.reopen("q").unwrap());
    let again = board.eng(&["read-answers", "--wait", "1s"]);
    assert_eq!(
        (again.code, &again.out["asks"][0]["kind"]),
        (6, &json!("reopened"))
    );
    let cursor = over.out["cursor"].to_string();
    let news = board.eng(&["read-answers", "--wait", "1m", "--since", &cursor]);
    assert_eq!((news.code, &news.out), (0, &again.out), "an earlier cursor");
}

#[test]
fn a_wait_survives_a_restart_of_the_board() {
    let mut board = Served::new();
    board.has("q");
    let wait = board.waiting(&["read-answers", "--wait", "1m"]);
    board.stop();
    std::thread::sleep(Duration::from_secs(2));
    board.start();
    board.answer("q", "b", "");
    let news = ended(wait);
    assert_eq!(
        (news.code, &news.out["asks"][0]["choice"]),
        (0, &json!("b")),
        "{news:?}"
    );
    assert!(news.err.contains("still waiting"), "{news:?}");
}

/// This board holds a wait for 25 s, so when the time is over it hasn't said a word since it is back.
#[test]
fn a_board_that_is_back_before_the_time_is_over_is_not_away() {
    let mut board = Served::new();
    board.stop();
    board.poll_wait = Duration::from_secs(25);
    board.start();
    // The stop still answers the wait, and the next tries come 1, 1.5, 2.5 and 4.5 s after it. So the second
    // time the board comes back during the last pause.
    for away in [2000, 5500] {
        let wait = board.waiting(&["read-answers", "--wait", "8s"]);
        board.stop();
        std::thread::sleep(Duration::from_millis(away));
        board.start();
        let over = ended(wait);
        assert_eq!((over.code, &over.out["asks"]), (6, &json!([])), "{over:?}");
        assert!(over.err.contains("still waiting"), "{over:?}");
    }
}

/// Something that takes the connection and never says a word, such as a container that is paused.
#[test]
fn a_wait_is_no_longer_than_its_time_even_if_nobody_ever_answers() {
    let board = Served::new();
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", silent.local_addr().unwrap());
    let started = Instant::now();
    let mut wait = board.command("engineering", &["read-answers", "--wait", "3s"]);
    refused(
        &done(wait.env("KEELBOARD_URL", url).output().unwrap()),
        4,
        "no_reply",
    );
    let took = started.elapsed();
    assert!(took < Duration::from_secs(6), "{took:?}");
}

#[test]
fn a_board_that_stays_away_is_4() {
    let mut board = Served::new();
    let wait = board.waiting(&["read-answers", "--wait", "4s"]);
    board.stop();
    refused(&ended(wait), 4, "no_reply");
    let started = Instant::now();
    refused(
        &board.eng(&["read-answers", "--wait", "8h"]),
        4,
        "unreachable",
    );
    let took = started.elapsed();
    assert!(
        took > Duration::from_secs(5) && took < Duration::from_secs(20),
        "{took:?}"
    );
}

// ---- until the owner has finished ----

/// Whatever the owner does starts the quiet time again: each of these comes within it, all of them take
/// longer than it.
#[test]
fn a_whole_sitting_is_one_wake_with_the_answers_as_they_are_at_its_end() {
    let board = Served::new();
    for id in ["changed", "later", "gone", "again"] {
        board.has(id);
    }
    board.answer("again", "a", "");
    assert_eq!(
        board.eng(&["settle-answer", "again", "--answer", "1"]).code,
        0
    );
    let quiet = Duration::from_secs(3);
    let (wait, proxy) = board.watched(&["read-answers", "--wait", "1m", "--quiet", "3s"]);
    let sitting: [&dyn Fn(); 5] = [
        &|| board.answer("changed", "a", "First thought."),
        &|| board.answer("changed", "b", ""),
        &|| drop(board.store(|s| s.reopen("again").unwrap())),
        &|| drop(board.store(|s| s.remove("gone", None).unwrap())),
        &|| board.answer("later", "later", ""),
    ];
    let mut last = Instant::now();
    for act in sitting {
        std::thread::sleep(Duration::from_secs(1));
        last = Instant::now();
        act();
        board.hears(&proxy);
    }
    let news = ended(wait);
    assert!(last.elapsed() >= quiet, "it ended in the middle");
    assert_eq!((news.code, &*news.err), (0, ""), "{news:?}");
    let asks = news.out["asks"].as_array().unwrap();
    let mut kinds: Vec<_> = asks.iter().map(|ask| (&ask["id"], &ask["kind"])).collect();
    kinds.sort_by_key(|(id, _)| id.to_string());
    let expected = [
        ("again", "reopened"),
        ("changed", "choice"),
        ("gone", "removed"),
    ];
    let expected = expected.map(|(id, kind)| (json!(id), json!(kind)));
    assert!(
        kinds
            .iter()
            .copied()
            .eq(expected.iter().map(|(i, k)| (i, k))),
        "{kinds:?}"
    );
    let changed = asks.iter().find(|ask| ask["id"] == "changed").unwrap();
    assert_eq!(
        (&changed["choice"], &changed["answerVersion"]),
        (&json!("b"), &json!(2))
    );
    // Only the last call takes the answers, so until then the page calls none of them fetched.
    let calls = calls(&proxy);
    let (last, before) = calls.split_last().unwrap();
    assert_eq!(last, "inbox");
    assert!(
        before.iter().all(|call| call.starts_with("inbox/peek")),
        "{calls:?}"
    );
}

#[test]
fn the_time_of_a_wait_ends_the_quiet_time_too() {
    let board = Served::new();
    board.has("q");
    let started = Instant::now();
    let wait = ["read-answers", "--wait", "4s", "--quiet", "1h"];
    let (waits, proxy) = board.watched(&wait);
    board.answer("q", "a", "");
    board.hears(&proxy);
    let news = ended(waits);
    let took = started.elapsed();
    assert_eq!(
        (news.code, &news.out["asks"][0]["choice"]),
        (0, &json!("a")),
        "{news:?}"
    );
    assert!(
        took >= Duration::from_secs(4) && took < Duration::from_secs(10),
        "{took:?}"
    );
    assert_eq!(board.eng(&["settle-answer", "q", "--answer", "1"]).code, 0);
    let nothing = board.eng(&["read-answers", "--wait", "1s", "--quiet", "1s"]);
    assert_eq!(
        (nothing.code, &nothing.out),
        (6, &json!({ "cursor": news.out["cursor"], "asks": [] })),
        "{nothing:?}"
    );
}

/// The owner may have written it a second ago.
#[test]
fn what_is_there_at_the_start_has_its_quiet_time_and_a_cursor_leaves_it_out() {
    let board = Served::new();
    board.has("q");
    board.answer("q", "a", "");
    let quiet = |more: &[&str]| {
        let started = Instant::now();
        let done = board.eng(&[&["read-answers", "--quiet", "2s"], more].concat());
        (done, started.elapsed())
    };
    let cursor = board.eng(&["read-answers"]).out["cursor"].to_string();
    for start in [&["--wait", "1m"][..], &["--wait", "1m", "--since", "0"]] {
        let (news, took) = quiet(start);
        assert_eq!((news.code, &news.out["asks"][0]["id"]), (0, &json!("q")));
        assert!(
            took >= Duration::from_secs(2) && took < Duration::from_secs(20),
            "{took:?}"
        );
    }
    let (over, _) = quiet(&["--wait", "3s", "--since", &cursor]);
    assert_eq!((over.code, &over.out["asks"][0]["id"]), (6, &json!("q")));
}

/// A board that is away can't be answered on, so that time isn't quiet.
#[test]
fn a_restart_in_the_quiet_time_loses_nothing_and_starts_it_again() {
    let mut board = Served::new();
    board.has("q");
    let (wait, proxy) = board.watched(&["read-answers", "--wait", "1m", "--quiet", "3s"]);
    board.answer("q", "a", "");
    board.hears(&proxy);
    board.stop();
    std::thread::sleep(Duration::from_secs(4));
    board.start();
    let seen = proxy.seen().len();
    until(|| calls(&proxy)[seen..].iter().any(|c| c.contains("since")));
    board.answer("q", "b", "Changed after the restart.");
    let news = ended(wait);
    let answer = &news.out["asks"][0];
    assert_eq!(
        (news.code, &answer["choice"], &answer["answerVersion"]),
        (0, &json!("b"), &json!(2)),
        "{news:?}"
    );
    assert!(news.err.contains("the board is back"), "{news:?}");

    // Still away when the time is over: the answer stays where it is.
    let wait = board.waiting(&["read-answers", "--wait", "4s", "--quiet", "3s"]);
    board.stop();
    refused(&ended(wait), 4, "no_reply");
    board.start();
    assert_eq!(&board.eng(&["read-answers"]).out["asks"][0], answer);
}

#[test]
fn a_last_reading_that_is_lost_is_made_again() {
    let board = Served::new();
    board.has("q");
    board.answer("q", "a", "");
    // After the quiet time, and after the whole time.
    for (limit, quiet) in [("1m", "1s"), ("1s", "1m")] {
        let cut = AtomicBool::new(false);
        let cuts = Proxy::new(board.addr, move |_, request| {
            let last = request.starts_with("GET /api/agent/inbox ");
            match last && !cut.swap(true, Ordering::Relaxed) {
                true => Act::Cut(100),
                false => Act::Pass,
            }
        });
        let news = board.via(&cuts, &["read-answers", "--wait", limit, "--quiet", quiet]);
        assert_eq!((news.code, &news.out["asks"][0]["id"]), (0, &json!("q")));
        let readings = calls(&cuts).iter().filter(|call| *call == "inbox").count();
        assert_eq!(readings, 2);
    }
}

/// Without `peek` the page would call answers fetched that no agent has.
#[test]
fn an_older_board_refuses_a_quiet_time_at_once() {
    let board = Served::new();
    let older = Proxy::new(board.addr, |_, _| Act::Rename("/inbox/peek", "/not-yet"));
    let wait = ["read-answers", "--wait", "8h", "--quiet", "60s"];
    refused(&board.via(&older, &wait), 5, "unknown_call");
    assert_eq!(older.seen().len(), 1);
}

// ---- a reply that is lost ----

#[test]
fn a_push_whose_reply_was_cut_is_sent_again_byte_for_byte() {
    let board = Served::new();
    fs::write(board.dir.join("shot.png"), PNG).unwrap();
    board.write(
        "ask.json",
        &showing(json!([{ "name": "n", "path": "shot.png" }])),
    );
    // Nothing of the reply, a part of its head, and all but its last byte.
    let cuts = Proxy::new(board.addr, |n, _| match n {
        0 => Act::Cut(0),
        1 => Act::Cut(20),
        2 => Act::Cut(200),
        _ => Act::Pass,
    });
    let up = board.via(&cuts, &["create-or-update-ask", "q", "ask.json"]);
    assert_eq!((up.code, &up.out["version"]), (0, &json!(1)), "{up:?}");
    assert!(up.err.contains("trying again"), "{up:?}");
    let seen = cuts.seen();
    assert_eq!(seen.len(), 4);
    assert!(seen.iter().all(|request| *request == seen[0]));
    assert_eq!(board.store(|s| s.blobs().unwrap().len()), 1);
    // The agent has pushed it once. Only a second time is nothing new.
    assert_eq!(up.out.get("unchanged"), None);
    let again = board.eng(&["create-or-update-ask", "q", "ask.json"]);
    assert_eq!((again.code, &again.out["unchanged"]), (0, &json!(true)));
}

#[test]
fn a_settle_whose_reply_was_cut_says_so_and_does_not_claim_the_answer() {
    let board = Served::new();
    board.has("q");
    board.answer("q", "a", "");
    let cut = Proxy::new(board.addr, |n, _| match n {
        0 => Act::Cut(30),
        _ => Act::Pass,
    });
    let settle = [
        "settle-answer",
        "q",
        "--answer",
        "1",
        "--record",
        "docs/12.md",
    ];
    let locked = board.via(&cut, &settle);
    refused(&locked, 3, "already_settled");
    assert_eq!(
        (&locked.out["resent"], &locked.out["record"]),
        (&json!(true), &json!("docs/12.md"))
    );
    let second = board.eng(&settle);
    refused(&second, 3, "already_settled");
    assert_eq!(second.out.get("resent"), None);
}

#[test]
fn a_reply_that_never_comes_through_is_4_and_says_that_it_may_have_worked() {
    let board = Served::new();
    board.write("ask.json", &ask());
    let cuts = Proxy::new(board.addr, |_, _| Act::Cut(0));
    let lost = board.via(&cuts, &["create-or-update-ask", "q", "ask.json"]);
    refused(&lost, 4, "no_reply");
    assert!(lost.err.contains("may have been done"), "{lost:?}");
    assert!(
        (3..=6).contains(&cuts.seen().len()),
        "{}",
        cuts.seen().len()
    );
    assert_eq!(board.eng(&["list-asks"]).out["asks"][0]["id"], "q");
}

#[test]
fn a_busy_board_is_asked_again_and_a_refusal_is_not() {
    let board = Served::new();
    board.write("ask.json", &ask());
    let busy = Proxy::new(board.addr, |n, _| match n {
        0 => says(
            "503 Service Unavailable",
            r#"{"code":"busy","message":"m"}"#,
        ),
        1 => says("502 Bad Gateway", "<html>"),
        _ => Act::Pass,
    });
    assert_eq!(
        board
            .via(&busy, &["create-or-update-ask", "q", "ask.json"])
            .code,
        0
    );
    assert_eq!(busy.seen().len(), 3);
    let again = Proxy::new(board.addr, |_, _| Act::Pass);
    let mut other = ask();
    other["title"] = json!("Other");
    board.write("ask.json", &other);
    refused(
        &board.via(&again, &["create-or-update-ask", "q", "ask.json"]),
        3,
        "version_required",
    );
    assert_eq!(again.seen().len(), 1);
}

// ---- standard output and terminals ----

#[test]
fn text_from_the_board_never_reaches_a_terminal_raw() {
    let board = Served::new();
    let nasty = "\u{1b}]0;title\u{7}\u{1b}[2J\u{9b}31m\u{7f}\u{202e}gpj.exe\u{2028}\r\n";
    let mut ask = ask();
    ask["title"] = json!(nasty);
    ask["options"][0]["label"] = json!(nasty);
    ask["refs"] = json!({ "topic": nasty });
    ask["data"] = json!({ nasty: nasty });
    board.write("ask.json", &ask);
    assert_eq!(
        board.eng(&["create-or-update-ask", "q", "ask.json"]).code,
        0
    );
    board.answer("q", "a", "\u{1b}[31mred\u{202e}\u{9b}");
    let read = board.eng(&["list-asks", "q"]);
    assert_eq!(read.out["ask"]["title"], nasty, "the data is another");
    let inbox = board.eng(&["read-answers"]);
    assert_eq!(inbox.out["asks"][0]["note"], "\u{1b}[31mred\u{202e}\u{9b}");
    let moved = board.eng(&["settle-answer", "q", "--answer", "9"]);
    refused(&moved, 3, "answer_moved");
    let quoted = Proxy::new(board.addr, move |_, _| {
        says(
            "409 Conflict",
            &json!({ "code": nasty, "message": nasty }).to_string(),
        )
    });
    let refusal = board.via(&quoted, &["list-asks"]);
    let unknown = board.command("engineering", &[nasty]).output().unwrap();
    let unknown = String::from_utf8(unknown.stderr).unwrap();
    // `done` has looked at standard output already.
    for err in [&moved.err, &refusal.err, &unknown] {
        let raw = |c: char| c != '\n' && (c.is_control() || matches!(c, '\u{2028}' | '\u{202e}'));
        assert!(!err.contains(raw), "{err:?}");
    }
}

#[test]
fn a_reader_that_is_gone_is_an_error_and_no_panic() {
    let board = Served::new();
    board.has("q");
    board.answer("q", "a", "");
    let unread = |args: &[&str]| {
        let mut command = board.command("engineering", args);
        let out = command.stdout(unread::unread()).output().unwrap();
        (out.status.code(), String::from_utf8(out.stderr).unwrap())
    };
    let (code, err) = unread(&["settle-answer", "q", "--answer", "1"]);
    assert_eq!(code, Some(1), "{err}");
    assert!(
        err.contains("done, but the reply could not be written"),
        "{err}"
    );
    assert_eq!(board.eng(&["list-asks"]).out["asks"][0]["state"], "settled");
    assert_eq!(unread(&["settle-answer", "q", "--answer", "1"]).0, Some(3));
    assert_eq!(unread(&["--help"]), (Some(0), String::new()));
}

// ---- templates (ADR-0017) ----

fn seats(title: &str) -> String {
    let example = json!({ "plan?": { "path": "plan.png" }, "rows": [{ "name": "Row 1" }] });
    template_file(title, &example)
}

/// The owner says yes on their page to what `saved` has proposed.
fn accept(board: &Served, saved: &Done) {
    let id = saved.out["ask"].as_str().unwrap().to_owned();
    let yes = move |s: &mut Store| s.answer_ask(&id, from_page(s, &id, "a")).map(drop);
    board.store(yes).unwrap();
}

#[test]
fn the_owner_is_shown_a_template_with_an_ask_from_a_file() {
    let board = Served::new();
    let write = |name: &str, text: &str| fs::write(board.dir.join(name), text).unwrap();
    write("seats.html", &seats("Seats"));
    // Its example names a picture, and the owner needs to see a real one.
    let save = ["manage-templates", "save", "seats", "seats.html"];
    refused(&board.eng(&save), 2, "invalid");
    write("plan.csv", "a,b");
    let shown = json!([{ "title": "Friday", "question": "Which row?", "files": [{ "name": "x", "path": "none.png" }],
        "data": { "plan": { "path": "plan.csv" }, "rows": [{}] } }, { "question": "Later?" }]);
    board.write("shown.json", &shown);
    let save = [&save[..], &["--data", "shown.json"]].concat();
    let page = format!("http://{}/#template-seats-1", board.addr);
    for _ in 0..2 {
        let saved = board.eng(&save);
        assert_eq!(
            saved.out,
            json!({ "name": "seats", "version": 1, "state": "proposed", "ask": "template-seats-1", "page": page,
                "dataLacks": ["rows[].name"] })
        );
    }
    accept(&board, &board.eng(&save));
    assert_eq!(board.eng(&save).out["state"], "in use");
}

#[test]
fn a_template_goes_from_a_file_to_an_ask_and_back() {
    let board = Served::new();
    let accept = |saved: &Done| accept(&board, saved);
    let write = |name: &str, text: &str| fs::write(board.dir.join(name), text).unwrap();
    write("seats.html", &seats("Seats"));
    board.write("rows.json", &json!({ "rows": [] }));
    let save = [
        "manage-templates",
        "save",
        "seats",
        "seats.html",
        "--data",
        "rows.json",
    ];
    accept(&board.eng(&save));
    let list = done(
        board
            .command("product", &["manage-templates", "list"])
            .output()
            .unwrap(),
    );
    assert_eq!(list.out["templates"][3]["about"], "Seats");
    let mut named = ask();
    named["template"] = json!("seats");
    named["data"] = json!({ "rows": [{ "name": "Row 1" }] });
    board.write("ask.json", &named);
    let up = board.eng(&["create-or-update-ask", "q", "ask.json"]);
    assert_eq!(
        up.out["template"],
        json!({ "name": "seats", "version": 1 }),
        "{up:?}"
    );

    let read = ["manage-templates", "read", "seats", "--out", "copy.html"];
    let copy = board.dir.join("copy.html");
    for _ in 0..2 {
        assert_eq!(
            board.eng(&read).out,
            json!({ "name": "seats", "version": 1, "saved": "copy.html" })
        );
    }
    assert!(fs::read_to_string(&copy).unwrap().contains("content=\"1\""));
    // It is being changed, and another reading must not take that away.
    write("copy.html", &seats("Better"));
    refused(&board.eng(&read), 2, "bad_file");
    let replace = [
        "manage-templates",
        "save",
        "seats",
        "copy.html",
        "--data",
        "rows.json",
        "--version",
        "1",
    ];
    let clash = board.eng(&replace[..6]);
    refused(&clash, 3, "version_required");
    assert_eq!(clash.out["version"], 1);
    let replaced = board.eng(&replace);
    assert_eq!(replaced.out["version"], 2);
    accept(&replaced);
    let read_old = ["manage-templates", "read", "seats", "--version", "1"];
    let old = board.eng(&read_old);
    assert!(old.out["html"].as_str().unwrap().contains("<title>Seats"));
    refused(
        &board.eng(&["manage-templates", "remove", "seats", "--version", "1"]),
        3,
        "version_moved",
    );
    let remove = ["manage-templates", "remove", "seats", "--version", "2"];
    let gone = board.eng(&remove);
    assert_eq!(gone.out["state"], "proposed");
    accept(&gone);
    assert_eq!(board.eng(&remove).out["state"], "removed");
    refused(
        &board.eng(&["create-or-update-ask", "other", "ask.json"]),
        2,
        "unknown_template",
    );
    refused(&board.eng(&read[..3]), 3, "not_found");
}

#[test]
fn a_file_with_a_key_or_without_text_is_saved_as_no_template() {
    let board = Served::new();
    let write = |name: &str, text: &str| fs::write(board.dir.join(name), text).unwrap();
    let key = fs::read_to_string(board.dir.join("engineering")).unwrap();
    write("key.html", &(seats("Key") + key.trim()));
    let kept = board.eng(&["manage-templates", "save", "key", "key.html"]);
    refused(&kept, 2, "bad_file");
    fs::write(board.dir.join("bytes.html"), b"\xff\xfe").unwrap();
    refused(
        &board.eng(&["manage-templates", "save", "x", "bytes.html"]),
        2,
        "bad_file",
    );
}

/// Nor does it ask for a token or an address: a template is written before there is one.
#[test]
fn the_guide_needs_no_board() {
    let dir = temp::temp_dir();
    fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str]| keelboard(&dir, args).output().unwrap();
    let guide = run(&["manage-templates", "guide"]);
    let text = String::from_utf8(guide.stdout).unwrap();
    assert!(guide.status.success() && text.len() <= 5 * 1024);
    for part in [
        "kb-media",
        "kb-compare",
        "kb-pick",
        "ask.answer(",
        "manage-templates try",
        "downloads",
    ] {
        assert!(text.contains(part), "{part}");
    }
    // The rest does need a token.
    refused(&done(run(&["manage-templates", "list"])), 5, "bad_token");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn try_needs_no_board_and_writes_over_nothing_of_others() {
    let dir = temp::temp_dir();
    fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str]| keelboard(&dir, args).output().unwrap();
    let write = |name: &str, bytes: &[u8]| fs::write(dir.join(name), bytes).unwrap();
    write("seats.html", seats("Seats").as_bytes());
    let tried = done(run(&["manage-templates", "try", "seats.html"]));
    let want = json!({ "open": "seats.try.html", "placeholders": ["plan.png"] });
    assert_eq!((tried.code, &tried.out), (0, &want), "{tried:?}");
    let page = fs::read_to_string(dir.join("seats.try.html")).unwrap();
    assert!(page.contains("connect-src data: blob:;") && page.contains("Trying a template"));

    // The example may be another agent's: what it names is never read.
    write("plan.png", PNG);
    fs::remove_file(dir.join("seats.try.html")).unwrap();
    let tried = done(run(&["manage-templates", "try", "seats.html"]));
    assert_eq!((tried.code, &tried.out), (0, &want), "{tried:?}");
    let page = fs::read_to_string(dir.join("seats.try.html")).unwrap();
    assert!(!page.contains("iVBORw0KGgpub3QgcmVhbGx5AP8="));

    let mut own = ask();
    own["title"] = json!("</script><b>Friday");
    own["data"] = json!({ "plan": { "path": "plan.png" }, "rows": [{}, { "name": "2" }] });
    write("ask.json", own.to_string().as_bytes());
    let with_ask = [
        "manage-templates",
        "try",
        "seats.html",
        "--data",
        "ask.json",
        "--out",
        "x.html",
    ];
    let tried = done(run(&with_ask));
    let want = json!({ "open": "x.html", "dataLacks": ["rows[].name: 1 of 2"] });
    assert_eq!((tried.code, &tried.out), (0, &want), "{tried:?}");
    let page = fs::read_to_string(dir.join("x.html")).unwrap();
    // The picture is in it, and no text of the ask ends a script.
    assert!(page.contains("iVBORw0KGgpub3QgcmVhbGx5AP8="), "no picture");
    assert!(!page.contains("<b>Friday"));
    assert_eq!(page.matches("</script").count(), 2);

    // Written anew each time, but never over a file of somebody else's.
    assert_eq!(done(run(&with_ask)).code, 0);
    let before = page.replace(
        "`keelboard manage-templates try`",
        "`keelboard template try`",
    );
    assert_ne!(before, page);
    write("x.html", before.as_bytes());
    assert_eq!(done(run(&with_ask)).code, 0, "made by 0.2");
    assert_eq!(fs::read_to_string(dir.join("x.html")).unwrap(), page);
    write("x.html", b"mine");
    refused(&done(run(&with_ask)), 2, "bad_file");
    assert_eq!(fs::read(dir.join("x.html")).unwrap(), b"mine");
    let over_itself = [
        "manage-templates",
        "try",
        "seats.html",
        "--out",
        "seats.html",
    ];
    refused(&done(run(&over_itself)), 2, "bad_file");

    // Nor anything that a program could read as its own.
    for file in ["profile", ".zshrc", "run.sh"] {
        let there = ["manage-templates", "try", "seats.html", "--out", file];
        refused(&done(run(&there)), 2, "bad_file");
        assert!(!dir.join(file).exists(), "{file}");
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn try_takes_an_ask_and_the_same_one_corrected() {
    let dir = temp::temp_dir();
    fs::create_dir_all(&dir).unwrap();
    let write = |name: &str, bytes: &[u8]| fs::write(dir.join(name), bytes).unwrap();
    write("seats.html", seats("Seats").as_bytes());
    write("plan.png", PNG);
    write("new.png", &[PNG, b"new"].concat());
    let with = |plan: &str, rows: Value| {
        let mut ask = ask();
        ask["data"] = json!({ "plan": { "path": plan }, "rows": rows });
        ask
    };
    let first = with("plan.png", json!([{ "name": "1" }]));
    let second = with("new.png", json!([{}]));
    let run = |asks: Value| {
        write("asks.json", asks.to_string().as_bytes());
        let args = [
            "manage-templates",
            "try",
            "seats.html",
            "--data",
            "asks.json",
        ];
        done(keelboard(&dir, &args).output().unwrap())
    };
    let tried = run(json!([first, second]));
    let want = json!({ "open": "seats.try.html", "dataLacks": ["corrected: rows[].name"] });
    assert_eq!((tried.code, &tried.out), (0, &want), "{tried:?}");
    let page = fs::read_to_string(dir.join("seats.try.html")).unwrap();
    // Each has its own picture.
    for id in ["0", "1"] {
        let address = format!("\"plan\":\"/_blob/{id:0>32}\"");
        assert!(page.contains(&address), "{address}");
    }

    assert_eq!(run(json!([first])).code, 0);
    let refusals = [json!([]), json!([first, first, first]), json!([first, 1])];
    for asks in refusals {
        refused(&run(asks), 2, "bad_ask");
    }
    let missing = with("no.png", json!([]));
    refused(&run(json!([first, missing])), 2, "bad_file");
    fs::remove_dir_all(&dir).unwrap();
}

/// With the same words, before there is anything on the board.
#[test]
fn try_refuses_what_saving_or_a_push_would() {
    let dir = temp::temp_dir();
    fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str]| keelboard(&dir, args).output().unwrap();
    let write = |name: &str, text: &str| fs::write(dir.join(name), text).unwrap();
    let newer = "</title><meta name=keelboard content=2>";
    write("seats.html", &seats("Seats"));
    write("bad.html", "<p>x</p>");
    write("newer.html", &seats("Newer").replace("</title>", newer));
    write("large.html", &(seats("Large") + &" ".repeat(1 << 20)));
    for (file, code) in [
        ("bad.html", "invalid"),
        ("newer.html", "newer_interface"),
        ("large.html", "too_big"),
        ("missing.html", "bad_file"),
    ] {
        refused(&done(run(&["manage-templates", "try", file])), 2, code);
    }
    let with = |field: &str, value: Value| {
        let mut own = ask();
        own[field] = value;
        write("ask.json", &own.to_string());
        let args = [
            "manage-templates",
            "try",
            "seats.html",
            "--data",
            "ask.json",
        ];
        done(run(&args))
    };
    let missing = json!({ "plan": { "path": "no.png" } });
    refused(&with("data", missing), 2, "bad_file");
    let named = json!([{ "key": "wood", "label": "Wood" }]);
    refused(&with("options", named), 2, "invalid");
    refused(&with("question", json!("?".repeat(2_001))), 2, "too_long");
    refused(
        &with("data", json!({ "x": "y".repeat(1 << 16) })),
        2,
        "too_big",
    );
    refused(&with("answer", json!("a")), 2, "invalid");
    fs::remove_dir_all(&dir).unwrap();
}
