//! The agents' commands (ADR-0015): the real binary against a real board over a real socket, and what an
//! agent goes by when something is in the way: the exit code, the one line of JSON, and nothing that a
//! terminal would obey.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use keelboard::http::{router, Board, HostPolicy};
use keelboard::{Access, AnswerIn, Api, Config, Door, Limits, Role, Store};
use serde_json::{json, Value};

#[path = "common/proxy.rs"]
mod proxy;
use proxy::{says, Act, Proxy};
#[path = "common/serving.rs"]
mod serving;
use serving::{start_at, stop, Running};
#[path = "common/temp.rs"]
mod temp;
use temp::temp_dir;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot really\0\xff";

/// A board that can be stopped and started again at its address, and the agents `engineering` and `product`
/// with their token files. The commands run in `dir`.
struct Served {
    dir: PathBuf,
    addr: SocketAddr,
    running: Option<(Running, Board)>,
    max_push: u64,
    poll_wait: Duration,
}

/// What a command left behind.
#[derive(Debug)]
struct Done {
    code: i32,
    /// Its one line on standard output.
    out: Value,
    err: String,
}

impl Served {
    fn new() -> Self {
        Self::taking(Config::default().max_push)
    }

    fn taking(max_push: u64) -> Self {
        let dir = temp_dir();
        fs::create_dir_all(dir.join("board")).unwrap();
        let mut access = Access::open(&dir.join("board")).unwrap();
        for role in ["engineering", "product"] {
            let token = access.new_role_token(&Role::new(role).unwrap()).unwrap();
            keep(&dir.join(role), token.reveal());
        }
        let mut served = Served {
            dir,
            addr: "127.0.0.1:0".parse().unwrap(),
            running: None,
            max_push,
            poll_wait: Duration::from_millis(1200),
        };
        served.start();
        served
    }

    fn start(&mut self) {
        let data = self.dir.join("board");
        let board = Board::new(Store::open(data.join("board.db")).unwrap());
        let config = Config::default();
        let api = Api {
            door: Door::new(&data),
            poll_wait: self.poll_wait,
            max_push: self.max_push,
            ..Api::from(&config)
        };
        let app = router(board.clone(), HostPolicy::new(&[]), api);
        let server = start_at(self.addr, app, board.clone(), Limits::from(&config));
        self.addr = server.addr;
        self.running = Some((server, board));
    }

    fn stop(&mut self) {
        let (server, board) = self.running.take().unwrap();
        stop(server);
        board.take().unwrap().shutdown().unwrap();
    }

    fn command(&self, role: &str, args: &[&str]) -> Command {
        let mut command = keelboard(&self.dir, args);
        command
            .env("KEELBOARD_URL", format!("http://{}", self.addr))
            .env("KEELBOARD_TOKEN_FILE", self.dir.join(role));
        command
    }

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
        let proxy = Proxy::new(self.addr, |_, _| Act::Pass);
        let mut command = self.command("engineering", args);
        command.env("KEELBOARD_URL", format!("http://{}", proxy.addr));
        let child = command.spawn().unwrap();
        let started = Instant::now();
        while proxy.seen().len() < 2 {
            assert!(started.elapsed() < Duration::from_secs(20), "no wait came");
            std::thread::sleep(Duration::from_millis(10));
        }
        child
    }

    /// Puts up an ask with two options.
    fn has(&self, id: &str) {
        self.write("plain.json", &ask());
        assert_eq!(self.eng(&["push", id, "plain.json"]).code, 0);
    }

    fn write(&self, name: &str, ask: &Value) {
        fs::write(self.dir.join(name), ask.to_string()).unwrap();
    }

    fn store<T: Send + 'static>(&self, f: impl FnOnce(&mut Store) -> T + Send + 'static) -> T {
        let rt = tokio::runtime::Builder::new_current_thread().build();
        let (_, board) = self.running.as_ref().unwrap();
        rt.unwrap().block_on(board.call_once(f)).unwrap()
    }

    fn answer(&self, id: &'static str, choice: &'static str, note: &'static str) {
        self.store(move |s| {
            let created = s.ask(id).unwrap().unwrap().doc["createdAt"].clone();
            let given = AnswerIn {
                choice: Some(choice.into()),
                note: note.into(),
                for_created_at: created.as_str().unwrap().into(),
                ..AnswerIn::default()
            };
            s.answer_ask(id, given).unwrap();
        });
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        if let Some((server, _)) = self.running.take() {
            stop(server);
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// The binary with nothing but `args`, in `dir`.
fn keelboard(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_keelboard"));
    command
        .args(args)
        .env_clear()
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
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

/// Writes a token as `(umask 077 && … > file)` does.
fn keep(path: &Path, token: &str) {
    fs::write(path, format!("{token}\n")).unwrap();
    mode(path, 0o600);
}

fn mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn ask() -> Value {
    json!({
        "title": "Guest orders", "question": "Do we keep them?",
        "options": [{ "key": "a", "label": "Keep" }, { "key": "b", "label": "Remove" }],
    })
}

fn showing(files: Value) -> Value {
    let mut ask = ask();
    ask["files"] = files;
    ask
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
    let up = board.eng(&["push", "look", "ask.json"]);
    assert_eq!((up.code, &*up.err), (0, ""), "{up:?}");
    assert_eq!(
        up.out,
        json!({ "id": "look", "version": 1, "state": "open", "long": [] })
    );

    let nothing = board.eng(&["inbox"]);
    assert_eq!(nothing.out, json!({ "cursor": 0, "asks": [] }));
    let wait = board.waiting(&["inbox", "--wait", "1m"]);
    board.answer("look", "a", "Only small ones.");
    let news = ended(wait);
    assert_eq!(news.code, 0, "{news:?}");
    let entry = &news.out["asks"][0];
    assert_eq!(
        (&entry["label"], &entry["note"]),
        (&json!("Keep"), &json!("Only small ones."))
    );

    let record = ["settle", "look", "--answer", "1", "--record", "docs/12.md"];
    let locked = board.eng(&record);
    assert_eq!((locked.code, &locked.out["state"]), (0, &json!("settled")));
    assert_eq!(locked.out["answer"]["record"], "docs/12.md");
    assert_eq!(board.eng(&["inbox"]).out["asks"], json!([]));
    assert_eq!(board.eng(&["mine"]).out["asks"][0]["state"], "settled");
    assert!(!board.dir.join("data").exists(), "a command opened a store");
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
    ask["project"] = json!({ "map": "upload:1" });
    let mut push = board.command("engineering", &["push", "q", "-", "--draft"]);
    let mut push = push.stdin(Stdio::piped()).spawn().unwrap();
    let mut stdin = push.stdin.take().unwrap();
    stdin.write_all(ask.to_string().as_bytes()).unwrap();
    drop(stdin);
    let up = ended(push);
    assert_eq!((up.code, &up.out["state"]), (0, &json!("draft")), "{up:?}");
    assert_eq!(up.out["downloads"], json!(["prices.csv"]));
    assert!(up.err.contains("prices.csv"), "{up:?}");

    let review = ["mine", "q", "--files", "review/q"];
    let read = done(board.command("product", &review).output().unwrap());
    assert_eq!(read.code, 0, "{read:?}");
    let files = &read.out["ask"]["files"];
    assert_eq!(files[0]["url"], files[2]["url"]);
    assert_eq!(read.out["ask"]["project"]["map"], files[1]["url"]);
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

    let publish = ["push", "q", "--publish", "--version", "1"];
    assert_eq!(board.eng(&publish).out["state"], "open");
    // What was read goes back as a correction: its files are on the board.
    let mut again = read.out["ask"].clone();
    again["title"] = json!("Better");
    again["status"] = json!("open");
    board.write("again.json", &again);
    let better = board.eng(&["push", "q", "again.json", "--version", "1"]);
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
    assert_eq!(board.eng(&["push", "q", "ask.json"]).code, 0);
    let gone = Proxy::new(board.addr, |_, request| match request.contains("&file=") {
        true => says("404 Not Found", r#"{"code":"not_found","message":"gone"}"#),
        false => Act::Pass,
    });
    let read = board.via(&gone, &["mine", "q", "--files", "out"]);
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
        let refusal = board.eng(&["push", "q", "bad.json"]);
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
    refused(&board.eng(&["push", "q", "broken.json"]), 2, "bad_ask");
    refused(&board.eng(&["push", "q", "nowhere.json"]), 2, "bad_ask");
    refused(&board.eng(&["mine", "q&file=x"]), 2, "bad_ask");
    let mut draft = ask();
    draft["status"] = json!("open");
    board.write("open.json", &draft);
    refused(
        &board.eng(&["push", "q", "open.json", "--draft"]),
        2,
        "bad_ask",
    );
    assert_eq!(board.eng(&["mine"]).out["asks"], json!([]));

    let usage = board.eng(&["push", "q"]);
    refused(&usage, 2, "usage");
    assert!(usage.err.contains("push <id> <ask.json>"), "{usage:?}");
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
    let refusal = board.eng(&["push", "q", "ask.json"]);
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
    let mut push = board.command("engineering", &["push", "q", "ask.json"]);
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
        &board.eng(&["settle", "q", "--answer", "1"]),
        3,
        "not_answered",
    );
    board.answer("q", "a", "");
    board.answer("q", "b", "Changed my mind.");
    let moved = board.eng(&["settle", "q", "--answer", "1", "--record", "r"]);
    refused(&moved, 3, "answer_moved");
    let answer = &moved.out["answer"];
    assert_eq!(
        (&answer["answerVersion"], &answer["choice"]),
        (&json!(2), &json!("b"))
    );
    assert_eq!(answer["note"], "Changed my mind.");
    let withdraw = ["withdraw", "q", "--version", "1", "--reason", "moot"];
    refused(&board.eng(&withdraw), 3, "answered");
}

#[test]
fn a_removal_is_acknowledged_only_when_said_so() {
    let board = Served::new();
    board.has("q");
    board.store(|s| s.remove("q", None).unwrap());
    let inbox = board.eng(&["inbox", "--wait", "1m"]);
    assert_eq!(
        (inbox.code, &inbox.out["asks"][0]["kind"]),
        (0, &json!("removed"))
    );
    refused(&board.eng(&["settle", "q", "--answer", "1"]), 3, "removed");
    assert_eq!(board.eng(&["settle", "q", "--removed"]).code, 0);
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
    refused(&board.via(&failing, &["mine"]), 1, "internal");
    assert_eq!(failing.seen().len(), 1, "sent again");
    let older = Proxy::new(board.addr, |_, _| Act::Rename("/inbox", "/not-yet"));
    refused(&board.via(&older, &["inbox"]), 5, "unknown_call");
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
    refused(&board.via(&redirects, &["mine"]), 5, "not_a_board");
    assert!(elsewhere.accept().is_err(), "the redirect was followed");
    for (status, body) in [
        ("404 Not Found", "nothing here"),
        ("200 OK", "<html>"),
        ("200 OK", "[]"),
    ] {
        let other = Proxy::new(board.addr, move |_, _| says(status, body));
        refused(&board.via(&other, &["mine"]), 5, "not_a_board");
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
        let mut command = keelboard(&board.dir, &["mine"]);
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
        &["push", "q", secret][..],
        &["push", secret, "ask.json", "--version", "1"],
        &["push", secret, "--publish", "--version", "1"],
        &["settle", secret, "--removed"],
        &["withdraw", secret, "--version", "1", "--reason", "x"],
        &["mine", secret],
        &["mine", secret, "--files", "x"],
        &[secret],
        &["inbox", secret],
    ] {
        let out = board.command("engineering", args).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        let shown = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
        assert!(!shown.contains(&secret[4..]), "{shown}");
    }
    let far = keelboard(&board.dir, &["mine"])
        .env("KEELBOARD_URL", "http://192.0.2.1:8080")
        .env("KEELBOARD_TOKEN", secret)
        .output();
    refused(&done(far.unwrap()), 5, "bad_setting");
}

#[test]
fn a_token_that_ends_is_5_during_a_wait_too() {
    let board = Served::new();
    let wait = board.waiting(&["inbox", "--wait", "1m"]);
    let mut access = Access::open(&board.dir.join("board")).unwrap();
    access.revoke(&Role::new("engineering").unwrap()).unwrap();
    refused(&ended(wait), 5, "no_token");
    refused(&board.eng(&["mine"]), 5, "no_token");
}

// ---- waiting ----

#[test]
fn a_wait_ends_with_its_time_and_says_where_the_next_one_starts() {
    let board = Served::new();
    board.has("q");
    board.answer("q", "a", "");
    assert_eq!(board.eng(&["settle", "q", "--answer", "1"]).code, 0);
    let started = Instant::now();
    let over = board.eng(&["inbox", "--wait", "2s"]);
    assert_eq!((over.code, &over.out["asks"]), (6, &json!([])), "{over:?}");
    let took = started.elapsed();
    assert!(
        took >= Duration::from_secs(2) && took < Duration::from_secs(8),
        "{took:?}"
    );
    assert_eq!(over.err, "");

    // Reopened, it stays in the inbox, and there is nothing to do before the next answer.
    board.store(|s| s.reopen("q").unwrap());
    let again = board.eng(&["inbox", "--wait", "1s"]);
    assert_eq!(
        (again.code, &again.out["asks"][0]["kind"]),
        (6, &json!("reopened"))
    );
    let cursor = over.out["cursor"].to_string();
    let news = board.eng(&["inbox", "--wait", "1m", "--since", &cursor]);
    assert_eq!((news.code, &news.out), (0, &again.out), "an earlier cursor");
}

#[test]
fn a_wait_survives_a_restart_of_the_board() {
    let mut board = Served::new();
    board.has("q");
    let wait = board.waiting(&["inbox", "--wait", "1m"]);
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
        let wait = board.waiting(&["inbox", "--wait", "8s"]);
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
    let mut wait = board.command("engineering", &["inbox", "--wait", "3s"]);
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
    let wait = board.waiting(&["inbox", "--wait", "4s"]);
    board.stop();
    refused(&ended(wait), 4, "no_reply");
    let started = Instant::now();
    refused(&board.eng(&["inbox", "--wait", "8h"]), 4, "unreachable");
    let took = started.elapsed();
    assert!(
        took > Duration::from_secs(5) && took < Duration::from_secs(20),
        "{took:?}"
    );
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
    let up = board.via(&cuts, &["push", "q", "ask.json"]);
    assert_eq!((up.code, &up.out["version"]), (0, &json!(1)), "{up:?}");
    assert!(up.err.contains("trying again"), "{up:?}");
    let seen = cuts.seen();
    assert_eq!(seen.len(), 4);
    assert!(seen.iter().all(|request| *request == seen[0]));
    assert_eq!(board.store(|s| s.blobs().unwrap().len()), 1);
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
    let settle = ["settle", "q", "--answer", "1", "--record", "docs/12.md"];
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
    let lost = board.via(&cuts, &["push", "q", "ask.json"]);
    refused(&lost, 4, "no_reply");
    assert!(lost.err.contains("may have been done"), "{lost:?}");
    assert!(
        (3..=6).contains(&cuts.seen().len()),
        "{}",
        cuts.seen().len()
    );
    assert_eq!(board.eng(&["mine"]).out["asks"][0]["id"], "q");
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
    assert_eq!(board.via(&busy, &["push", "q", "ask.json"]).code, 0);
    assert_eq!(busy.seen().len(), 3);
    let again = Proxy::new(board.addr, |_, _| Act::Pass);
    let mut other = ask();
    other["title"] = json!("Other");
    board.write("ask.json", &other);
    refused(
        &board.via(&again, &["push", "q", "ask.json"]),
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
    ask["project"] = json!({ nasty: nasty });
    board.write("ask.json", &ask);
    assert_eq!(board.eng(&["push", "q", "ask.json"]).code, 0);
    board.answer("q", "a", "\u{1b}[31mred\u{202e}\u{9b}");
    let read = board.eng(&["mine", "q"]);
    assert_eq!(read.out["ask"]["title"], nasty, "the data is another");
    let inbox = board.eng(&["inbox"]);
    assert_eq!(inbox.out["asks"][0]["note"], "\u{1b}[31mred\u{202e}\u{9b}");
    let moved = board.eng(&["settle", "q", "--answer", "9"]);
    refused(&moved, 3, "answer_moved");
    let quoted = Proxy::new(board.addr, move |_, _| {
        says(
            "409 Conflict",
            &json!({ "code": nasty, "message": nasty }).to_string(),
        )
    });
    let refusal = board.via(&quoted, &["mine"]);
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
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let mut command = board.command("engineering", args);
        let out = command.stdout(writer).output().unwrap();
        (out.status.code(), String::from_utf8(out.stderr).unwrap())
    };
    let (code, err) = unread(&["settle", "q", "--answer", "1"]);
    assert_eq!(code, Some(1), "{err}");
    assert!(
        err.contains("done, but the reply could not be written"),
        "{err}"
    );
    assert_eq!(board.eng(&["mine"]).out["asks"][0]["state"], "settled");
    assert_eq!(unread(&["settle", "q", "--answer", "1"]).0, Some(3));
    assert_eq!(unread(&["--help"]), (Some(0), String::new()));
}
