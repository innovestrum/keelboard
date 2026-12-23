//! Who may call what (ADR-0011): every route with every kind of key, over real sockets, and what a key
//! that ends meanwhile still gets.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use keelboard::http::{router, Board, HostPolicy};
use keelboard::{Access, Api, Backups, Config, Holder, Limits, Role, Store};
use serde_json::{json, Value};

#[path = "common/client.rs"]
mod client;
use client::{assert_refused, early_reply, open, reply, Reply};
#[path = "common/owner.rs"]
mod owner;
use owner::{bearer, Owner};
#[path = "common/serving.rs"]
mod serving;
use serving::{start, stop, Running};
#[path = "common/temp.rs"]
mod temp;
use temp::temp_dir;

const T1: &str = "2026-12-21T09:00:00Z";
const JSON: &str = "Content-Type: application/json";
const FILES: &str = "Content-Type: application/vnd.keelboard.push";
const ANSWER: &str = r#"{"choice":"a","for":"2026-12-21T09:00:00Z","askVersion":1}"#;
const PROBLEM: &str =
    r#"{"for":"2026-12-21T09:00:00Z","askVersion":1,"problem":{"what":"x","when":"in use"}}"#;
const FRAME: &str = r#"{"for":"2026-12-21T09:00:00Z","askVersion":1}"#;
const ANSWERS: &str =
    r#"{"answers":{"q":{"choice":"a","for":"2026-12-21T09:00:00Z","askVersion":1}}}"#;
/// Long enough for a request to have got to its wait.
const SETTLED: Duration = Duration::from_millis(300);
/// Far below a poll's wait, far above what a reply that doesn't wait takes.
const SOON: Duration = Duration::from_secs(5);

fn role() -> Role {
    Role::new("engineering").unwrap()
}

fn push(store: &mut Store, id: &str) {
    let ask = json!({
        "title": "Guest orders", "question": "Do we keep them?", "status": "open", "createdAt": T1,
        "role": "engineering", "options": [{ "key": "a", "label": "Keep" }]
    });
    store.push(&role(), id, ask, None).unwrap();
}

/// A served board with one ask, `q`, one file and a signed-in owner; its directory goes with it.
struct Served {
    server: Option<Running>,
    addr: SocketAddr,
    board: Board,
    file: String,
    owner: Owner,
}

impl Served {
    fn new() -> Self {
        let owner = Owner::of(&temp_dir());
        let mut store = Store::open_in_memory().unwrap();
        push(&mut store, "q");
        let file = store.put_blob(b"PNG", "image/png").unwrap().id.url();
        let board = Board::new(store);
        let config = Config {
            data_dir: owner.data_dir.clone(),
            ..Config::default()
        };
        let app = router(board.clone(), HostPolicy::new(&[]), Api::from(&config));
        let server = start(app, board.clone(), Limits::from(&config));
        Served {
            addr: server.addr,
            server: Some(server),
            board,
            file,
            owner,
        }
    }

    fn access(&self) -> Access {
        Access::open(&self.owner.data_dir).unwrap()
    }

    fn store<T: Send + 'static>(&self, f: impl FnOnce(&mut Store) -> T + Send + 'static) -> T {
        let rt = tokio::runtime::Builder::new_current_thread().build();
        rt.unwrap().block_on(self.board.call_once(f)).unwrap()
    }

    fn get(&self, path: &str, headers: &[&str]) -> Reply {
        reply(open(self.addr, &format!("GET {path}"), headers))
    }

    fn post(&self, path: &str, headers: &[&str], body: &str) -> Reply {
        post(self.addr, path, headers, body)
    }

    /// Every route of the owner's, with `headers`.
    fn all(&self, headers: &[&str]) -> Vec<(String, Reply)> {
        let gets = ["/api/board", "/api/board?since=0", &self.file];
        let posts = [
            ("/api/asks/q/answer", ANSWER),
            ("/api/asks/q/problem", PROBLEM),
            ("/api/asks/q/frame", FRAME),
            ("/api/answers", ANSWERS),
            ("/api/asks/q/remove", r#"{"for":"2026-12-21T09:00:00Z"}"#),
            (
                "/api/asks/q/reopen",
                r#"{"endedAt":"2026-12-21T09:00:00Z"}"#,
            ),
            (
                "/api/asks/delete",
                r#"{"asks":{"q":"2026-12-21T09:00:00Z"}}"#,
            ),
            ("/api/device-code", "{}"),
            ("/api/sign-ins/seen", r#"{"made":2}"#),
            ("/api/sign-out", r#"{"everywhere":true}"#),
        ];
        let gets = gets.map(|path| (path.to_owned(), self.get(path, headers)));
        let posts = posts.map(|(path, body)| (path.to_owned(), self.post(path, headers, body)));
        gets.into_iter().chain(posts).collect()
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        if let Some(server) = self.server.take() {
            stop(server);
        }
        let _ = fs::remove_dir_all(&self.owner.data_dir);
    }
}

fn post(addr: SocketAddr, path: &str, headers: &[&str], body: &str) -> Reply {
    let length = format!("Content-Length: {}", body.len());
    let headers = [headers, &[JSON, &length]].concat();
    let mut s = open(addr, &format!("POST {path}"), &headers);
    s.write_all(body.as_bytes()).unwrap();
    reply(s)
}

/// The `name=value` of the cookie a reply sets.
fn cookie(reply: &Reply) -> String {
    let line = reply.1.lines().find_map(|l| l.strip_prefix("set-cookie: "));
    let line = line.unwrap_or_else(|| panic!("no cookie in {}", reply.1));
    line.split(';').next().unwrap().to_owned()
}

fn raw(data_dir: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(data_dir.join("access.db")).unwrap()
}

/// Puts the last use of every sign-in `days` further back.
fn unused_for(data_dir: &Path, days: u32) {
    let raw = raw(data_dir);
    let sql = "update sign_ins set used_at = strftime('%Y-%m-%dT%H:%M:%fZ', used_at, ?1)";
    raw.execute(sql, [format!("-{days} days")]).unwrap();
}

#[test]
fn every_route_refuses_every_key_but_the_owners_sign_in_before_any_store_call() {
    let board = Served::new();
    let files = cookie(&board.get("/api/board", &[&board.owner.header()]));
    let (_, files_key) = files.split_once('=').unwrap();
    let mut access = board.access();
    let revoked = access.new_role_token(&role()).unwrap();
    access.revoke(&role()).unwrap();
    let token = access.new_role_token(&role()).unwrap();
    let signed_out = access.sign_in(board.owner.key.reveal()).unwrap().unwrap();
    access.sign_out(signed_out.reveal()).unwrap();
    let good = board.owner.header();
    let unknown = format!("kbs_{}", "0".repeat(64));
    let cases: Vec<(&str, Vec<String>, u16, &str)> = vec![
        ("nothing", vec![], 401, "signed_out"),
        (
            "a key nobody made",
            vec![bearer(&unknown)],
            401,
            "signed_out",
        ),
        ("no key at all", vec![bearer("x")], 401, "signed_out"),
        (
            "the owner's key itself",
            vec![bearer(board.owner.key.reveal())],
            401,
            "signed_out",
        ),
        (
            "the files key as a sign-in",
            vec![bearer(files_key)],
            401,
            "signed_out",
        ),
        (
            "a sign-in that was ended",
            vec![bearer(signed_out.reveal())],
            401,
            "signed_out",
        ),
        (
            "a revoked token",
            vec![bearer(revoked.reveal())],
            401,
            "signed_out",
        ),
        (
            "two keys",
            vec![good.clone(), good.clone()],
            401,
            "signed_out",
        ),
        (
            "a role token",
            vec![bearer(token.reveal())],
            403,
            "not_owner",
        ),
    ];
    let check = |when: &str| {
        for (what, headers, status, code) in &cases {
            let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
            for (path, refused) in board.all(&headers) {
                assert_refused(&refused, *status, code, &format!("{what}, {path}, {when}"));
            }
        }
    };
    check("board open");
    let cursor = board.store(|s| s.cursor().unwrap());
    let news = board.access().news(&board.owner.sign_in).unwrap().unwrap();
    let left = (cursor, news.unseen, news.code);
    assert_eq!(left, (1, 1, None), "something was written");
    assert_eq!(board.access().sign_ins().unwrap().count, 1);
    for path in ["/favicon.ico", "/api/none", "/api"] {
        assert_eq!(board.get(path, &[]).0, 404, "{path}");
    }
    // Closed, every store call answers `stopping`: the same refusals mean that none was made.
    board.board.take().unwrap().shutdown().unwrap();
    check("board closed");
    let late = board.get("/api/board", &[&good]);
    assert_refused(&late, 503, "stopping", "the owner does get to the store");
}

/// Every call of the agents', with a body it would otherwise take.
fn agent_calls(board: &Served, headers: &[&str]) -> Vec<(&'static str, Reply)> {
    let gets = [
        "/api/agent/inbox",
        "/api/agent/inbox?since=0",
        "/api/agent/inbox/peek",
        "/api/agent/inbox/peek?since=0",
        "/api/agent/mine",
        "/api/agent/mine?id=q",
        "/api/agent/mine?id=q&file=00000000000000000000000000000000",
        "/api/agent/template",
        "/api/agent/template?name=table",
    ];
    let posts = [
        (
            "/api/agent/push",
            r#"{"id":"new","ask":{"title":"t","question":"q"}}"#,
        ),
        (
            "/api/agent/push",
            r#"{"id":"q","version":1,"publish":true}"#,
        ),
        ("/api/agent/settle", r#"{"id":"q","answerVersion":1}"#),
        ("/api/agent/template", r#"{"name":"x","html":"x"}"#),
        ("/api/agent/template/remove", r#"{"name":"x","version":1}"#),
        (
            "/api/agent/withdraw",
            r#"{"id":"q","version":1,"reason":"moot"}"#,
        ),
    ];
    let gets = gets.map(|path| (path, board.get(path, headers)));
    let posts = posts.map(|(path, body)| (path, board.post(path, headers, body)));
    let mut with_file = push_with_file(board, headers, 3);
    with_file.write_all(b"PNG").unwrap();
    let with_file = ("a push with a file", reply(with_file));
    gets.into_iter().chain(posts).chain([with_file]).collect()
}

/// The first line of a push with one file of `size` bytes, which are still to come.
fn push_with_file(board: &Served, headers: &[&str], size: usize) -> TcpStream {
    let ask =
        json!({ "title": "t", "question": "q", "files": [{ "name": "n", "url": "upload:0" }] });
    let uploads = json!([{ "type": "image/png", "size": size }]);
    let line = json!({ "id": "new", "ask": ask, "uploads": uploads }).to_string() + "\n";
    let length = format!("Content-Length: {}", line.len() + size);
    let headers = [headers, &[FILES, &length]].concat();
    let mut s = open(board.addr, "POST /api/agent/push", &headers);
    s.write_all(line.as_bytes()).unwrap();
    s
}

#[test]
fn every_agent_call_refuses_every_key_but_a_live_role_token_before_any_store_call() {
    let board = Served::new();
    let mut access = board.access();
    let replaced = bearer(access.new_role_token(&role()).unwrap().reveal());
    let other = Role::new("product").unwrap();
    let revoked = bearer(access.new_role_token(&other).unwrap().reveal());
    access.revoke(&other).unwrap();
    let live = bearer(access.new_role_token(&role()).unwrap().reveal());
    let unknown = bearer(&format!("kbr_{}", "0".repeat(64)));
    let owners_key = bearer(board.owner.key.reveal());
    let sign_in = board.owner.header();
    let files = format!("Cookie: {}", cookie(&board.get("/api/board", &[&sign_in])));
    let cases: [(&str, Vec<&str>, u16, &str); 8] = [
        ("nothing", vec![], 401, "no_token"),
        ("a token nobody made", vec![&unknown], 401, "no_token"),
        ("a replaced token", vec![&replaced], 401, "no_token"),
        ("a revoked token", vec![&revoked], 401, "no_token"),
        ("two tokens", vec![&live, &live], 401, "no_token"),
        ("the files cookie", vec![&files], 401, "no_token"),
        ("the owner's key", vec![&owners_key], 403, "not_a_role"),
        ("the owner's sign-in", vec![&sign_in], 403, "not_a_role"),
    ];
    let check = |when: &str| {
        for (what, headers, status, code) in &cases {
            for (path, refused) in agent_calls(&board, headers) {
                assert_refused(&refused, *status, code, &format!("{what}, {path}, {when}"));
            }
        }
        let foreign = "Sec-Fetch-Site: cross-site";
        for (path, refused) in agent_calls(&board, &[&live, foreign]) {
            assert_refused(&refused, 403, "foreign", path);
        }
        let no_such_call = board.get("/api/agent/poke", &[foreign]);
        assert_refused(&no_such_call, 403, "foreign", "a call the board hasn't got");
    };
    check("board open");
    assert_eq!(
        board.store(|s| s.cursor().unwrap()),
        1,
        "something was written"
    );
    // Closed, every store call answers `stopping`: the same refusals mean that none was made.
    board.board.take().unwrap().shutdown().unwrap();
    check("board closed");
    for (path, late) in agent_calls(&board, &[&live]) {
        assert_refused(&late, 503, "stopping", path);
    }
}

#[test]
fn a_push_whose_token_is_revoked_while_it_comes_in_is_not_saved() {
    let board = Served::new();
    let token = board.access().new_role_token(&role()).unwrap();
    let body = r#"{"id":"new","ask":{"title":"t","question":"q"}}"#;
    let length = format!("Content-Length: {}", body.len());
    let headers = [&*bearer(token.reveal()), JSON, &length];
    let mut slow = open(board.addr, "POST /api/agent/push", &headers);
    slow.write_all(&body.as_bytes()[..5]).unwrap();
    std::thread::sleep(SETTLED);
    board.access().revoke(&role()).unwrap();
    slow.write_all(&body.as_bytes()[5..]).unwrap();
    assert_refused(&reply(slow), 401, "no_token", "a token revoked mid-body");
    assert_eq!(board.store(|s| s.cursor().unwrap()), 1);
}

#[test]
fn a_push_whose_token_is_revoked_while_its_files_come_in_leaves_none() {
    let board = Served::new();
    let token = board.access().new_role_token(&role()).unwrap();
    let before = board.store(|s| (s.blobs().unwrap(), s.cursor().unwrap()));
    let mut slow = push_with_file(&board, &[&bearer(token.reveal())], 9);
    slow.write_all(b"half").unwrap();
    std::thread::sleep(SETTLED);
    board.access().revoke(&role()).unwrap();
    slow.write_all(b" more").unwrap();
    assert_refused(&reply(slow), 401, "no_token", "a token revoked mid-file");
    let after = board.store(|s| (s.blobs().unwrap(), s.cursor().unwrap()));
    assert_eq!(after, before);
}

/// Refused by the headers alone, while the gigabyte is still on its way, and the board stops taking it.
#[test]
fn a_stranger_who_sends_a_gigabyte_is_refused_at_once() {
    const GIB: usize = 1 << 30;
    let board = Served::new();
    let unknown = bearer(&format!("kbr_{}", "0".repeat(64)));
    for headers in [vec![], vec![&*unknown], vec![&*board.owner.header()]] {
        let stranger = push_with_file(&board, &headers, GIB);
        let mut sending = stranger.try_clone().unwrap();
        let sent = std::thread::spawn(move || {
            let chunk = vec![7; 1 << 20];
            (0..GIB >> 20)
                .take_while(|_| sending.write_all(&chunk).is_ok())
                .count()
        });
        let refused = early_reply(&stranger);
        assert!(matches!(refused.0, 401 | 403), "{refused:?}");
        // The largest push, and what the sockets hold.
        let sent = sent.join().unwrap();
        assert!(sent < 100, "the board took {sent} MiB");
    }
    assert_eq!(board.store(|s| s.cursor().unwrap()), 1);
}

#[test]
fn the_files_cookie_opens_files_and_nothing_else() {
    let board = Served::new();
    let read = board.get("/api/board", &[&board.owner.header()]);
    for part in ["; Path=/_blob;", "; HttpOnly;", "; SameSite=Strict\r\n"] {
        assert!(read.1.contains(part), "no {part} in {}", read.1);
    }
    let ours = cookie(&read);
    assert_eq!(
        cookie(&board.get("/api/board", &[&board.owner.header()])),
        ours
    );
    assert!(
        !ours.contains(&board.owner.sign_in[4..]),
        "it holds the sign-in"
    );

    let header = format!("Cookie: {ours}");
    for (path, reply) in board.all(&[&header]) {
        if path == board.file {
            assert_eq!(reply.0, 200, "{reply:?}");
        } else {
            assert_refused(&reply, 401, "signed_out", &path);
        }
    }
    // What a service on another port can plant: the same name, and it may come first.
    let (name, _) = ours.split_once('=').unwrap();
    let planted = format!("Cookie: {name}=kbf_{}; other=1; {ours}", "0".repeat(64));
    assert_eq!(board.get(&board.file, &[&planted]).0, 200);
    let only_planted = format!("Cookie: {name}=x");
    let refused = board.get(&board.file, &[&only_planted]);
    assert_refused(&refused, 401, "signed_out", "a planted cookie");
    let foreign = board.get(&board.file, &[&header, "Sec-Fetch-Site: same-site"]);
    assert_refused(&foreign, 403, "foreign", "a page on another port");

    // It ends with the sign-in it came with.
    board.access().sign_out(&board.owner.sign_in).unwrap();
    let ended = board.get(&board.file, &[&header]);
    assert_refused(&ended, 401, "signed_out", "after signing out");
}

#[test]
fn a_poll_whose_key_ends_while_it_waits_gets_no_board() {
    type End = fn(&Served);
    let ends: [(&str, End); 4] = [
        ("signed out", |b| {
            let out = b.post(
                "/api/sign-out",
                &[&b.owner.header()],
                r#"{"everywhere":false}"#,
            );
            assert_eq!(out.0, 204, "{out:?}");
        }),
        ("signed out everywhere from another browser", |b| {
            let other = b.access().sign_in(b.owner.key.reveal()).unwrap().unwrap();
            let out = b.post(
                "/api/sign-out",
                &[&bearer(other.reveal())],
                r#"{"everywhere":true}"#,
            );
            assert_eq!(out.0, 204, "{out:?}");
        }),
        ("a new owner's key", |b| {
            b.access().new_owner_key().unwrap();
        }),
        ("the keys file removed", |b| {
            fs::remove_file(b.owner.data_dir.join("access.db")).unwrap();
        }),
    ];
    for (how, end) in ends {
        let board = Served::new();
        let (addr, header) = (board.addr, board.owner.header());
        let cursor = board.get("/api/board", &[&header]).2["cursor"].clone();
        let poll = std::thread::spawn(move || {
            let line = format!("GET /api/board?since={cursor}");
            reply(open(addr, &line, &[&header]))
        });
        std::thread::sleep(SETTLED);
        assert!(!poll.is_finished(), "{how}: the poll didn't wait");
        end(&board);
        board.store(|s| push(s, "secret"));
        let woken = poll.join().unwrap();
        assert_refused(&woken, 401, "signed_out", how);
        assert!(!woken.2.to_string().contains("secret"), "{how}: {woken:?}");
    }
}

#[test]
fn an_answer_whose_key_ends_while_it_comes_in_is_not_saved() {
    let board = Served::new();
    let length = format!("Content-Length: {}", ANSWER.len());
    let headers = [&board.owner.header(), JSON, &length];
    let mut slow = open(board.addr, "POST /api/asks/q/answer", &headers);
    slow.write_all(&ANSWER.as_bytes()[..5]).unwrap();
    std::thread::sleep(SETTLED);
    board.access().new_owner_key().unwrap();
    slow.write_all(&ANSWER.as_bytes()[5..]).unwrap();
    assert_refused(&reply(slow), 401, "signed_out", "a key replaced mid-body");
    assert!(board.store(|s| s.answer("q").unwrap()).is_none());
}

#[test]
fn an_answer_and_a_removal_record_how_the_owner_was_known() {
    let board = Served::new();
    let owner = board.owner.header();
    let saved = board.post("/api/asks/q/answer", &[&owner], ANSWER);
    assert_eq!((saved.0, &saved.2["auth"]), (200, &json!("owner-key")));
    let stored = board.store(|s| s.answer("q").unwrap().unwrap().doc);
    assert_eq!(
        (&stored["auth"], &stored["askVersion"]),
        (&json!("owner-key"), &json!(1))
    );
    let gone = board.post(
        "/api/asks/q/remove",
        &[&owner],
        &json!({ "for": T1 }).to_string(),
    );
    assert_eq!(gone.0, 204);
    let events = board.store(|s| s.events_since(1, 9).unwrap());
    let recorded: Vec<_> = events
        .iter()
        .map(|e| (e.kind.as_str(), &e.payload["auth"]))
        .collect();
    let by_key = &json!("owner-key");
    assert_eq!(
        recorded,
        [("ask.answered", by_key), ("ask.removed", by_key)]
    );
}

fn sign_in(addr: SocketAddr, key: &str) -> Reply {
    post(
        addr,
        "/api/sign-in",
        &[],
        &json!({ "key": key }).to_string(),
    )
}

#[test]
fn only_the_owners_key_signs_in_and_every_other_gets_the_same_reply() {
    let board = Served::new();
    let old = board.owner.key.reveal();
    let token = board.access().new_role_token(&role()).unwrap();
    let new = board.access().new_owner_key().unwrap();
    let unknown = format!("kbo_{}", "0".repeat(64));
    let padded = format!("{} ", new.reveal());
    let wrong = [old, token.reveal(), &unknown, &padded, "", "x"];
    let replies = wrong.map(|key| sign_in(board.addr, key));
    for reply in &replies {
        assert_refused(reply, 401, "wrong_key", "a wrong key");
        assert_eq!(reply.2, replies[0].2, "the reply tells why");
        assert!(!reply.1.contains("set-cookie"), "{reply:?}");
    }
    assert_eq!(board.access().sign_ins().unwrap().count, 0);

    let made = sign_in(board.addr, new.reveal());
    assert_eq!(made.0, 200, "{made:?}");
    assert!(made.1.contains("cache-control: no-store"), "{}", made.1);
    let header = bearer(made.2["signIn"].as_str().unwrap());
    let read = board.get("/api/board", &[&header]);
    assert_eq!((read.0, &read.2["signIns"]["count"]), (200, &json!(1)));
    assert_eq!(
        cookie(&read),
        cookie(&made),
        "the next load sets the same cookie"
    );
}

/// The parser quotes an unknown field, and a key pasted in the wrong place is one.
#[test]
fn a_malformed_or_foreign_sign_in_is_refused_and_repeats_no_key() {
    let board = Served::new();
    let key = board.owner.key.reveal();
    let good = json!({ "key": key }).to_string();
    for body in [json!({ key: 1 }), json!({ "key": key, key: 1 }), json!(key)] {
        let refused = board.post("/api/sign-in", &[], &body.to_string());
        assert_refused(&refused, 400, "malformed", "a body of another shape");
        assert!(!refused.2.to_string().contains("kbo_"), "{refused:?}");
    }
    let foreign = board.post("/api/sign-in", &["Sec-Fetch-Site: same-site"], &good);
    assert_refused(&foreign, 403, "foreign", "a page on another port");
    let length = format!("Content-Length: {}", good.len());
    let mut form = open(
        board.addr,
        "POST /api/sign-in",
        &["Content-Type: text/plain", &length],
    );
    form.write_all(good.as_bytes()).unwrap();
    assert_refused(
        &reply(form),
        415,
        "not_json",
        "what a foreign form can send",
    );
    assert_eq!(
        board.access().sign_ins().unwrap().count,
        1,
        "only the fixture's own"
    );
}

#[test]
fn signing_out_ends_this_browser_or_every_one() {
    let board = Served::new();
    let other = bearer(
        sign_in(board.addr, board.owner.key.reveal()).2["signIn"]
            .as_str()
            .unwrap(),
    );
    let this = board.owner.header();
    let status = |header: &str| board.get("/api/board", &[header]).0;
    let count = |header: &str| board.get("/api/board", &[header]).2["signIns"]["count"].clone();
    assert_eq!(count(&this), 2);
    let malformed = board.post("/api/sign-out", &[&this], "{}");
    assert_refused(&malformed, 400, "malformed", "it must say which");
    let out = board.post("/api/sign-out", &[&this], r#"{"everywhere":false}"#);
    assert_eq!(out.0, 204, "{out:?}");
    assert!(out.1.contains("Max-Age=0"), "the cookie stays: {}", out.1);
    assert_eq!(
        (status(&this), status(&other), count(&other)),
        (401, 200, json!(1))
    );

    let again = bearer(
        sign_in(board.addr, board.owner.key.reveal()).2["signIn"]
            .as_str()
            .unwrap(),
    );
    board.post("/api/sign-out", &[&again], r#"{"everywhere":true}"#);
    assert_eq!((status(&again), status(&other)), (401, 401));
    assert_eq!(
        sign_in(board.addr, board.owner.key.reveal()).0,
        200,
        "the key stays"
    );
}

#[test]
fn a_sign_in_ends_after_30_days_without_use_and_each_use_starts_them_again() {
    let board = Served::new();
    let (dir, owner) = (&board.owner.data_dir, board.owner.header());
    let files = format!("Cookie: {}", cookie(&board.get("/api/board", &[&owner])));
    for _ in 0..2 {
        unused_for(dir, 29);
        assert_eq!(board.get("/api/board", &[&owner]).0, 200);
    }
    unused_for(dir, 31);
    let ended = board.get("/api/board", &[&owner]);
    assert_refused(&ended, 401, "signed_out", "31 days");
    let file = board.get(&board.file, &[&files]);
    assert_refused(&file, 401, "signed_out", "its cookie");
    assert_eq!(board.access().sign_ins().unwrap().count, 0);

    // The next sign-in clears it out of the file.
    assert_eq!(sign_in(board.addr, board.owner.key.reveal()).0, 200);
    let raw = rusqlite::Connection::open(dir.join("access.db")).unwrap();
    let rows = raw.query_row("select count(*) from sign_ins", [], |r| r.get::<_, i64>(0));
    assert_eq!(rows.unwrap(), 1);
}

/// The key is replaced between the look at it and the write: that sign-in must not outlive it.
#[test]
fn no_sign_in_with_the_old_key_survives_a_new_one() {
    let dir = temp_dir();
    let first = Access::open(&dir).unwrap().new_owner_key().unwrap();
    let current = std::sync::Mutex::new(first.reveal().to_owned());
    let done = std::sync::atomic::AtomicBool::new(false);
    let relaxed = std::sync::atomic::Ordering::Relaxed;
    std::thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(|| {
                while !done.load(relaxed) {
                    let key = current.lock().unwrap().clone();
                    Access::open(&dir).unwrap().sign_in(&key).unwrap();
                }
            });
        }
        let mut left = 0;
        for _ in 0..60 {
            let mut access = Access::open(&dir).unwrap();
            let new = access.new_owner_key().unwrap();
            // Those that had looked already have time to write; nobody has the new key yet.
            std::thread::sleep(Duration::from_millis(5));
            left += access.sign_ins().unwrap().count;
            new.reveal().clone_into(&mut current.lock().unwrap());
        }
        done.store(true, relaxed);
        assert_eq!(left, 0, "sign-ins made with a replaced key");
    });
    fs::remove_dir_all(dir).unwrap();
}

// ---- adding a device ----

/// A code made by the browser with this header.
fn device_code(addr: SocketAddr, header: &str) -> String {
    let made = post(addr, "/api/device-code", &[header], "{}");
    assert_eq!(made.0, 200, "{made:?}");
    made.2["code"].as_str().unwrap().to_owned()
}

fn use_code(addr: SocketAddr, code: &str) -> Reply {
    let body = json!({ "code": code }).to_string();
    post(addr, "/api/sign-in", &[], &body)
}

#[test]
fn a_code_signs_one_device_in_and_every_one_that_does_not_work_gets_the_same_reply() {
    let board = Served::new();
    let owner = board.owner.header();
    let replaced = device_code(board.addr, &owner);
    let code = device_code(board.addr, &owner);
    let opens = board.get("/api/board", &[&bearer(&code)]);
    assert_refused(&opens, 401, "signed_out", "the code itself opens nothing");
    let as_key = sign_in(board.addr, &code);
    assert_refused(&as_key, 401, "wrong_key", "a code sent as a key");

    let made = use_code(board.addr, &code);
    assert_eq!(made.0, 200, "{made:?}");
    let device = made.2["signIn"].as_str().unwrap();
    assert_ne!(device, board.owner.sign_in, "a sign-in of its own");
    let read = board.get("/api/board", &[&bearer(device)]);
    assert_eq!((read.0, cookie(&read)), (200, cookie(&made)));

    let late = device_code(board.addr, &owner);
    let minutes = |n: u32| {
        let sql =
            "update device_code set expires_at = strftime('%Y-%m-%dT%H:%M:%fZ', expires_at, ?1)";
        let set = raw(&board.owner.data_dir).execute(sql, [format!("-{n} minutes")]);
        assert_eq!(set.unwrap(), 1);
    };
    minutes(5);
    let unknown = format!("kbd_{}", "0".repeat(64));
    let key = board.owner.key.reveal();
    let wrong = [
        &code,
        &replaced,
        &late,
        &unknown,
        key,
        &board.owner.sign_in,
        "",
        "x",
    ];
    let refusals = wrong.map(|code| use_code(board.addr, code));
    for refused in &refusals {
        assert_refused(refused, 401, "wrong_code", "a code that doesn't work");
        assert_eq!(refused.2, refusals[0].2, "the reply tells why");
        assert!(!refused.1.contains("set-cookie"), "{refused:?}");
    }
    assert_eq!(board.access().sign_ins().unwrap().count, 2);

    // Four of its five minutes gone, and it still works.
    let last = device_code(board.addr, &owner);
    minutes(4);
    assert_eq!(use_code(board.addr, &last).0, 200);
}

#[test]
fn a_code_ends_with_the_sign_in_that_made_it() {
    type End = fn(&Served);
    fn sign_out(b: &Served, everywhere: bool) {
        let body = json!({ "everywhere": everywhere }).to_string();
        let out = b.post("/api/sign-out", &[&b.owner.header()], &body);
        assert_eq!(out.0, 204, "{out:?}");
    }
    let ends: [(&str, End); 4] = [
        ("signed out", |b| sign_out(b, false)),
        ("signed out everywhere", |b| sign_out(b, true)),
        ("a new owner's key", |b| {
            b.access().new_owner_key().unwrap();
        }),
        ("30 days without use", |b| unused_for(&b.owner.data_dir, 31)),
    ];
    for (how, end) in ends {
        let board = Served::new();
        let code = device_code(board.addr, &board.owner.header());
        end(&board);
        // Another browser of the owner's doesn't keep it alive.
        let _ = sign_in(board.addr, board.owner.key.reveal());
        let before = board.access().sign_ins().unwrap().count;
        let refused = use_code(board.addr, &code);
        assert_refused(&refused, 401, "wrong_code", how);
        assert_eq!(board.access().sign_ins().unwrap().count, before, "{how}");
    }
}

#[test]
fn of_devices_that_use_one_code_at_the_same_moment_one_gets_in() {
    let board = Served::new();
    for round in 1..=20 {
        let code = device_code(board.addr, &board.owner.header());
        let start = std::sync::Barrier::new(6);
        let got: Vec<u16> = std::thread::scope(|s| {
            let device = || {
                start.wait();
                use_code(board.addr, &code).0
            };
            let devices: Vec<_> = (0..6).map(|_| s.spawn(device)).collect();
            devices.into_iter().map(|d| d.join().unwrap()).collect()
        });
        let inside = got.iter().filter(|status| **status == 200).count();
        assert_eq!(inside, 1, "round {round}: {got:?}");
        assert_eq!(board.access().sign_ins().unwrap().count, 1 + round);
    }
}

/// The code is looked at, then everybody is signed out, then the device's sign-in would be written.
#[test]
fn no_device_gets_in_past_a_sign_out_everywhere() {
    let dir = temp_dir();
    let owner = Owner::of(&dir);
    for round in 0..200 {
        let mut access = Access::open(&dir).unwrap();
        let maker = access.sign_in(owner.key.reveal()).unwrap().unwrap();
        let made = access.new_device_code(maker.reveal()).unwrap().unwrap();
        std::thread::scope(|s| {
            for _ in 0..3 {
                s.spawn(|| {
                    let mut device = Access::open(&dir).unwrap();
                    device.sign_in_with_code(made.code.reveal()).unwrap();
                });
            }
            // Somewhere between their look at the code and their write.
            std::thread::sleep(Duration::from_micros(10 * (round % 100)));
            access.sign_out_everywhere().unwrap();
        });
        assert_eq!(access.sign_ins().unwrap().count, 0);
    }
    fs::remove_dir_all(dir).unwrap();
}

/// Spending the code and making the sign-in are one: if the second fails, the code still works.
#[test]
fn a_sign_in_that_cannot_be_written_leaves_the_code_unused() {
    let board = Served::new();
    let code = device_code(board.addr, &board.owner.header());
    let raw = raw(&board.owner.data_dir);
    raw.execute_batch(
        "create trigger broken before insert on sign_ins begin select raise(abort, 'broken'); end;",
    )
    .unwrap();
    let failed = use_code(board.addr, &code);
    assert_refused(&failed, 500, "internal", "no sign-in was written");
    let news = board.access().news(&board.owner.sign_in).unwrap().unwrap();
    assert_eq!((news.made, news.code.unwrap().used), (1, false));
    raw.execute_batch("drop trigger broken").unwrap();
    assert_eq!(use_code(board.addr, &code).0, 200);
}

#[test]
fn a_foreign_page_gets_no_code_and_a_malformed_request_repeats_none() {
    let board = Served::new();
    let owner = board.owner.header();
    for site in ["Sec-Fetch-Site: same-site", "Sec-Fetch-Site: cross-site"] {
        let refused = board.post("/api/device-code", &[&owner, site], "{}");
        assert_refused(&refused, 403, "foreign", site);
    }
    // Without a body: this check comes before anything reads one.
    for origin in ["Origin: http://evil.example", "Origin: null"] {
        let headers = [&*owner, JSON, origin];
        let refused = reply(open(board.addr, "POST /api/device-code", &headers));
        assert_eq!(refused.0, 403, "{origin}: {refused:?}");
    }
    let headers = [&*owner, "Content-Type: text/plain", "Content-Length: 2"];
    let mut form = open(board.addr, "POST /api/device-code", &headers);
    form.write_all(b"{}").unwrap();
    assert_refused(
        &reply(form),
        415,
        "not_json",
        "what a foreign form can send",
    );
    assert_eq!(board.get("/api/device-code", &[&owner]).0, 405);
    let news = || board.access().news(&board.owner.sign_in).unwrap().unwrap();
    assert_eq!(news().code, None, "a code was made");

    let code = device_code(board.addr, &owner);
    let key = board.owner.key.reveal();
    for body in [
        json!({ "code": code, "key": key }),
        json!({ &*code: 1 }),
        json!({ "code": [code] }),
        json!(code),
        json!({}),
    ] {
        let refused = board.post("/api/sign-in", &[], &body.to_string());
        assert_refused(&refused, 400, "malformed", "a body of another shape");
        let said = refused.2.to_string();
        assert!(!said.contains("kbd_") && !said.contains("kbo_"), "{said}");
    }
    let foreign = "Sec-Fetch-Site: same-site";
    let body = json!({ "code": code }).to_string();
    let refused = board.post("/api/sign-in", &[foreign], &body);
    assert_refused(&refused, 403, "foreign", "a page on another port");
    assert!(!news().code.unwrap().used);
}

// ---- whether the backups work ----

/// The board of a server whose folder for backups is missing.
fn with_no_backups(board: &Served) {
    let mut backups = Backups::new(&Config {
        data_dir: board.owner.data_dir.clone(),
        backup_dir: Some(board.owner.data_dir.join("no-such-folder")),
        ..Config::default()
    });
    let round = backups.round();
    board
        .board
        .set_backups(backups.health(&round, false).unwrap());
}

#[test]
fn only_the_signed_in_owner_hears_that_the_backups_have_stopped_and_an_open_page_at_once() {
    let served = Served::new();
    let owner = served.owner.header();
    let shown = served.get("/api/board", &[&owner]).2;
    let unknown = json!({ "state": "unknown", "lastGood": "unknown" });
    assert_eq!(shown["backups"], unknown, "no round has ended yet");
    let (cursor, made) = (&shown["cursor"], &shown["signIns"]["made"]);
    let line = format!("GET /api/board?since={cursor}&signIns={made}");
    let (addr, header) = (served.addr, owner.clone());
    let waiting = std::thread::spawn(move || reply(open(addr, &line, &[&header])));
    std::thread::sleep(SETTLED);
    assert!(!waiting.is_finished(), "nothing has happened yet");
    let stopped_at = Instant::now();
    with_no_backups(&served);
    let told = json!({
        "state": "stopped", "lastGood": "unknown",
        "why": "missing", "newestDamaged": false, "ownDisk": false
    });
    assert_eq!(waiting.join().unwrap().2["backups"], told);
    assert!(stopped_at.elapsed() < SOON, "it slept on");

    let role = bearer(served.access().new_role_token(&role()).unwrap().reveal());
    let mut others = served.all(&[]);
    others.extend(served.all(&[&role]));
    others.push(("health".into(), served.get("/healthz", &[])));
    others.push(("form".into(), served.get("/api/sign-in", &[])));
    for call in ["inbox", "mine", "mine?id=q"] {
        let path = format!("/api/agent/{call}");
        others.push((call.into(), served.get(&path, &[&role])));
    }
    for (call, (_, head, body)) in others {
        let said = format!("{head}{body}").to_lowercase();
        assert!(!said.contains("backup"), "{call}: {said}");
        assert!(!said.contains("listening"), "{call}: {said}");
    }
    assert_eq!(served.get("/healthz", &[]).0, 200);
}

// ---- the notice about a new sign-in ----

#[test]
fn a_new_sign_in_is_news_to_every_other_browser_until_its_owner_has_seen_it() {
    let board = Served::new();
    let first = board.owner.header();
    let news = |header: &str| board.get("/api/board", &[header]).2["signIns"].clone();
    let unseen = |header: &str| news(header)["unseen"].clone();
    let seen = |header: &str, made: &Value| {
        let body = json!({ "made": made }).to_string();
        assert_eq!(board.post("/api/sign-ins/seen", &[header], &body).0, 204);
    };
    let enter = || {
        let made = sign_in(board.addr, board.owner.key.reveal());
        bearer(made.2["signIn"].as_str().unwrap())
    };
    assert_eq!(unseen(&first), 0, "nothing about itself");
    let second = enter();
    assert_eq!((unseen(&first), unseen(&second)), (json!(1), json!(0)));

    // In and out again: the count of live ones says nothing, the notice does.
    let third = enter();
    board.post("/api/sign-out", &[&third], r#"{"everywhere":false}"#);
    let shown = news(&first);
    assert_eq!((&shown["count"], &shown["unseen"]), (&json!(2), &json!(2)));
    assert!(shown["lastMade"].as_str() > shown["latest"].as_str());

    // One more comes in between the notice and the owner's press.
    enter();
    seen(&first, &shown["made"]);
    assert_eq!((unseen(&first), unseen(&second)), (json!(1), json!(2)));
    // An older count takes nothing back, and one the board never had hides nothing.
    for made in [json!(0), json!(-1), json!(99), json!(i64::MAX)] {
        seen(&first, &made);
        assert_eq!(unseen(&first), 1, "{made}");
    }
    seen(&first, &news(&first)["made"]);
    assert_eq!((unseen(&first), unseen(&second)), (json!(0), json!(2)));
    let malformed = board.post("/api/sign-ins/seen", &[&first], r#"{"made":"all"}"#);
    assert_refused(&malformed, 400, "malformed", "not a count");
}

#[test]
fn a_new_sign_in_wakes_the_open_pages() {
    let board = Served::new();
    let owner = board.owner.header();
    let shown = board.get("/api/board", &[&owner]).2;
    let (cursor, made) = (&shown["cursor"], &shown["signIns"]["made"]);
    let page = format!("/api/board?since={cursor}&signIns={made}");
    let (addr, line, header) = (board.addr, format!("GET {page}"), owner.clone());
    let waiting = std::thread::spawn(move || reply(open(addr, &line, &[&header])));
    std::thread::sleep(SETTLED);
    assert!(!waiting.is_finished(), "nothing has happened yet");
    let entered = Instant::now();
    assert_eq!(sign_in(board.addr, board.owner.key.reveal()).0, 200);
    let woken = waiting.join().unwrap();
    assert_eq!(woken.2["signIns"]["unseen"], 1);
    assert!(entered.elapsed() < SOON, "it slept on");

    // The page wasn't asking just then: its next poll says which sign-ins it knows, and doesn't wait.
    let asked = Instant::now();
    assert_eq!(board.get(&page, &[&owner]).2["signIns"]["unseen"], 1);
    assert!(asked.elapsed() < SOON, "it slept on");
}

// ---- the binary, on a data dir ----

struct Process {
    child: Child,
    addr: SocketAddr,
    out: BufReader<std::process::ChildStdout>,
}

impl Process {
    fn start(data_dir: &Path) -> Self {
        let mut child = binary(data_dir).spawn().unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        let addr = line.split("listening on ").nth(1);
        let addr = addr.and_then(|a| a.split(' ').next()).unwrap();
        let addr = addr.parse().unwrap();
        Process { child, addr, out }
    }

    /// Kills it and returns everything it wrote.
    fn kill(mut self) -> String {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
        let mut log = String::new();
        self.out.read_to_string(&mut log).unwrap();
        let mut errors = self.child.stderr.take().unwrap();
        errors.read_to_string(&mut log).unwrap();
        log
    }
}

fn binary(data_dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_keelboard"));
    cmd.env_clear()
        .env("KEELBOARD_DATA_DIR", data_dir)
        .env("KEELBOARD_PORT", "0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

/// A data dir as a build without any sign-in left it.
fn old_board() -> PathBuf {
    let dir = temp_dir();
    let mut store = Store::open(dir.join("board.db")).unwrap();
    push(&mut store, "q");
    store.shutdown().unwrap();
    dir
}

#[test]
fn an_old_board_starts_closed_with_its_asks_and_a_restart_keeps_the_sign_in() {
    let dir = old_board();
    let server = Process::start(&dir);
    let has_key = |addr| reply(open(addr, "GET /api/sign-in", &[])).2["hasOwnerKey"].clone();
    assert_eq!(has_key(server.addr), false);
    let closed = reply(open(server.addr, "GET /api/board", &[]));
    assert_refused(&closed, 401, "signed_out", "no key yet");
    let health = reply(open(server.addr, "GET /healthz", &[]));
    assert_eq!(health.0, 200, "the container's check needs no key");

    // As `owner-key` does it, beside the running server.
    let key = Access::open(&dir).unwrap().new_owner_key().unwrap();
    assert_eq!(has_key(server.addr), true);
    let made = sign_in(server.addr, key.reveal());
    let header = bearer(made.2["signIn"].as_str().unwrap());
    let read = |addr| reply(open(addr, "GET /api/board", &[&header]));
    assert_eq!(read(server.addr).2["asks"][0]["id"], "q");
    server.kill();
    let server = Process::start(&dir);
    assert_eq!(read(server.addr).2["asks"][0]["id"], "q");
    server.kill();
    fs::remove_dir_all(dir).unwrap();
}

/// Once where it belongs, and in the wrong places: as a key, in an address, as a field.
fn use_a_code_everywhere(addr: SocketAddr, header: &str) {
    let code = device_code(addr, header);
    sign_in(addr, &code);
    reply(open(addr, &format!("GET /{code}"), &[]));
    let line = format!("GET /api/board?since={code}");
    reply(open(addr, &line, &[header]));
    let field = json!({ &*code: 1 }).to_string();
    post(addr, "/api/sign-in", &[], &field);
    post(addr, "/api/device-code", &[header], &field);
    assert_eq!(use_code(addr, &code).0, 200);
    use_code(addr, &code);
}

#[test]
fn the_log_says_what_happened_and_holds_no_key() {
    let dir = old_board();
    let owner = Owner::of(&dir);
    let token = Access::open(&dir).unwrap().new_role_token(&role()).unwrap();
    let server = Process::start(&dir);
    for _ in 0..20 {
        sign_in(server.addr, token.reveal());
        reply(open(
            server.addr,
            "GET /api/board",
            &[&bearer(token.reveal())],
        ));
    }
    // A live token, one that isn't, and one in the wrong place.
    let settle = json!({ "id": token.reveal(), "answerVersion": 1 }).to_string();
    for key in [&bearer(token.reveal()), &owner.header()] {
        post(server.addr, "/api/agent/settle", &[key], &settle);
        post(server.addr, "/api/agent/push", &[key], "{");
    }
    let made = sign_in(server.addr, owner.key.reveal());
    let header = bearer(made.2["signIn"].as_str().unwrap());
    post(
        server.addr,
        "/api/sign-in",
        &[],
        &json!({ owner.key.reveal(): 1 }).to_string(),
    );
    use_a_code_everywhere(server.addr, &header);
    let mut all = String::new();
    for everywhere in [false, true] {
        let who = if everywhere {
            owner.header()
        } else {
            header.clone()
        };
        let body = json!({ "everywhere": everywhere }).to_string();
        let out = post(server.addr, "/api/sign-out", &[&who], &body);
        assert_eq!(out.0, 204);
        all.push_str(&cookie(&out));
    }
    let log = server.kill();
    let count = |what: &str| log.matches(what).count();
    assert_eq!(count("the owner signed in"), 2, "{log}");
    assert_eq!(count("signed in with a device code"), 1, "{log}");
    assert_eq!(count("made a device code"), 1, "{log}");
    assert_eq!(count("the owner signed out"), 2, "{log}");
    assert_eq!(count("signed out everywhere"), 1, "{log}");
    assert_eq!(
        count("refused a wrong or ended key"),
        1,
        "at most once a minute: {log}"
    );
    for prefix in ["kbo_", "kbr_", "kbs_", "kbf_", "kbd_"] {
        assert!(!log.contains(prefix), "{prefix} in the log: {log}");
        let stored = fs::read(dir.join("access.db")).unwrap();
        assert!(
            !stored.windows(4).any(|w| w == prefix.as_bytes()),
            "{prefix} in the file"
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_damaged_keys_file_stops_the_start_and_never_opens_the_board() {
    let dir = old_board();
    fs::write(dir.join("access.db"), "damaged ".repeat(200)).unwrap();
    let mut child = binary(&dir).spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            child.kill().unwrap();
            panic!("the board started");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(said.contains("access.db is damaged"), "{said}");
    fs::remove_dir_all(dir).unwrap();

    // Damaged while the board runs: no key, no board.
    let board = Served::new();
    fs::write(
        board.owner.data_dir.join("access.db"),
        "damaged ".repeat(200),
    )
    .unwrap();
    let refused = board.get("/api/board", &[&board.owner.header()]);
    assert_refused(&refused, 500, "internal", "damaged");
    let path = board.owner.data_dir.to_str().unwrap();
    assert!(!refused.2.to_string().contains(path), "{refused:?}");
    fs::remove_file(board.owner.data_dir.join("access.db")).unwrap();
}

/// The tables of schema 1 and 2, as #76 and #80 shipped them.
const SCHEMA_1: &str = "
create table owner_key(one integer primary key check(one = 1), hash blob not null, made_at text not null) strict;
create table role_tokens(role text primary key, hash blob not null unique, made_at text not null) strict;";
const SCHEMA_2: &str = "
create table sign_ins(hash blob primary key, files_hash blob not null unique, made_at text not null, used_at text not null) strict;
create table board(one integer primary key check(one = 1), id text not null) strict;";

/// The keys of the board in `dir`, in a file as an older build made it.
fn put_back_to(dir: &Path, version: i64) {
    let (path, newer) = (dir.join("access.db"), dir.join("newer.db"));
    fs::rename(&path, &newer).unwrap();
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute("attach ?1 as newer", [newer.to_str().unwrap()])
        .unwrap();
    let copy = "insert into owner_key select * from newer.owner_key;
        insert into role_tokens select * from newer.role_tokens;";
    old.execute_batch(&[SCHEMA_1, copy].concat()).unwrap();
    if version == 2 {
        let copy = "insert into board select one, id from newer.board;
            insert into sign_ins select hash, files_hash, made_at, used_at from newer.sign_ins;";
        old.execute_batch(&[SCHEMA_2, copy].concat()).unwrap();
    }
    old.pragma_update(None, "application_id", i32::from_be_bytes(*b"KBK1"))
        .unwrap();
    old.pragma_update(None, "user_version", version).unwrap();
    drop(old);
    fs::remove_file(newer).unwrap();
}

#[test]
fn a_keys_file_of_an_older_build_is_upgraded_in_place_and_keeps_what_it_has() {
    for version in [1, 2] {
        let dir = temp_dir();
        let owner = Owner::of(&dir);
        let mut access = Access::open(&dir).unwrap();
        let token = access.new_role_token(&role()).unwrap();
        let id = access.board_id().unwrap();
        drop(access);
        put_back_to(&dir, version);

        // Commands and requests open it at the same time.
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| Access::open(&dir).unwrap());
            }
        });
        let mut access = Access::open(&dir).unwrap();
        let holder = |access: &Access, key: &str| access.holder(key).unwrap();
        assert_eq!(holder(&access, owner.key.reveal()), Some(Holder::Owner));
        let by_token = holder(&access, token.reveal());
        assert_eq!(by_token, Some(Holder::Role(role())));
        let signed_in = version == 2;
        let by_sign_in = holder(&access, &owner.sign_in);
        assert_eq!(by_sign_in, signed_in.then_some(Holder::Browser));
        assert_eq!(access.board_id().unwrap() == id, signed_in);
        let unseen = |access: &Access| Some(access.news(&owner.sign_in).unwrap()?.unseen);
        assert_eq!(
            unseen(&access),
            signed_in.then_some(0),
            "an old sign-in is no news"
        );
        assert!(access.sign_in(owner.key.reveal()).unwrap().is_some());
        assert_eq!(unseen(&access), signed_in.then_some(1));
        let code = access.new_device_code(&owner.sign_in).unwrap();
        assert_eq!(code.is_some(), signed_in);
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn blob_ids_have_no_part_that_stays_the_same() {
    let mut store = Store::open_in_memory().unwrap();
    let ids: Vec<Value> = (0..200)
        .map(|_| store.put_blob(b"x", "image/png").unwrap().id.url().into())
        .collect();
    // As a counter or a clock in them would. That they come from the operating system is for review.
    let ids: Vec<u128> = ids
        .iter()
        .map(|url| u128::from_str_radix(&url.as_str().unwrap()[7..], 16).unwrap())
        .collect();
    let always = ids.iter().fold(u128::MAX, |all, id| all & id);
    let never = ids.iter().fold(0, |all, id| all | id);
    assert_eq!((always, never), (0, u128::MAX));
}
