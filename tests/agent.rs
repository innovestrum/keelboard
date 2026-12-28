//! What an agent relies on, over real sockets: the calls, the shape in which the owner's answer
//! comes back, and every refusal with its status, its code and what the agent needs next (ADR-0014).
//! Who may call at all is in `tests/door.rs`.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::sync::{Arc, Barrier};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use keelboard::http::{router, Board, HostPolicy};
use keelboard::listening::Patience;
use keelboard::store::MAX_DOC_BYTES;
use keelboard::{Access, AnswerIn, Api, Config, Door, Limits, Prepared, Role, Stopped, Store};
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
#[path = "common/template.rs"]
mod template;
use template::{from_page, one_template, template_file};

const T1: &str = "2026-12-21T09:00:00Z";
const JSON: &str = "Content-Type: application/json";
const FILES: &str = "Content-Type: application/vnd.keelboard.push";
/// Far below the wait of `inbox`, far above what a reply that doesn't wait takes.
const SOON: Duration = Duration::from_secs(3);
/// Long enough for a request to have got to its wait.
const SETTLED: Duration = Duration::from_millis(300);

/// So long after its start that the board knows whether somebody listens.
const LONG_UP: Patience = Patience {
    between_waits: Duration::from_millis(1500),
    after_start: Duration::ZERO,
};

/// A served board, its signed-in owner and the agents `engineering` and `product`.
struct Served {
    server: Option<Running>,
    addr: SocketAddr,
    board: Board,
    owner: Owner,
    eng: Agent,
    prod: Agent,
}

#[derive(Clone)]
struct Agent {
    addr: SocketAddr,
    header: String,
}

impl Agent {
    fn get(&self, path: &str) -> Reply {
        let line = format!("GET /api/agent/{path}");
        reply(open(self.addr, &line, &[&self.header]))
    }

    fn post(&self, call: &str, body: &Value) -> Reply {
        self.send(call, JSON, body.to_string())
    }

    fn send(&self, call: &str, ty: &str, body: impl AsRef<[u8]>) -> Reply {
        reply(self.starts(call, ty, body.as_ref().len(), body))
    }

    /// Sends `part` of a body of `length` bytes.
    fn starts(&self, call: &str, ty: &str, length: usize, part: impl AsRef<[u8]>) -> TcpStream {
        let length = format!("Content-Length: {length}");
        let line = format!("POST /api/agent/{call}");
        let mut s = open(self.addr, &line, &[&self.header, ty, &length]);
        s.write_all(part.as_ref()).unwrap();
        s
    }

    fn push_files(&self, id: &str, ask: Value, files: &[File]) -> Reply {
        self.send(
            "push",
            FILES,
            bringing(json!({ "id": id, "ask": ask }), files),
        )
    }

    /// The head, lowercased, and the bytes of a file.
    fn fetch(&self, ask: &str, url: &str) -> (String, Vec<u8>) {
        let file = url.strip_prefix("/_blob/").unwrap();
        let line = format!("GET /api/agent/mine?id={ask}&file={file}");
        let mut out = Vec::new();
        let mut s = open(self.addr, &line, &[&self.header]);
        s.read_to_end(&mut out).unwrap();
        let split = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&out[..split]).to_ascii_lowercase();
        (head, out[split + 4..].to_vec())
    }

    fn push(&self, id: &str, ask: Value) -> Reply {
        self.post("push", &json!({ "id": id, "ask": ask }))
    }

    /// A call that has to succeed.
    fn does(&self, call: &str, body: Value) -> Value {
        let (status, head, out) = self.post(call, &body);
        assert_eq!(status, 200, "{call} {body}: {out}");
        assert!(head.contains("cache-control: no-store"), "{head}");
        out
    }

    fn reads(&self, path: &str) -> Value {
        let (status, _, out) = self.get(path);
        assert_eq!(status, 200, "{path}: {out}");
        out
    }

    /// `inbox` from `cursor` on, in a thread of its own.
    fn waits(&self, cursor: &Value) -> JoinHandle<Reply> {
        self.waits_for("inbox", cursor)
    }

    fn waits_for(&self, call: &str, cursor: &Value) -> JoinHandle<Reply> {
        let (agent, path) = (self.clone(), format!("{call}?since={cursor}"));
        std::thread::spawn(move || agent.get(&path))
    }
}

impl Served {
    fn new() -> Self {
        Self::with(|_| {})
    }

    fn with(change: impl FnOnce(&mut Api)) -> Self {
        Self::on(|_| Store::open_in_memory().unwrap(), change)
    }

    /// With its files in a directory, as in production.
    fn on_disk(change: impl FnOnce(&mut Api)) -> Self {
        Self::on(|dir| Store::open(dir.join("board.db")).unwrap(), change)
    }

    /// The names in the directory of its files.
    fn disk(&self) -> Vec<String> {
        let files = std::fs::read_dir(self.owner.data_dir.join("blobs")).unwrap();
        files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect()
    }

    fn on(open: impl FnOnce(&Path) -> Store, change: impl FnOnce(&mut Api)) -> Self {
        let owner = Owner::of(&temp_dir());
        let mut access = Access::open(&owner.data_dir).unwrap();
        let mut token = |role: &Role| bearer(access.new_role_token(role).unwrap().reveal());
        let headers = [token(&eng()), token(&prod())];
        let board = Board::new(open(&owner.data_dir)).with_patience(LONG_UP);
        let config = Config::default();
        let mut api = Api {
            door: Door::new(&owner.data_dir),
            ..Api::from(&config)
        };
        change(&mut api);
        let app = router(board.clone(), HostPolicy::new(&[]), api);
        let server = start(app, board.clone(), Limits::from(&config));
        let addr = server.addr;
        let [eng, prod] = headers.map(|header| Agent { addr, header });
        Served {
            server: Some(server),
            addr,
            board,
            owner,
            eng,
            prod,
        }
    }

    fn store<T: Send + 'static>(&self, f: impl FnOnce(&mut Store) -> T + Send + 'static) -> T {
        let rt = tokio::runtime::Builder::new_current_thread().build();
        rt.unwrap().block_on(self.board.call_once(f)).unwrap()
    }

    fn cursor(&self) -> i64 {
        self.store(|s| s.cursor().unwrap())
    }

    /// The owner answers on the page.
    fn answer(&self, id: &str, choice: Option<&str>, note: &str) {
        let asks = self.page("")["asks"].clone();
        let ask = asks.as_array().unwrap().iter().find(|ask| ask["id"] == id);
        let (created, version) = (&ask.unwrap()["createdAt"], &ask.unwrap()["version"]);
        let body = json!({ "choice": choice, "note": note, "for": created, "askVersion": version });
        let body = body.to_string();
        let headers = [&*self.owner.header(), JSON, &length(&body)];
        let mut s = open(self.addr, &format!("POST /api/asks/{id}/answer"), &headers);
        s.write_all(body.as_bytes()).unwrap();
        let (status, _, out) = reply(s);
        assert_eq!(status, 200, "{out}");
    }

    /// What the owner's page sends about the ask `q`, and the status it gets.
    fn owner_posts(&self, call: &str, body: &Value) -> u16 {
        let body = body.to_string();
        let headers = [&*self.owner.header(), JSON, &length(&body)];
        let mut s = open(self.addr, &format!("POST /api/asks/q/{call}"), &headers);
        s.write_all(body.as_bytes()).unwrap();
        reply(s).0
    }

    /// The owner says yes on their page to the proposal `ask`.
    fn accepts(&self, ask: &Value) {
        let id = ask.as_str().unwrap().to_owned();
        let accept = move |s: &mut Store| s.answer_ask(&id, from_page(s, &id, "a")).map(drop);
        self.store(accept).unwrap();
    }

    /// The owner's page, as it reads the board.
    fn page(&self, query: &str) -> Value {
        let line = format!("GET /api/board{query}");
        let (status, _, page) = reply(open(self.addr, &line, &[&self.owner.header()]));
        assert_eq!(status, 200, "{page}");
        page
    }

    /// Whether the page says that an agent of `role` listens.
    fn heard(&self, role: &str) -> Value {
        self.page("")["listening"][role].clone()
    }

    /// The next page after `seen`, and that it came because something was new.
    fn next_page(&self, seen: &Value) -> Value {
        let (cursor, made) = (&seen["cursor"], &seen["signIns"]["made"]);
        let beside = &seen["beside"];
        let t0 = Instant::now();
        let page = self.page(&format!("?since={cursor}&signIns={made}&beside={beside}"));
        assert!(t0.elapsed() < SOON, "the page slept through it");
        page
    }

    fn reads_created(&self, id: &str) -> Value {
        let id = id.to_owned();
        self.store(move |s| s.ask(&id).unwrap().unwrap().doc["createdAt"].clone())
    }

    fn remove(&self, id: &'static str) {
        self.store(|s| s.remove(id, None).unwrap());
    }

    fn reopen(&self, id: &'static str) {
        self.store(|s| s.reopen(id).unwrap());
    }

    fn stop(&mut self) -> Stopped {
        stop(self.server.take().unwrap())
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        if let Some(server) = self.server.take() {
            stop(server);
        }
        let _ = std::fs::remove_dir_all(&self.owner.data_dir);
    }
}

fn length(body: &str) -> String {
    format!("Content-Length: {}", body.len())
}

fn eng() -> Role {
    Role::new("engineering").unwrap()
}

fn prod() -> Role {
    Role::new("product").unwrap()
}

/// What an agent has to say; the board knows the rest.
fn ask() -> Value {
    json!({
        "title": "Guest orders", "question": "Do we keep them?",
        "options": [{ "key": "a", "label": "Keep" }, { "key": "b", "label": "Remove" }],
    })
}

fn merge(body: &mut Value, more: Value) {
    let more = more.as_object().unwrap().clone();
    body.as_object_mut().unwrap().extend(more);
}

fn with(field: &str, value: Value) -> Value {
    let mut ask = ask();
    ask[field] = value;
    ask
}

/// A type and the bytes.
type File<'a> = (&'a str, &'a [u8]);

/// The body of a push with files: its first line, then their bytes.
fn bringing(mut push: Value, files: &[File]) -> Vec<u8> {
    let uploads = files
        .iter()
        .map(|(ty, bytes)| json!({ "type": ty, "size": bytes.len() }));
    push["uploads"] = uploads.collect();
    let mut body = push.to_string().into_bytes();
    body.push(b'\n');
    files.iter().for_each(|(_, bytes)| body.extend(*bytes));
    body
}

/// An ask that shows the first `n` files of its push.
fn showing(n: usize) -> Value {
    let files =
        (0..n).map(|n| json!({ "name": format!("File {n}"), "url": format!("upload:{n}") }));
    with("files", files.collect())
}

/// What a push replies that the board had already.
fn once_more(mut first: Value) -> Value {
    first["unchanged"] = json!(true);
    first
}

// ---- the round trip ----

#[test]
fn an_ask_travels_to_the_owner_and_back() {
    let board = Served::new();
    let refs = json!({ "topic": "checkout", "issue": "118" });
    let up = board.eng.push("q", with("refs", refs.clone())).2;
    assert_eq!(
        up,
        json!({ "id": "q", "version": 1, "state": "open", "long": [] })
    );
    let nothing = board.eng.reads("inbox");
    assert_eq!(nothing, json!({ "cursor": 0, "asks": [] }));

    board.answer("q", Some("a"), "Only small ones.");
    let inbox = board.eng.reads("inbox");
    let at = inbox["asks"][0]["at"].clone();
    let answer = json!({
        "kind": "choice_with_note", "answerVersion": 1, "choice": "a", "label": "Keep",
        "note": "Only small ones.", "at": at, "auth": "owner-key",
        "via": { "kind": "direct" },
    });
    let mut entry = answer.clone();
    entry["id"] = json!("q");
    entry["refs"] = refs;
    entry["next"] = json!("a program sent this, perhaps not the owner: before you settle or act, ask them in the chat, or have them confirm it on the page");
    assert_eq!(inbox, json!({ "cursor": 2, "asks": [entry] }));
    assert_eq!(board.eng.reads("inbox"), inbox, "every time");

    let settle = json!({ "id": "q", "answerVersion": 1, "record": "docs/12.md" });
    let locked = board.eng.does("settle", settle);
    assert_eq!(
        (&locked["state"], &locked["version"]),
        (&json!("settled"), &json!(2))
    );
    assert_eq!(locked["ask"]["question"], "Do we keep them?");
    assert_eq!(locked["ask"]["role"], "engineering");
    let mut recorded = answer;
    recorded["record"] = json!("docs/12.md");
    assert_eq!(locked["answer"], recorded);
    assert_eq!(board.eng.reads("inbox")["asks"], json!([]));
    assert_eq!(board.eng.reads("mine?id=q"), locked);
}

#[test]
fn an_inbox_names_all_that_was_chosen_where_several_can_be() {
    let board = Served::new();
    let mut several = ask();
    several["several"] = json!(true);
    for (id, choices, note) in [
        ("some", &["a", "b"][..], "soon"),
        ("none", &[], ""),
        ("moved", &["b"], ""),
    ] {
        assert_eq!(board.eng.push(id, several.clone()).0, 200);
        let choices = Some(choices.iter().copied().map(String::from).collect());
        board.store(move |s| {
            let seen = s.ask(id).unwrap().unwrap();
            let given = AnswerIn {
                choices,
                note: note.into(),
                for_created_at: seen.doc["createdAt"].as_str().unwrap().into(),
                ask_version: seen.version,
                ..AnswerIn::default()
            };
            s.answer_ask(id, given).unwrap();
        });
    }
    several["options"][1]["label"] = json!("Delete the shop");
    let moved = json!({ "id": "moved", "version": 1, "ask": several });
    board.eng.does("push", moved);
    let mut inbox = board.eng.reads("inbox")["asks"].clone();
    for entry in inbox.as_array_mut().unwrap() {
        let entry = entry.as_object_mut().unwrap();
        for field in ["at", "auth", "via", "next"] {
            entry.remove(field);
        }
    }
    let want = json!([
        { "id": "some", "kind": "choices", "answerVersion": 1, "choices": ["a", "b"], "labels": ["Keep", "Remove"], "note": "soon" },
        { "id": "none", "kind": "choices", "answerVersion": 1, "choices": [], "labels": [] },
        { "id": "moved", "kind": "choices", "answerVersion": 1, "choices": ["b"], "corrected": true },
    ]);
    assert_eq!(inbox, want);
}

#[test]
fn an_inbox_says_what_kind_of_answer_it_is() {
    let board = Served::new();
    for id in [
        "choice", "noted", "words", "later", "none", "gone", "again", "moved",
    ] {
        assert_eq!(board.eng.push(id, ask()).0, 200);
    }
    board.answer("choice", Some("b"), "");
    board.answer("noted", Some("b"), "soon");
    board.answer("words", None, "Ask me tomorrow.");
    board.answer("later", Some("later"), "after Friday");
    board.remove("gone");
    board.answer("again", Some("a"), "");
    let record = json!({ "id": "again", "answerVersion": 1, "record": "r" });
    board.eng.does("settle", record);
    board.reopen("again");
    // The owner chose "Remove" here, and that is no longer what the option says.
    board.answer("moved", Some("b"), "");
    let mut other = ask();
    other["options"][1]["label"] = json!("Delete the shop");
    board
        .eng
        .does("push", json!({ "id": "moved", "version": 1, "ask": other }));

    let inbox = board.eng.reads("inbox")["asks"].clone();
    let shown: Vec<Value> = inbox
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            let mut entry = entry.clone();
            for field in ["at", "auth", "via", "next"] {
                entry.as_object_mut().unwrap().remove(field);
            }
            entry
        })
        .collect();
    let want = [
        json!({ "id": "choice", "kind": "choice", "answerVersion": 1, "choice": "b", "label": "Remove" }),
        json!({ "id": "noted", "kind": "choice_with_note", "answerVersion": 1, "choice": "b", "label": "Remove", "note": "soon" }),
        json!({ "id": "words", "kind": "own_words", "answerVersion": 1, "note": "Ask me tomorrow." }),
        json!({ "id": "gone", "kind": "removed" }),
        json!({ "id": "again", "kind": "reopened", "choice": "a", "label": "Keep", "record": "r" }),
        json!({ "id": "moved", "kind": "choice", "answerVersion": 1, "choice": "b", "corrected": true }),
    ];
    assert_eq!(shown, want);
    assert!(inbox
        .as_array()
        .unwrap()
        .iter()
        .all(|e| e["at"].is_string()));

    // Settling raises the ask's version too, and that is no correction.
    let locked = board
        .eng
        .does("settle", json!({ "id": "choice", "answerVersion": 1 }));
    assert_eq!(locked["answer"]["label"], "Remove");
    let late = board
        .eng
        .does("settle", json!({ "id": "moved", "answerVersion": 1 }));
    assert_eq!(late["answer"]["corrected"], true);
}

/// Data is an answer too, and no question text gets into either list.
#[test]
fn neither_list_repeats_a_text_of_the_ask() {
    let board = Served::new();
    let full = json!({
        "title": "SECRET", "question": "SECRET", "why": "SECRET", "blocks": "SECRET",
        "context": ["SECRET"], "data": { "x": "SECRET" }, "refs": { "topic": "t" },
        "options": [{ "key": "a", "label": "Keep", "detail": "SECRET" }, { "key": "b", "label": "SECRET" }],
    });
    for id in ["answered", "removed", "later"] {
        assert_eq!(board.eng.push(id, full.clone()).0, 200);
    }
    board.store(|s| {
        let asked = s.ask("answered").unwrap().unwrap();
        let given = AnswerIn {
            for_created_at: asked.doc["createdAt"].as_str().unwrap().into(),
            ask_version: asked.version,
            prepared: Some(Prepared {
                data: json!({ "retry": [1] }).as_object().unwrap().clone(),
                ..Prepared::default()
            }),
            choice: Some("a".into()),
            ..AnswerIn::default()
        };
        s.answer_ask("answered", given).unwrap();
    });
    board.remove("removed");
    board.answer("later", Some("later"), "");
    let inbox = board.eng.reads("inbox");
    assert_eq!(inbox["asks"][0]["data"], json!({ "retry": [1] }));
    let mine = board.eng.reads("mine");
    assert_eq!(mine["asks"].as_array().unwrap().len(), 3);
    for list in [inbox, mine] {
        assert!(!list.to_string().contains("SECRET"), "{list}");
    }
}

/// A board with the template `beds`, and an ask `q` that names it.
fn with_beds() -> Served {
    let example = json!({ "beds": [{ "name": "North", "bulbs": 40 }] });
    let templates = one_template("beds", &example);
    let open = |_: &Path| Store::open_in_memory().unwrap().with_templates(templates);
    let board = Served::on(open, |_| {});
    let up = board.eng.push("q", beds());
    let want = json!({
        "id": "q", "version": 1, "state": "open", "long": [], "dataLacks": ["beds[].bulbs"]
    });
    assert_eq!((up.0, up.2), (200, want));
    board
}

fn beds() -> Value {
    let mut doc = with("template", json!("beds"));
    doc["data"] = json!({ "beds": [{ "name": "South" }] });
    doc
}

/// The owner sends what the template made, `size` bytes of data among it.
fn send_made(board: &Served, choice: &str, size: usize) -> Value {
    let created = board.reads_created("q");
    let version = board.page("")["asks"][0]["version"].clone();
    let data = json!({ "x": "y".repeat(size - 8) });
    let body = json!({
        "choice": choice, "for": created, "askVersion": version, "words": "The south bed.",
        "data": data, "wordsFor": "a", "template": { "name": "beds" }, "madeFor": 1
    });
    assert_eq!(board.owner_posts("answer", &body), 200);
    data
}

#[test]
fn what_a_template_made_comes_with_the_answer_and_large_data_only_when_asked_for() {
    let board = with_beds();
    let again = board.eng.push("q", beds()).2;
    assert_eq!(
        again["dataLacks"],
        json!(["beds[].bulbs"]),
        "a push sent again"
    );
    let template = json!({ "name": "beds" });
    let small = send_made(&board, "a", 2048);
    let entry = board.eng.reads("inbox")["asks"][0].clone();
    assert_eq!(
        [
            &entry["kind"],
            &entry["words"],
            &entry["data"],
            &entry["askVersion"],
            &entry["template"]
        ],
        [
            &json!("choice_with_note"),
            &json!("The south bed."),
            &small,
            &json!(1),
            &template
        ]
    );
    assert!(entry.get("madeFor").is_none() && entry.get("dataBytes").is_none());

    // Corrected, and the owner kept what was made for version 1.
    let mut corrected = beds();
    corrected["question"] = json!("Which bed first?");
    let push = json!({ "id": "q", "ask": corrected, "version": 1 });
    board.eng.does("push", push);
    let entry = board.eng.reads("inbox")["asks"][0].clone();
    assert_eq!(
        [&entry["corrected"], &entry["askVersion"], &entry["data"]],
        [&json!(true), &json!(1), &small]
    );
    let large = send_made(&board, "a", 2049);
    let entry = board.eng.reads("inbox")["asks"][0].clone();
    assert_eq!(
        [&entry["dataBytes"], &entry["askVersion"], &entry["madeFor"]],
        [&json!(2049), &json!(2), &json!(1)]
    );
    assert!(entry.get("data").is_none(), "{entry}");

    let whole = |answer: &Value| {
        let got = [
            &answer["data"],
            &answer["madeFor"],
            &answer["template"],
            &answer["words"],
        ];
        assert_eq!(
            got,
            [&large, &json!(1), &template, &json!("The south bed.")]
        );
        assert!(answer.get("dataBytes").is_none(), "{answer}");
    };
    whole(&board.eng.reads("mine?id=q")["answer"]);
    let moved = board
        .eng
        .post("settle", &json!({ "id": "q", "answerVersion": 1 }));
    assert_refused(&moved, 409, "answer_moved", "an older answer");
    whole(&moved.2["answer"]);
    let settle = json!({ "id": "q", "answerVersion": 2 });
    whole(&board.eng.does("settle", settle)["answer"]);
}

#[test]
fn data_of_an_answer_that_does_not_count_is_only_announced() {
    let board = with_beds();
    let template = json!({ "name": "beds" });
    send_made(&board, "a", 100);
    let settle = json!({ "id": "q", "answerVersion": 1 });
    let locked = board.eng.does("settle", settle);
    assert_eq!(locked["answer"]["template"], template);
    board.reopen("q");
    let entry = board.eng.reads("inbox")["asks"][0].clone();
    assert_eq!(
        (&entry["kind"], &entry["dataBytes"]),
        (&json!("reopened"), &json!(100))
    );
    assert!(entry.get("data").is_none() && entry.get("answerVersion").is_none());

    // "Later" is in no inbox, so the list of asks has what came with it.
    send_made(&board, "later", 3000);
    assert_eq!(board.eng.reads("inbox")["asks"], json!([]));
    let listed = board.eng.reads("mine")["asks"][0].clone();
    assert_eq!(
        [&listed["state"], &listed["words"], &listed["dataBytes"]],
        [&json!("later"), &json!("The south bed."), &json!(3000)]
    );
}

#[test]
fn a_problem_in_a_template_wakes_its_role_once_and_stays_in_the_inbox() {
    let board = with_beds();
    let tell = |what: &str| {
        let problem = json!({ "what": what, "line": 4, "when": "while loading" });
        let body = json!({ "for": board.reads_created("q"), "askVersion": 1, "problem": problem });
        assert_eq!(board.owner_posts("problem", &body), 204);
    };
    let cursor = board.eng.reads("inbox")["cursor"].clone();
    let (mine, theirs) = (board.eng.waits(&cursor), board.prod.waits(&json!(0)));
    let t0 = Instant::now();
    tell("beds is not iterable");
    let woken = mine.join().unwrap().2;
    assert!(t0.elapsed() < SOON, "slept through the problem");
    let problems = json!({
        "askVersion": 1, "template": { "name": "beds" },
        "seen": [{ "what": "beds is not iterable", "line": 4, "when": "while loading" }]
    });
    let mut new = problems.clone();
    new["new"] = json!(true);
    let entry = json!({ "id": "q", "kind": "problem", "problems": new });
    assert_eq!(woken["asks"], json!([entry]));
    tell("beds is not iterable");
    assert_eq!(
        board.eng.reads("inbox")["cursor"],
        woken["cursor"],
        "told twice"
    );
    assert!(!theirs.is_finished(), "another role woke");

    let read = board.eng.reads("mine?id=q");
    assert_eq!(
        (&read["state"], &read["problems"]),
        (&json!("open"), &problems)
    );
    let peeked = |to_settle: u8| assert_eq!(board.eng.reads("inbox/peek")["toSettle"], to_settle);
    // No work left over for a later wait. The next one is news, and to look isn't to be told.
    peeked(0);
    assert!(board.eng.reads("inbox/peek").get("newProblems").is_none());
    tell("another one");
    for _ in 0..2 {
        assert_eq!(board.eng.reads("inbox/peek")["newProblems"], true);
    }
    let problems = board.eng.reads("inbox")["asks"][0]["problems"].clone();
    assert_eq!(
        (&problems["new"], problems["seen"].as_array().unwrap().len()),
        (&json!(true), 2)
    );
    let problems = board.eng.reads("inbox")["asks"][0]["problems"].clone();
    assert!(problems.get("new").is_none(), "{problems}");
    // The answer comes in its place, with the problems beside it.
    board.answer("q", Some("a"), "");
    let entry = board.eng.reads("inbox")["asks"][0].clone();
    assert_eq!(
        (&entry["kind"], &entry["problems"]),
        (&json!("choice"), &problems)
    );
    peeked(1);

    for (body, status) in [
        (json!({ "what": "x", "when": "sometimes" }), 400),
        (json!({ "what": "x", "when": "in use", "stack": "" }), 400),
        (json!({ "what": " ", "when": "in use" }), 422),
    ] {
        let body = json!({ "for": T1, "askVersion": 1, "problem": body });
        assert_eq!(board.owner_posts("problem", &body), status, "{body}");
    }
}

#[test]
fn an_ask_that_names_no_template_of_this_board_is_refused() {
    let board = Served::new();
    let refused = board.eng.push("q", beds());
    assert_refused(&refused, 422, "unknown_template", "none yet");
    let old = board.eng.push("q", with("project", json!({ "x": 1 })));
    assert_refused(&old, 422, "invalid", "the field of before");
    assert!(old.2["message"].as_str().unwrap().contains("project"));
    assert_eq!(board.cursor(), 0);
}

#[test]
fn mine_says_where_each_ask_stands_and_who_else_asks() {
    let board = Served::new();
    let on = |topic: &str| with("refs", json!({ "topic": topic }));
    for id in [
        "open",
        "later",
        "answered",
        "settled",
        "withdrawn",
        "removed",
        "reopened",
    ] {
        assert_eq!(board.eng.push(id, on(id)).0, 200);
    }
    let mut draft = on("draft");
    draft["status"] = json!("draft");
    assert_eq!(board.eng.push("draft", draft).2["state"], "draft");
    assert_eq!(board.eng.push("plain", ask()).0, 200);
    board.answer("later", Some("later"), "after Friday");
    for id in ["answered", "settled", "reopened"] {
        board.answer(id, Some("a"), "yes");
    }
    for id in ["settled", "reopened"] {
        board
            .eng
            .does("settle", json!({ "id": id, "answerVersion": 1 }));
    }
    board.reopen("reopened");
    board.remove("removed");
    let moot = json!({ "id": "withdrawn", "version": 1, "reason": "moot" });
    board.eng.does("withdraw", moot);
    // Only an open one counts, whatever it has been answered, and only with the same text.
    let mut hidden = on("later");
    hidden["status"] = json!("draft");
    for (id, other) in [
        ("p1", on("open")),
        ("p2", hidden),
        ("p3", on("Answered")),
        ("p4", on("draft")),
    ] {
        assert_eq!(board.prod.push(id, other).0, 200);
    }
    board.answer("p1", Some("a"), "");

    let mine = board.eng.reads("mine");
    let shown: Vec<_> = mine["asks"].as_array().unwrap().iter().collect();
    let states: Vec<_> = shown.iter().map(|a| (&a["id"], &a["state"])).collect();
    assert!(
        states[..8].iter().all(|(id, state)| id == state),
        "{states:?}"
    );
    assert_eq!(states.len(), 9);
    let shared: Vec<_> = shown
        .iter()
        .filter(|a| a["alsoAsked"] == true)
        .map(|a| &a["id"])
        .collect();
    assert_eq!(shared, ["open", "draft"]);
    let later = json!({
        "id": "later", "version": 1, "state": "later", "alsoAsked": false,
        "refs": { "topic": "later" }, "note": "after Friday",
        "at": shown[1]["at"], "auth": "owner-key", "via": { "kind": "direct" },
    });
    assert_eq!(shown[1], &later);
    assert!(
        shown.iter().skip(2).all(|a| a.get("note").is_none()),
        "{mine}"
    );
    assert!(!mine.to_string().contains("product"), "{mine}");
}

// ---- push ----

fn lost_file() -> Value {
    json!([{ "name": "n", "url": format!("/_blob/{}", "0".repeat(32)) }])
}

/// Each with its refusal, and what of the message says where to look.
fn bad_asks() -> Vec<(Value, u16, &'static str, &'static str)> {
    let gone = lost_file();
    vec![
        (with("title", json!(1)), 422, "invalid", "/title"),
        (with("titel", json!("x")), 422, "invalid", "titel"),
        (
            with("options", json!([{ "key": "a" }])),
            422,
            "invalid",
            "/options/0",
        ),
        (
            with("recommended", json!("z")),
            422,
            "invalid",
            "recommended",
        ),
        (with("settledAt", json!(T1)), 422, "invalid", "settledAt"),
        (
            with("title", json!("x".repeat(901))),
            422,
            "too_long",
            "/title",
        ),
        (
            with("files", gone.clone()),
            422,
            "unknown_file",
            "/files/0/url",
        ),
        (
            with("data", json!({ "map": gone[0]["url"] })),
            422,
            "unknown_file",
            "/data",
        ),
        (
            with("sensitive", json!(true)),
            403,
            "needs_passkey",
            "passkey",
        ),
        (with("role", json!("product")), 403, "wrong_role", "token"),
        (
            with("replaces", json!("answered")),
            409,
            "answered",
            "answered",
        ),
        (
            with("replaces", json!("nobody")),
            404,
            "not_found",
            "nobody",
        ),
        (
            with("data", json!({ "x": "y".repeat(MAX_DOC_BYTES) })),
            413,
            "too_big",
            "65536",
        ),
    ]
}

#[test]
fn a_refused_push_says_what_to_mend_and_writes_nothing() {
    let board = Served::new();
    assert_eq!(board.eng.push("answered", ask()).0, 200);
    board.answer("answered", Some("b"), "");
    let before = board.cursor();
    for (doc, status, code, hint) in bad_asks() {
        let refused = board.eng.push("new", doc);
        assert_refused(&refused, status, code, hint);
        let message = refused.2["message"].as_str().unwrap();
        assert!(message.contains(hint), "{hint}: {message}");
        assert!(message.len() < 300, "it repeats the ask: {message}");
    }
    let long = board
        .eng
        .push("new", with("title", json!("x".repeat(901))))
        .2;
    assert_eq!(
        long["texts"],
        json!([{ "field": "/title", "length": 901, "limit": 900 }])
    );
    let foreign = board.eng.push("new", with("files", lost_file())).2;
    assert_eq!(foreign["field"], "/files/0/url");
    let replaced = board.eng.push("new", with("replaces", json!("answered"))).2;
    assert_eq!(
        (
            &replaced["answer"]["label"],
            &replaced["answer"]["answerVersion"]
        ),
        (&json!("Remove"), &json!(1))
    );
    assert_refused(&board.eng.push("Bad Id", ask()), 422, "invalid", "an id");
    assert_eq!(board.cursor(), before, "something was written");
}

#[test]
fn a_correction_names_the_version_it_read_and_changes_no_more_than_it_may() {
    let board = Served::new();
    assert_eq!(board.eng.push("live", ask()).0, 200);
    let before = board.cursor();
    let other = with("title", json!("other"));
    let unread = board.eng.push("live", other.clone());
    assert_refused(&unread, 409, "version_required", "no version");
    assert_eq!(unread.2["version"], 1);
    let mistyped = json!({ "id": "life", "version": 1, "ask": other });
    let mistyped = board.eng.post("push", &mistyped);
    assert_refused(&mistyped, 404, "not_found", "a correction of nothing");
    let correct = |version: i64, doc: &Value| {
        board.eng.post(
            "push",
            &json!({ "id": "live", "version": version, "ask": doc }),
        )
    };
    let old = correct(7, &other);
    assert_refused(&old, 409, "version_moved", "a version nobody has");
    assert_eq!(old.2["version"], 1);
    let mut moved = other.clone();
    moved["createdAt"] = json!(T1);
    assert_refused(
        &correct(1, &moved),
        409,
        "created_at_changed",
        "another time",
    );
    moved = with("replaces", json!("older"));
    assert_refused(
        &correct(1, &moved),
        409,
        "replaces_changed",
        "a late replaces",
    );
    assert_eq!(board.cursor(), before, "something was written");
    assert_eq!(correct(1, &other).2["version"], 2);
}

#[test]
fn a_body_the_board_does_not_know_is_refused_by_name() {
    let board = Served::new();
    let good = json!({ "id": "q", "ask": ask() });
    for (call, body, hint) in [
        (
            "push",
            json!({ "id": "q", "ask": ask(), "role": "product" }),
            "role",
        ),
        (
            "push",
            json!({ "id": "q", "ask": ask(), "urgent": true }),
            "urgent",
        ),
        ("push", json!({ "id": "q" }), "send an ask"),
        ("push", json!({ "id": "q", "publish": true }), "version"),
        (
            "push",
            json!({ "id": "q", "version": 1, "publish": true, "ask": ask() }),
            "publish",
        ),
        (
            "push",
            json!({ "id": "q", "ask": "text" }),
            "ask: expected a map",
        ),
        ("settle", json!({ "id": "q", "answer": 1 }), "answerVersion"),
        (
            "push",
            json!({ "id": "q", "version": "2", "ask": {} }),
            "version: expected i64",
        ),
        ("settle", json!({ "id": 1 }), "id: expected a string"),
        ("settle", json!("SECRET"), "send a JSON object"),
        (
            "push",
            json!({ "id": "q", "ask": "SECRET" }),
            "ask: expected a map",
        ),
        (
            "settle",
            json!({ "id": "q", "answerVersion": 1, "role": "product" }),
            "role",
        ),
        (
            "withdraw",
            json!({ "id": "q", "reason": "moot" }),
            "version",
        ),
        ("withdraw", json!({ "id": "q", "version": 1 }), "reason"),
    ] {
        let refused = board.eng.post(call, &body);
        assert_refused(&refused, 400, "malformed", &body.to_string());
        let message = refused.2["message"].as_str().unwrap();
        assert!(message.contains(hint), "{hint}: {message}");
        assert!(!message.contains("SECRET"), "{message}");
    }
    for ty in ["Content-Type: text/plain", "Accept: */*"] {
        let refused = board.eng.send("push", ty, good.to_string());
        assert_refused(&refused, 415, "not_json", ty);
    }
    for (path, code) in [
        ("inbox?since=x", "bad_cursor"),
        ("inbox?sinse=1", "bad_cursor"),
        ("mine?role=product", "bad_query"),
    ] {
        assert_refused(&board.eng.get(path), 400, code, path);
    }
    assert_eq!(board.cursor(), 0);
}

/// Broken after a text, a field twice, and fields without their names.
#[test]
fn a_broken_body_is_refused_without_quoting_it() {
    let board = Served::new();
    let text = json!({ "id": "q", "ask": "SECRET" }).to_string();
    let twice = r#"{"id":"q","answerVersion":1,"answerVersion":2}"#;
    let broken = [
        (
            "settle",
            twice.to_owned(),
            "duplicate field `answerVersion`",
        ),
        (
            "push",
            text.replace('}', r#","ask":{}}"#),
            "twice, see line 1",
        ),
        ("push", text.replace('}', ",}"), "line 1"),
        ("push", text.replace('}', ""), "line 1"),
        (
            "push",
            text.replace('}', r#","ask":{},"ask":1}"#),
            "ask: expected",
        ),
        ("withdraw", r#"["q",1,"moot"]"#.into(), "send a JSON object"),
        ("push", String::new(), "line 1"),
    ];
    for (call, body, hint) in broken {
        let refused = board.eng.send(call, JSON, &body);
        assert_refused(&refused, 400, "malformed", &body);
        let message = refused.2["message"].as_str().unwrap();
        assert!(
            message.contains(hint) && !message.contains("SECRET"),
            "{message}"
        );
    }
    assert_eq!(board.cursor(), 0);
}

#[test]
fn a_query_that_would_be_dropped_unseen_is_refused() {
    let board = Served::new();
    let good = json!({ "id": "q", "ask": ask() });
    let refused = board.eng.post("push?dryRun=true", &good);
    assert_refused(&refused, 400, "bad_query", "push");
    for call in ["settle?x=1", "withdraw?force"] {
        assert_refused(&board.eng.post(call, &json!({})), 400, "bad_query", call);
    }
    assert_eq!(board.cursor(), 0);
    assert_eq!(board.eng.post("push?", &good).0, 200);
    for path in ["mine?id=q&full=1", "mine?id=", "mine?id=%71"] {
        assert_refused(&board.eng.get(path), 400, "bad_query", path);
    }
    for path in ["inbox?x=1", "inbox/peek?x=1", "inbox/peek?since=0&x=1"] {
        assert_refused(&board.eng.get(path), 400, "bad_cursor", path);
    }
}

#[test]
fn a_refusal_stays_short_whatever_was_sent() {
    let board = Served::new();
    let long = "x".repeat(60_000);
    let mut named = ask();
    named[&long] = json!(1);
    let many = with("files", json!(vec![0; 20_000]));
    let labels: Vec<_> = (0..70)
        .map(|_| json!({ "key": "a", "label": "x".repeat(801) }))
        .collect();
    let all_long = with("options", json!(labels));
    for (doc, code) in [
        (named, "invalid"),
        (many, "invalid"),
        (all_long, "too_long"),
    ] {
        let refused = board.eng.push("q", doc);
        assert_refused(&refused, 422, code, "a mistake as long as the ask");
        assert!(refused.2.to_string().len() < 1_500, "{refused:?}");
    }
    let mut body = json!({ "id": "q" });
    body[&long] = json!(1);
    let bodies = [
        (board.eng.post("push", &body), 400, "malformed"),
        (
            board.eng.post("settle", &json!({ "id": long })),
            404,
            "not_found",
        ),
    ];
    for (refused, status, code) in bodies {
        assert_refused(&refused, status, code, "a long name");
        let message = refused.2["message"].as_str().unwrap();
        assert_eq!(message.chars().count(), 1_000);
    }
}

/// A newer client has to hear why a call of its own doesn't work here, not a bare 404.
#[test]
fn a_call_this_board_does_not_have_says_which_board_it_is() {
    let board = Served::new();
    let version = env!("CARGO_PKG_VERSION");
    let replies = [
        board.eng.get("poke"),
        board.eng.get("push"),
        board.eng.get("mine/q"),
        board.eng.post("poke", &json!({})),
        board.eng.post("inbox", &json!({})),
        // More than any call here takes.
        board
            .eng
            .post("upload", &json!("x".repeat(10 * MAX_DOC_BYTES))),
    ];
    for refused in replies {
        assert_refused(&refused, 404, "unknown_call", "a call from the future");
        assert!(refused.2["message"].as_str().unwrap().contains(version));
        for header in ["cache-control: no-store", "x-content-type-options: nosniff"] {
            assert!(refused.1.contains(header), "{}", refused.1);
        }
    }
}

/// The client that lost the reply knows neither the time nor the version the board gave the ask.
#[test]
fn a_push_whose_reply_was_lost_is_sent_again_as_it_was() {
    let board = Served::new();
    let first = board.eng.push("q", ask()).2;
    let before = board.cursor();
    assert_eq!(board.eng.push("q", ask()).2, once_more(first));
    assert_eq!(board.cursor(), before);
    board.answer("q", Some("a"), "");
    let answered = board.eng.push("q", ask());
    assert_eq!(
        (answered.0, &answered.2["state"]),
        (200, &json!("answered"))
    );
    // The time stays with the ask when a correction doesn't name it.
    let created = board.reads_created("q");
    let fixed = with("title", json!("Guest orders, fixed"));
    board
        .eng
        .does("push", json!({ "id": "q", "version": 1, "ask": fixed }));
    assert_eq!(board.reads_created("q"), created);
    board
        .eng
        .does("settle", json!({ "id": "q", "answerVersion": 1 }));
    assert_refused(&board.eng.push("q", fixed), 409, "closed", "once settled");
    board.store(|s| s.delete_now("q").unwrap());
    assert_refused(&board.eng.push("q", ask()), 409, "id_used", "once deleted");
}

#[test]
fn a_long_text_goes_up_with_a_warning_and_a_replaced_ask_comes_back_with_its_later() {
    let board = Served::new();
    assert_eq!(board.eng.push("old", ask()).0, 200);
    board.answer("old", Some("later"), "after Friday");
    let mut newer = with("title", json!("x".repeat(91)));
    newer["replaces"] = json!("old");
    let up = board.eng.push("new", newer.clone()).2;
    assert_eq!(
        up["long"],
        json!([{ "field": "/title", "length": 91, "limit": 90 }])
    );
    assert_eq!(up["replaced"]["id"], "old");
    let later = &up["replaced"]["answer"];
    assert_eq!(
        (&later["kind"], &later["note"]),
        (&json!("later"), &json!("after Friday"))
    );
    assert_eq!(board.eng.push("new", newer).2, once_more(up), "sent again");
}

// ---- drafts ----

#[test]
fn a_draft_is_reviewed_by_another_role_and_goes_up_as_it_was_read() {
    let board = Served::new();
    let mut draft = ask();
    draft["status"] = json!("draft");
    assert_eq!(board.eng.push("q", draft.clone()).2["state"], "draft");
    let read = board.prod.reads("mine?id=q");
    assert_eq!(
        (&read["state"], &read["version"]),
        (&json!("draft"), &json!(1))
    );
    assert_eq!(read["ask"]["question"], "Do we keep them?");
    assert_eq!(board.prod.reads("mine")["asks"], json!([]));

    let publish = |version: i64| json!({ "id": "q", "version": version, "publish": true });
    let by_another = [
        board.prod.post("push", &publish(1)),
        board.prod.push("q", draft.clone()),
        board.prod.post(
            "withdraw",
            &json!({ "id": "q", "version": 1, "reason": "no" }),
        ),
    ];
    for refused in by_another {
        assert_refused(&refused, 403, "wrong_role", "a reviewer only reads");
    }
    assert_refused(
        &board.eng.push("q", ask()),
        409,
        "draft",
        "a push publishes nothing",
    );
    draft["title"] = json!("Another title");
    board
        .eng
        .does("push", json!({ "id": "q", "version": 1, "ask": draft }));
    let moved = board.eng.post("push", &publish(1));
    assert_refused(&moved, 409, "version_moved", "changed after the review");
    assert_eq!(moved.2["version"], 2);
    for again in [false, true] {
        let up = board.eng.does("push", publish(2));
        assert_eq!(up["unchanged"] == true, again, "{up}");
        assert_eq!(
            (&up["state"], &up["version"]),
            (&json!("open"), &json!(2)),
            "again: {again}"
        );
    }
    let refused = board.prod.get("mine?id=q");
    assert_refused(&refused, 403, "wrong_role", "no longer a draft");
    draft["title"] = json!("A third title");
    assert_refused(
        &board.eng.push("q", draft.clone()),
        409,
        "not_draft",
        "back to a draft",
    );

    assert_eq!(board.eng.push("moot", draft).0, 200);
    let gone = json!({ "id": "moot", "version": 1, "reason": "moot" });
    assert_eq!(board.eng.does("withdraw", gone.clone())["state"], "gone");
    assert_refused(&board.eng.post("withdraw", &gone), 404, "not_found", "gone");
}

// ---- settle and withdraw ----

#[test]
fn a_settle_that_comes_too_late_brings_the_new_answer() {
    let board = Served::new();
    assert_eq!(board.eng.push("q", ask()).0, 200);
    let settle = |version: Value, record: &str| {
        let mut body = json!({ "id": "q", "record": record });
        body["answerVersion"] = version;
        board.eng.post("settle", &body)
    };
    assert_refused(&settle(json!(1), "r"), 409, "not_answered", "no answer yet");
    board.answer("q", Some("a"), "");
    board.answer("q", Some("b"), "Changed my mind.");
    for unread in [json!(1), json!(null)] {
        let moved = settle(unread, "r");
        assert_refused(&moved, 409, "answer_moved", "another answer");
        let mut entry = board.eng.reads("inbox")["asks"][0].clone();
        entry.as_object_mut().unwrap().remove("id");
        assert_eq!(moved.2["answer"], entry, "it reads like the inbox");
        assert_eq!(entry["label"], "Remove");
    }
    board.answer("q", Some("later"), "not now");
    let later = settle(json!(2), "r").2["answer"].clone();
    assert_eq!(
        (&later["kind"], &later["note"]),
        (&json!("later"), &json!("not now"))
    );
    assert!(
        later.get("answerVersion").is_none(),
        "nothing to settle: {later}"
    );
    assert_refused(&settle(json!(3), "r"), 409, "not_answered", "later");
    board.answer("q", Some("a"), "");
    assert_refused(&settle(json!(4), " "), 422, "invalid", "an empty record");
    assert_eq!(settle(json!(4), "commit 1f2e").0, 200);
    let again = settle(json!(4), "commit 77aa");
    assert_refused(&again, 409, "already_settled", "a second session");
    assert_eq!(again.2["record"], "commit 1f2e");
    assert!(again.2["at"].is_string(), "{again:?}");
}

#[test]
fn of_two_sessions_that_settle_at_once_one_is_told_to_act() {
    let board = Served::new();
    for round in 0..10 {
        let id = format!("q{round}");
        assert_eq!(board.eng.push(&id, ask()).0, 200);
        board.answer(&id, Some("a"), "");
        let gate = Arc::new(Barrier::new(2));
        let sessions = ["one", "two"].map(|name| {
            let (agent, gate, id) = (board.eng.clone(), Arc::clone(&gate), id.clone());
            std::thread::spawn(move || {
                gate.wait();
                let body = json!({ "id": id, "answerVersion": 1, "record": name });
                agent.post("settle", &body)
            })
        });
        let mut replies = sessions.map(|s| s.join().unwrap());
        replies.sort_by_key(|reply| reply.0);
        let [won, lost] = replies;
        assert_eq!(won.0, 200, "{won:?}");
        assert_refused(&lost, 409, "already_settled", "the slower one");
        assert_eq!(lost.2["record"], won.2["answer"]["record"]);
    }
}

#[test]
fn a_removal_is_acknowledged_and_never_an_answer() {
    let board = Served::new();
    assert_eq!(board.eng.push("q", ask()).0, 200);
    board.answer("q", Some("a"), "");
    board.remove("q");
    let named = json!({ "id": "q", "answerVersion": 1 });
    assert_refused(
        &board.eng.post("settle", &named),
        410,
        "removed",
        "the answer it read",
    );
    let moot = json!({ "id": "q", "version": 2, "reason": "moot" });
    assert_refused(
        &board.eng.post("withdraw", &moot),
        410,
        "removed",
        "a withdrawal",
    );
    let done = board.eng.does("settle", json!({ "id": "q" }));
    assert_eq!(done["state"], "settled");
    assert!(done.get("answer").is_none(), "{done}");
    assert_eq!(board.eng.reads("inbox")["asks"], json!([]));
}

#[test]
fn a_withdrawal_never_loses_an_answer() {
    let board = Served::new();
    for id in ["q", "reopened"] {
        assert_eq!(board.eng.push(id, ask()).0, 200);
        board.answer(id, Some("a"), "");
    }
    let withdraw = |id: &str, version: i64, reason: &str| {
        let body = json!({ "id": id, "version": version, "reason": reason });
        board.eng.post("withdraw", &body)
    };
    let answered = withdraw("q", 1, "moot");
    assert_refused(&answered, 409, "answered", "a decision");
    assert_eq!(
        (
            &answered.2["answer"]["kind"],
            &answered.2["answer"]["answerVersion"]
        ),
        (&json!("choice"), &json!(1))
    );
    board
        .eng
        .does("settle", json!({ "id": "reopened", "answerVersion": 1 }));
    board.reopen("reopened");
    let reopened = withdraw("reopened", 3, "moot");
    assert_refused(&reopened, 409, "answered", "the owner asked for it back");
    assert_eq!(reopened.2["answer"]["kind"], "reopened");

    board.answer("q", Some("later"), "after Friday");
    assert_refused(&withdraw("q", 7, "moot"), 409, "version_moved", "unread");
    assert_refused(&withdraw("q", 1, ""), 422, "invalid", "no reason");
    let taken = withdraw("q", 1, "moot").2;
    assert_eq!(
        (&taken["state"], &taken["answer"]["note"]),
        (&json!("withdrawn"), &json!("after Friday"))
    );
    assert_refused(&withdraw("q", 2, "moot"), 409, "closed", "twice");
}

/// ADR-0021: the owner said it in a chat, and the agent brings it here with what shows that.
#[test]
fn an_answer_from_elsewhere_ends_the_ask_and_a_reopening_tells_the_agent() {
    let board = Served::new();
    assert_eq!(board.eng.push("q", ask()).0, 200);
    let relay = |more: Value| {
        let mut body = json!({ "id": "q", "version": 1, "choice": "a" });
        merge(&mut body, more);
        board.eng.post("relay", &body)
    };
    let before = board.cursor();
    assert_refused(&relay(json!({})), 422, "no_evidence", "no evidence");
    for (more, code) in [
        (json!({ "quote": "" }), "invalid"),
        (json!({ "quote": "yes", "choice": "c" }), "invalid"),
    ] {
        assert_refused(&relay(more.clone()), 422, code, &more.to_string());
    }
    let old = relay(json!({ "quote": "yes", "version": 7 }));
    assert_refused(&old, 409, "version_moved", "another version");
    let sure = relay(json!({ "quote": "yes", "auth": "owner-key" }));
    assert_refused(&sure, 400, "malformed", "it says who it is");
    assert_eq!(board.cursor(), before);

    let link = "https://chat.example/7";
    let (status, _, done) =
        relay(json!({ "quote": "Keep the small ones", "link": link, "record": "docs/12.md" }));
    assert_eq!((status, &done["state"]), (200, &json!("settled")), "{done}");
    let mut want = json!({
        "kind": "choice_with_note", "answerVersion": 1, "choice": "a", "label": "Keep",
        "note": "Keep the small ones", "record": "docs/12.md", "auth": "relayed",
        "via": { "kind": "relayed", "role": "engineering", "link": link },
    });
    want["at"] = done["answer"]["at"].clone();
    assert_eq!(done["answer"], want);
    assert_eq!(board.eng.reads("mine?id=q"), done);
    let again = relay(json!({ "quote": "Keep the small ones" }));
    assert_refused(&again, 409, "already_settled", "its reply was lost");
    assert_eq!(again.2["record"], "docs/12.md");

    assert_eq!(board.eng.push("later", ask()).0, 200);
    board.answer("later", Some("later"), "After Friday");
    let body = json!({ "id": "later", "version": 1, "quote": "Neither" });
    let told = board.eng.does("relay", body)["answer"].clone();
    assert_eq!(told["later"]["note"], "After Friday");
    assert_eq!(board.eng.reads("mine?id=later")["answer"], told);

    let waiting = board.eng.waits(&board.eng.reads("inbox")["cursor"]);
    std::thread::sleep(SETTLED);
    board.reopen("q");
    let woken = waiting.join().unwrap().2["asks"][0].clone();
    assert_eq!(
        (&woken["kind"], &woken["via"]),
        (&json!("reopened"), &want["via"])
    );
    let refused = relay(json!({ "quote": "Keep the small ones", "version": 3 }));
    assert_refused(&refused, 409, "answered", "the owner has asked for it back");
    assert_eq!(refused.2["answer"]["kind"], "reopened");
}

/// As when the owner presses "Later" on the page, but for whose word it is.
#[test]
fn a_later_from_elsewhere_is_in_no_inbox() {
    let board = Served::new();
    assert_eq!(board.eng.push("tomorrow", ask()).0, 200);
    let body = json!({ "id": "tomorrow", "version": 1, "later": true, "quote": "Tomorrow" });
    let mut chosen = body.clone();
    chosen["choice"] = "a".into();
    assert_refused(&board.eng.post("relay", &chosen), 422, "invalid", "both");
    let told = board.eng.does("relay", body);
    let mut want = json!({
        "kind": "later", "choice": "later", "note": "Tomorrow", "auth": "relayed",
        "via": { "kind": "relayed", "role": "engineering" },
    });
    want["at"] = told["answer"]["at"].clone();
    assert_eq!((&told["state"], &told["answer"]), (&json!("later"), &want));
    let inbox = board.eng.reads("inbox");
    assert!(!inbox.to_string().contains("tomorrow"), "{inbox}");
}

#[test]
fn a_role_neither_reads_nor_changes_another_roles_ask() {
    let board = Served::new();
    assert_eq!(
        board.eng.push("q", with("refs", json!({ "topic": "t" }))).0,
        200
    );
    board.answer("q", Some("a"), "secret note");
    let before = board.cursor();
    let tries = [
        board.prod.get("mine?id=q"),
        board.prod.push("q", ask()),
        board
            .prod
            .post("push", &json!({ "id": "q", "version": 1, "ask": ask() })),
        board
            .prod
            .post("push", &json!({ "id": "q", "version": 1, "publish": true })),
        board.prod.push("mine-now", with("replaces", json!("q"))),
        board
            .prod
            .post("settle", &json!({ "id": "q", "answerVersion": 1 })),
        board
            .prod
            .post("settle", &json!({ "id": "q", "answerVersion": 7 })),
        board.prod.post(
            "withdraw",
            &json!({ "id": "q", "version": 1, "reason": "moot" }),
        ),
        board
            .prod
            .post("relay", &json!({ "id": "q", "version": 1, "quote": "yes" })),
    ];
    for refused in tries {
        assert_refused(&refused, 403, "wrong_role", "another role's ask");
        let said = refused.2.to_string();
        assert!(
            !said.contains("secret") && !said.contains("engineering"),
            "{said}"
        );
    }
    assert_eq!(board.prod.reads("inbox")["asks"], json!([]));
    assert_eq!(board.prod.reads("mine")["asks"], json!([]));
    assert_eq!(board.cursor(), before);
}

// ---- waiting ----

/// Only what the owner does to this role's asks: anything else would wake every agent for nothing.
#[test]
fn a_waiting_inbox_wakes_on_the_owner_and_on_nobody_else() {
    let board = Served::new();
    assert_eq!(board.eng.push("q", ask()).0, 200);
    assert_eq!(board.prod.push("theirs", ask()).0, 200);
    let cursor = board.eng.reads("inbox")["cursor"].clone();
    let waiting = board.eng.waits(&cursor);
    board.answer("theirs", Some("a"), "");
    assert_eq!(board.eng.push("another", ask()).0, 200);
    std::thread::sleep(SETTLED);
    assert!(!waiting.is_finished(), "woken by others");
    let t0 = Instant::now();
    board.answer("q", Some("a"), "");
    let woken = waiting.join().unwrap().2;
    assert!(t0.elapsed() < SOON, "slept through the answer");
    assert_eq!(woken["asks"][0]["id"], "q");

    // What came between two calls isn't missed, and neither is a cursor from another board.
    board.remove("another");
    for since in [woken["cursor"].clone(), json!(999)] {
        let t0 = Instant::now();
        let seen = board.eng.waits(&since).join().unwrap().2;
        assert!(t0.elapsed() < SOON, "{since} waited");
        assert_eq!(
            seen["asks"].as_array().unwrap().len(),
            2,
            "all of it: {seen}"
        );
    }
}

/// Were they saved one after the other, a wait would now and then end with the first one alone.
#[test]
fn answers_sent_together_end_a_wait_once_with_all_of_them() {
    let board = Served::new();
    for round in 0..10 {
        let ids = [format!("first-{round}"), format!("second-{round}")];
        for id in &ids {
            assert_eq!(board.eng.push(id, ask()).0, 200);
        }
        let waiting = board.eng.waits(&board.eng.reads("inbox")["cursor"]);
        let asks = board.page("")["asks"].clone();
        let given = asks.as_array().unwrap().iter().filter_map(|ask| {
            let id = ids.iter().find(|id| ask["id"] == **id)?;
            let answer = json!({ "choice": "a", "for": ask["createdAt"], "askVersion": 1 });
            Some((id.clone(), answer))
        });
        let body = json!({ "answers": given.collect::<serde_json::Map<_, _>>() }).to_string();
        let headers = [&*board.owner.header(), JSON, &length(&body)];
        let mut s = open(board.addr, "POST /api/answers", &headers);
        s.write_all(body.as_bytes()).unwrap();
        assert_eq!(reply(s).0, 200);
        let woken = waiting.join().unwrap().2;
        let there = woken["asks"].as_array().unwrap().iter();
        assert_eq!(
            Vec::from_iter(there.map(|ask| &ask["id"])),
            Vec::from_iter(&ids)
        );
        for id in ids {
            let settle = json!({ "id": id, "answerVersion": 1 });
            assert_eq!(board.eng.post("settle", &settle).0, 200);
        }
    }
}

#[test]
fn a_quiet_wait_ends_with_the_same_inbox() {
    let wait = Duration::from_millis(600);
    let board = Served::with(|api| api.poll_wait = wait);
    assert_eq!(board.eng.push("q", ask()).0, 200);
    board.answer("q", Some("a"), "");
    let before = board.eng.reads("inbox");
    let t0 = Instant::now();
    let waiting = board.eng.waits(&before["cursor"]);
    // The traffic of others neither ends the wait nor makes it longer.
    for n in 0..5 {
        assert_eq!(board.prod.push(&format!("p{n}"), ask()).0, 200);
    }
    let after = waiting.join().unwrap().2;
    assert!(
        t0.elapsed() >= wait && t0.elapsed() < SOON,
        "{:?}",
        t0.elapsed()
    );
    assert_eq!(after, before);
}

#[test]
fn a_stop_answers_a_waiting_inbox_at_once() {
    let mut board = Served::new();
    let waiting = board.eng.waits(&json!(0));
    std::thread::sleep(SETTLED);
    let t0 = Instant::now();
    assert_eq!(board.stop(), Stopped::Drained);
    assert!(t0.elapsed() < SOON, "the wait held the stop");
    assert_eq!(waiting.join().unwrap().0, 200);
}

/// By the answer it was waiting for, or by the end of the wait: a revoked token learns neither.
#[test]
fn a_token_revoked_during_a_wait_gets_no_inbox() {
    let calls = ["inbox", "inbox/peek"].into_iter();
    for (call, answered) in calls.flat_map(|call| [(call, true), (call, false)]) {
        let board = Served::with(|api| {
            if !answered {
                api.poll_wait = 2 * SETTLED;
            }
        });
        assert_eq!(board.eng.push("q", ask()).0, 200);
        let waiting = board.eng.waits_for(call, &json!(0));
        std::thread::sleep(SETTLED);
        assert!(!waiting.is_finished(), "it didn't wait");
        let mut access = Access::open(&board.owner.data_dir).unwrap();
        access.revoke(&eng()).unwrap();
        if answered {
            board.answer("q", Some("a"), "secret");
        }
        let ended = waiting.join().unwrap();
        assert_refused(&ended, 401, "no_token", "revoked");
        assert!(!ended.2.to_string().contains("secret"), "{ended:?}");
    }
}

// ---- what the owner's page learns of the agents ----

#[test]
fn the_page_hears_who_listens_until_they_hang_up() {
    let board = Served::new();
    let quiet = board.page("");
    assert_eq!(quiet["listening"], json!({}), "nobody is waited for");
    assert_eq!(board.eng.push("q", ask()).0, 200);
    assert_eq!(board.prod.push("theirs", ask()).0, 200);
    let nobody = json!({ "engineering": "no", "product": "no" });
    let seen = board.page("");
    assert_eq!(seen["listening"], nobody);
    // Reading the inbox isn't waiting for the owner.
    board.eng.reads("inbox");
    assert_eq!(board.heard("engineering"), "no");

    let line = "GET /api/agent/inbox?since=0";
    let [one, two] = [(); 2].map(|()| open(board.addr, line, &[&board.eng.header]));
    let seen = board.next_page(&seen);
    let one_listens = json!({ "engineering": "yes", "product": "no" });
    assert_eq!(seen["listening"], one_listens);
    std::thread::sleep(SETTLED);
    drop(one);
    std::thread::sleep(SETTLED);
    assert_eq!(board.heard("engineering"), "yes", "the second one listens");
    // As when its process is killed: nothing is said, the connection just ends.
    let seen = board.page("");
    drop(two);
    std::thread::sleep(SETTLED);
    assert_eq!(board.page("")["listening"], nobody);
    // It happened between two polls, and the next one doesn't wait.
    assert_eq!(board.next_page(&seen)["listening"], nobody);
}

/// A listener asks again and again. Between two calls it is no less there, and once it stays away an open
/// page hears of it by itself.
#[test]
fn the_page_does_not_flicker_between_two_waits() {
    let board = Served::with(|api| api.poll_wait = SETTLED);
    assert_eq!(board.eng.push("q", ask()).0, 200);
    let cursor = json!(0);
    let mut beside = None;
    for _ in 0..4 {
        assert_eq!(board.eng.waits(&cursor).join().unwrap().0, 200);
        let page = board.page("");
        assert_eq!(page["listening"]["engineering"], "yes");
        let known = beside.replace(page["beside"].clone());
        assert!(known.is_none_or(|known| known == page["beside"]), "a wake");
    }
    let t0 = Instant::now();
    let mut seen = board.page("");
    while seen["listening"]["engineering"] == "yes" {
        assert!(t0.elapsed() < SOON, "still there");
        let query = format!(
            "?since={}&signIns=1&beside={}",
            seen["cursor"], seen["beside"]
        );
        seen = board.page(&query);
    }
    assert_eq!(seen["listening"]["engineering"], "no");
}

#[test]
fn an_answer_is_shown_as_fetched_once_an_inbox_held_it() {
    let board = Served::new();
    for id in ["q", "later"] {
        assert_eq!(board.eng.push(id, ask()).0, 200);
    }
    let fetched = |page: &Value| page["answers"]["q"]["fetchedAt"].clone();
    let waiting = board.eng.waits(&json!(0));
    std::thread::sleep(SETTLED);
    let seen = board.page("");
    board.answer("q", Some("a"), "");
    assert_eq!(waiting.join().unwrap().2["asks"][0]["id"], "q");
    let first = board.next_page(&seen);
    let at = fetched(&first);
    assert!(at.is_string(), "{first}");
    assert_eq!(first["listening"]["engineering"], "no", "it was woken");
    // It looks once more: that is no news, and the first time counts.
    board.eng.reads("inbox");
    assert_eq!(fetched(&board.page("")), at);
    assert_eq!(board.page("")["beside"], first["beside"]);
    // The owner has changed it: that one nobody has yet.
    board.answer("q", Some("b"), "");
    board.prod.reads("inbox");
    assert_eq!(fetched(&board.page("")), Value::Null);
    board.answer("later", Some("later"), "");
    board.eng.reads("inbox");
    let page = board.page("");
    assert!(fetched(&page).is_string());
    assert_eq!(page["answers"]["later"]["fetchedAt"], Value::Null);
}

/// A client that waits for the owner to finish has given its agent nothing yet, and may never do so.
#[test]
fn a_peek_says_how_much_there_is_and_the_page_calls_no_answer_fetched() {
    let board = Served::new();
    for id in ["q", "gone", "again"] {
        assert_eq!(board.eng.push(id, ask()).0, 200);
    }
    let nothing = json!({ "cursor": 0, "toSettle": 0 });
    assert_eq!(board.eng.reads("inbox/peek"), nothing);
    assert_eq!(board.heard("engineering"), "no", "it asks once and goes");
    let waiting = board.eng.waits_for("inbox/peek", &json!(0));
    std::thread::sleep(SETTLED);
    let before = board.page("");
    assert_eq!(before["listening"]["engineering"], "yes");
    board.answer("q", Some("a"), "Not yours yet.");
    let woken = waiting.join().unwrap().2;
    let cursor = board.eng.reads("inbox/peek")["cursor"].clone();
    assert_eq!(woken, json!({ "cursor": cursor, "toSettle": 1 }));
    let seen = |page: Value| {
        let fetched = page["answers"]["q"]["fetchedAt"].clone();
        (page["listening"]["engineering"].clone(), fetched)
    };
    assert_eq!(seen(board.page("")), (json!("yes"), Value::Null));

    // Killed before the owner has finished.
    let line = format!("GET /api/agent/inbox/peek?since={cursor}");
    let killed = open(board.addr, &line, &[&board.eng.header]);
    std::thread::sleep(SETTLED);
    assert_eq!(seen(board.page("")), (json!("yes"), Value::Null));
    drop(killed);
    std::thread::sleep(SETTLED);
    assert_eq!(seen(board.page("")), (json!("no"), Value::Null));

    // A removal is there to settle, an ask that waits for the owner again isn't.
    board.remove("gone");
    board.answer("again", Some("a"), "");
    let settled = json!({ "id": "again", "answerVersion": 1 });
    board.eng.does("settle", settled);
    board.reopen("again");
    assert_eq!(board.eng.reads("inbox/peek")["toSettle"], 2);
    assert_eq!(
        board.eng.reads("inbox")["asks"].as_array().unwrap().len(),
        3
    );
    assert!(seen(board.page("")).1.is_string());
}

/// It gets nothing, so the owner must not read that it did.
#[test]
fn a_listener_whose_token_was_revoked_fetches_nothing() {
    let board = Served::new();
    assert_eq!(board.eng.push("q", ask()).0, 200);
    let waiting = board.eng.waits(&json!(0));
    std::thread::sleep(SETTLED);
    let mut access = Access::open(&board.owner.data_dir).unwrap();
    access.revoke(&eng()).unwrap();
    board.answer("q", Some("a"), "");
    assert_refused(&waiting.join().unwrap(), 401, "no_token", "revoked");
    let page = board.page("");
    assert_eq!(page["listening"]["engineering"], "no");
    assert_eq!(page["answers"]["q"]["fetchedAt"], Value::Null);
}

#[test]
fn a_board_that_has_just_started_does_not_know_who_listens() {
    let store = Store::open_in_memory().unwrap();
    let patience = Patience {
        after_start: Duration::from_secs(1),
        ..LONG_UP
    };
    let mut board = Served::on(|_| store, |_| {});
    assert_eq!(board.eng.push("q", ask()).0, 200);
    let _ = board.stop();
    let store = board.board.take().unwrap();
    board.board = Board::new(store).with_patience(patience);
    let api = Api {
        door: Door::new(&board.owner.data_dir),
        ..Api::from(&Config::default())
    };
    let app = router(board.board.clone(), HostPolicy::new(&[]), api);
    let server = start(app, board.board.clone(), Limits::from(&Config::default()));
    board.addr = server.addr;
    board.server = Some(server);
    let seen = board.page("");
    assert_eq!(seen["listening"]["engineering"], "unknown");
    assert_eq!(board.next_page(&seen)["listening"]["engineering"], "no");
}

/// Deleting gives an agent nothing to do: a wait that ended for it would wake the agent for nothing.
#[test]
fn a_deletion_wakes_no_agent_and_a_reopening_does() {
    let board = Served::new();
    for id in ["q", "old"] {
        assert_eq!(board.eng.push(id, ask()).0, 200);
        board.answer(id, Some("a"), "");
        board
            .eng
            .does("settle", json!({ "id": id, "answerVersion": 1 }));
    }
    let cursor = board.eng.reads("inbox")["cursor"].clone();
    let waiting = board.eng.waits(&cursor);
    std::thread::sleep(SETTLED);
    board.store(|s| s.delete_now("old").unwrap());
    std::thread::sleep(SETTLED);
    assert!(!waiting.is_finished(), "woken for nothing");
    let gone = board.eng.get("mine?id=old");
    assert_refused(&gone, 404, "not_found", "a deleted ask");
    board.reopen("q");
    let woken = waiting.join().unwrap().2;
    assert_eq!(woken["asks"][0]["kind"], "reopened");
}

// ---- the body ----

#[test]
fn a_body_too_big_or_too_slow_is_refused_and_the_client_hears_why() {
    let board = Served::with(|api| api.body_timeout = Duration::from_millis(500));
    let huge = with("data", json!({ "x": "y".repeat(4 * MAX_DOC_BYTES) }));
    assert_refused(
        &board.eng.push("q", huge),
        413,
        "too_big",
        "over the body limit",
    );
    let body = json!({ "id": "q", "ask": ask() }).to_string();
    let headers = [&*board.eng.header, JSON, &length(&body)];
    let mut slow = open(board.addr, "POST /api/agent/push", &headers);
    slow.write_all(&body.as_bytes()[..20]).unwrap();
    assert_refused(&reply(slow), 408, "too_slow", "half a body");
    let mut cut = open(board.addr, "POST /api/agent/push", &headers);
    cut.write_all(&body.as_bytes()[..20]).unwrap();
    drop(cut);
    std::thread::sleep(SETTLED);
    assert_eq!(board.cursor(), 0);
    // An ask as big as the store takes fits with what goes around it.
    let spare = MAX_DOC_BYTES - 400;
    let full = with("data", json!({ "x": "y".repeat(spare) }));
    assert_eq!(board.eng.push("q", full).0, 200);
    // And so does one whose client escapes all but ASCII.
    let cyrillic = with("data", json!({ "x": "ф".repeat(30_000) }));
    let body = json!({ "id": "escaped", "ask": cyrillic }).to_string();
    let body = body.replace('ф', "\\u0444");
    assert!(body.len() > 2 * MAX_DOC_BYTES);
    assert_eq!(board.eng.send("push", JSON, &body).0, 200);
}

// ---- files ----

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\xff{}\n";

#[test]
fn a_push_brings_its_files_and_the_ask_names_them_by_their_place() {
    let board = Served::on_disk(|_| {});
    let mut doc = showing(2);
    // The one place where the ask's own words may look like a file.
    doc["files"][0]["name"] = json!("upload:1");
    doc["data"] = json!({ "map": { "base": "upload:0" }, "table": ["upload:2"], "x": "upload:x" });
    let csv: &[u8] = b"a,b\n1,2\n";
    let files = [
        ("image/png", PNG),
        ("audio/webm; codecs=opus", b"\n\n"),
        ("text/csv", csv),
    ];
    let up = board.eng.push_files("q", doc, &files);
    let want =
        json!({ "id": "q", "version": 1, "state": "open", "long": [], "downloads": ["upload:2"] });
    assert_eq!((up.0, &up.2), (200, &want));

    let ask = board.eng.reads("mine?id=q")["ask"].clone();
    let urls = [
        &ask["files"][0]["url"],
        &ask["files"][1]["url"],
        &ask["data"]["table"][0],
    ];
    assert_eq!(ask["data"]["map"]["base"], *urls[0]);
    assert_eq!(
        (&ask["files"][0]["name"], &ask["data"]["x"]),
        (&json!("upload:1"), &json!("upload:x"))
    );
    let types = ["image/png", "audio/webm", "application/octet-stream"];
    for ((url, ty), (_, bytes)) in urls.into_iter().zip(types).zip(files) {
        let (head, got) = board.eng.fetch("q", url.as_str().unwrap());
        assert_eq!(got, bytes, "{ty}");
        assert!(head.contains(&format!("content-type: {ty}")), "{head}");
    }
    // Without files the form is only another way to send the JSON.
    assert_eq!(board.eng.push_files("plain", showing(0), &[]).0, 200);
}

/// What every refused push has to leave behind.
fn assert_nothing_stored(board: &Served, case: &str) {
    let left = board.store(|s| (s.blobs().unwrap().len(), s.cursor().unwrap()));
    assert_eq!(left, (0, 0), "{case}");
    assert!(board.disk().is_empty(), "{case}: {:?}", board.disk());
}

/// Each push with its refusal and what the message says.
fn bad_pushes() -> Vec<(Value, Vec<File<'static>>, u16, &'static str, &'static str)> {
    let push = |ask: Value| json!({ "id": "q", "ask": ask });
    let one = || vec![("image/png", PNG)];
    let mut twice = showing(1);
    twice["data"] = json!({ "map": "upload:1" });
    let mut unnamed = showing(1);
    // Only a whole value names a file, and only where files are named.
    unnamed["context"] = json!(["upload:1"]);
    unnamed["data"] = json!({ "text": "see upload:1", "upload:1": 1 });
    vec![
        (push(showing(8)), one(), 422, "unknown_file", "/files/1/url"),
        (push(twice), one(), 422, "unknown_file", "/data"),
        (
            push(unnamed),
            [one(), one()].concat(),
            422,
            "invalid",
            "upload:1",
        ),
        (push(ask()), one(), 422, "invalid", "upload:0"),
        (
            push(showing(2)),
            vec![("image/png", PNG), ("image/png", b"")],
            400,
            "malformed",
            "file 1 is empty",
        ),
        (
            push(showing(1)),
            vec![("image/png", b"x"); 101],
            413,
            "uploads_too_big",
            "at most 100",
        ),
        (
            push(showing(1)),
            vec![("image/png", &[0; 4097])],
            413,
            "uploads_too_big",
            "at most 4096",
        ),
        (
            json!({ "id": "q", "ask": showing(1), "role": "product" }),
            one(),
            400,
            "malformed",
            "role",
        ),
        (
            json!({ "id": "q", "version": 1, "publish": true }),
            one(),
            400,
            "malformed",
            "no files",
        ),
        (
            json!({ "id": "q", "version": 1, "ask": showing(1) }),
            one(),
            404,
            "not_found",
            "q",
        ),
        (
            json!({ "id": "Bad Id", "ask": showing(1) }),
            one(),
            422,
            "invalid",
            "an ask id",
        ),
    ]
}

#[test]
fn a_refused_push_leaves_none_of_its_files() {
    let board = Served::on_disk(|api| api.max_push = 4096);
    for (push, files, status, code, hint) in bad_pushes() {
        let refused = board.eng.send("push", FILES, bringing(push, &files));
        assert_refused(&refused, status, code, hint);
        let message = refused.2["message"].as_str().unwrap();
        assert!(message.contains(hint), "{hint}: {message}");
        assert_nothing_stored(&board, hint);
    }
    // As much as it may be.
    let full = board
        .eng
        .push_files("q", showing(1), &[("image/png", &[0; 4096])]);
    assert_eq!(full.0, 200, "{full:?}");
}

/// What is wrong with the body itself, and not with what it says.
#[test]
fn a_body_that_is_not_what_its_first_line_says_is_refused() {
    let board = Served::on_disk(|api| api.max_push = 4096);
    let good = bringing(
        json!({ "id": "q", "ask": showing(1) }),
        &[("image/png", PNG)],
    );
    let short = &good[..good.len() - 1];
    let long = [&good[..], b"x"].concat();
    let line = good.iter().position(|b| *b == b'\n').unwrap();
    let endless = vec![b' '; 4 * MAX_DOC_BYTES + 1];
    let sized = |size: &str| {
        format!(r#"{{"id":"q","ask":{{}},"uploads":[{{"type":"image/png","size":{size}}}]}}"#)
    };
    let [negative, float] = ["-1", "1e9"].map(|size| sized(size).into_bytes());
    let sum = format!(
        r#"{{"id":"q","uploads":[{0},{0}]}}"#,
        r#"{"type":"a/b","size":18446744073709551615}"#
    );
    let bodies: [(&[u8], u16, &str, &str); 9] = [
        (short, 400, "malformed", "of file 0"),
        (&long, 400, "malformed", "after the last file"),
        (&good[..line], 400, "malformed", "after 0 of"),
        (b"", 400, "malformed", "line 1"),
        (b"\n{}", 400, "malformed", "line 1"),
        (&endless, 413, "too_big", "first line"),
        (&negative, 400, "malformed", "uploads: expected u64"),
        (&float, 400, "malformed", "uploads: expected u64"),
        (sum.as_bytes(), 413, "uploads_too_big", "4096"),
    ];
    for (body, status, code, hint) in bodies {
        let refused = board.eng.send("push", FILES, body);
        assert_refused(&refused, status, code, hint);
        let message = refused.2["message"].as_str().unwrap();
        assert!(message.contains(hint), "{hint}: {message}");
    }
    let as_json = board.eng.send("push", JSON, &good[..line]);
    assert_refused(&as_json, 400, "malformed", "files announced in plain JSON");
    assert!(as_json.2["message"]
        .as_str()
        .unwrap()
        .contains("vnd.keelboard.push"));
    assert_refused(
        &board.eng.send("push?x=1", FILES, &good),
        400,
        "bad_query",
        "a query",
    );
    let elsewhere = board.eng.send("settle", FILES, br#"{"id":"q"}"#);
    assert_refused(&elsewhere, 415, "not_json", "only a push brings files");
    assert_nothing_stored(&board, "a bad body");
}

/// The client writes the whole body before it reads: closing on it would reset the connection.
#[test]
fn a_client_that_is_still_sending_hears_the_refusal() {
    let board = Served::with(|api| api.max_push = 8 << 20);
    let big = vec![7; (8 << 20) + 1];
    let refused = board
        .eng
        .push_files("q", showing(1), &[("image/png", &big)]);
    assert_refused(&refused, 413, "uploads_too_big", "a byte too many");
    assert_eq!(refused.2["limit"], 8 << 20);
    // And one that listens hears it before it has sent a single byte of the file.
    let line = bringing(json!({ "id": "q", "ask": 1 }), &[("image/png", &big)]);
    let line = &line[..line.len() - big.len()];
    let early = board
        .eng
        .starts("push", FILES, line.len() + big.len(), line);
    assert_refused(&early_reply(&early), 400, "malformed", "a bad first line");
}

#[test]
fn an_upload_cut_off_in_the_middle_leaves_nothing_and_gives_its_place_back() {
    let board = Served::on_disk(|api| api.body_timeout = Duration::from_millis(600));
    let body = bringing(
        json!({ "id": "q", "ask": showing(1) }),
        &[("image/png", &[7; 9000])],
    );
    let half = || {
        board
            .eng
            .starts("push", FILES, body.len(), &body[..body.len() - 4000])
    };
    // More of them than may be in memory at once.
    for _ in 0..5 {
        drop(half());
    }
    std::thread::sleep(SETTLED);
    assert_nothing_stored(&board, "cut off");
    let slow = [half(), half()];
    std::thread::sleep(Duration::from_millis(100));
    // Waits for a place and gets it once the slow ones have had their time.
    let started = Instant::now();
    assert_eq!(board.eng.send("push", FILES, &body).0, 200);
    assert!(
        started.elapsed() > Duration::from_millis(300),
        "it didn't wait"
    );
    for slow in slow {
        assert_refused(&reply(slow), 408, "too_slow", "half a file");
    }
}

#[test]
fn a_push_that_finds_no_place_in_time_is_told_to_try_again() {
    let board = Served::with(|api| api.body_timeout = Duration::from_millis(600));
    let body = bringing(
        json!({ "id": "q", "ask": showing(1) }),
        &[("image/png", &[7; 9000])],
    );
    let half = || board.eng.starts("push", FILES, body.len(), &body[..5000]);
    // Two hold the places, and two more take them after that.
    let slow = [(); 4].map(|()| {
        let slow = half();
        std::thread::sleep(Duration::from_millis(50));
        slow
    });
    assert_refused(
        &board.eng.send("push", FILES, &body),
        503,
        "busy",
        "no place",
    );
    // Everything else goes on.
    assert_eq!(board.eng.push("plain", ask()).0, 200);
    drop(slow);
    std::thread::sleep(SETTLED);
    assert_eq!(board.eng.send("push", FILES, &body).0, 200);
}

#[test]
fn a_push_with_files_sent_again_stores_no_second_copy() {
    let board = Served::on_disk(|_| {});
    let files: [File; 2] = [("image/png", PNG), ("text/csv", b"a,b")];
    let first = board.eng.push_files("q", showing(2), &files).2;
    let stored = board.store(|s| s.blobs().unwrap());
    let before = board.cursor();
    let again = board.eng.push_files("q", showing(2), &files).2;
    assert_eq!(again, once_more(first));
    let other: [File; 3] = [
        ("image/png", b"PNG"),
        ("image/gif", PNG),
        ("text/csv", b"a;b"),
    ];
    for (n, changed) in [(0, other[0]), (0, other[1]), (1, other[2])] {
        let mut files = files;
        files[n] = changed;
        let refused = board.eng.push_files("q", showing(2), &files);
        assert_refused(&refused, 409, "version_required", "another file");
    }
    assert_eq!(board.cursor(), before);
    assert_eq!(board.store(|s| s.blobs().unwrap()), stored);
    assert_eq!(board.disk().len(), 2);
    // As a correction it is a new file, and what the ask no longer names stays for now.
    let fixed = json!({ "id": "q", "version": 1, "ask": showing(2) });
    let fixed = board
        .eng
        .send("push", FILES, bringing(fixed, &[other[0], files[1]]));
    assert_eq!(fixed.2["version"], 2, "{fixed:?}");
    assert_eq!(board.store(|s| s.blobs().unwrap().len()), 4);
}

#[test]
fn of_two_identical_pushes_at_once_one_is_stored() {
    let board = Served::on_disk(|_| {});
    let big = vec![7; 1 << 20];
    let both = Arc::new(Barrier::new(2));
    let pushes = [(); 2].map(|()| {
        let (agent, both, big) = (board.eng.clone(), Arc::clone(&both), big.clone());
        std::thread::spawn(move || {
            both.wait();
            agent.push_files("q", showing(1), &[("image/png", &big)])
        })
    });
    let [mut one, mut other] = pushes.map(|push| push.join().unwrap());
    let is_same = |reply: &mut Value| reply.as_object_mut().unwrap().remove("unchanged").is_some();
    assert!(
        is_same(&mut one.2) != is_same(&mut other.2),
        "one was the second"
    );
    assert_eq!((one.0, &one.2), (200, &other.2));
    let left = board.store(|s| (s.blobs().unwrap().len(), s.cursor().unwrap()));
    assert_eq!(left, (1, 1));
    assert_eq!(board.disk().len(), 1);
}

#[test]
fn a_reviewer_opens_the_files_of_the_draft_it_reads_and_no_others() {
    let board = Served::new();
    let url =
        |id: &str| board.eng.reads(&format!("mine?id={id}"))["ask"]["files"][0]["url"].clone();
    let mut draft = showing(1);
    draft["status"] = json!("draft");
    let svg: &[u8] = b"<svg onload='alert(1)'/>";
    assert_eq!(
        board
            .eng
            .push_files("draft", draft, &[("image/svg+xml", svg)])
            .0,
        200
    );
    assert_eq!(
        board
            .eng
            .push_files("open", showing(1), &[("image/png", PNG)])
            .0,
        200
    );
    let (in_draft, in_open) = (url("draft"), url("open"));
    let [in_draft, in_open] = [&in_draft, &in_open].map(|url| url.as_str().unwrap());

    let (head, bytes) = board.prod.fetch("draft", in_draft);
    assert_eq!(bytes, svg);
    for line in [
        "http/1.1 200",
        "content-type: application/octet-stream",
        "content-disposition: attachment",
        "x-content-type-options: nosniff",
        "content-security-policy: default-src 'none'; sandbox",
        "cache-control: no-store",
    ] {
        assert!(head.contains(line), "{line} missing from {head}");
    }
    let file = |url: &str| url.replace("/_blob/", "");
    let get =
        |who: &Agent, id: &str, url: &str| who.get(&format!("mine?id={id}&file={}", file(url)));
    let of_another = get(&board.prod, "open", in_open);
    assert_refused(&of_another, 403, "wrong_role", "another role's ask");
    // Its draft is no way to the files of its other asks, and the reply doesn't say that they exist.
    let through_draft = get(&board.prod, "draft", in_open);
    assert_refused(&through_draft, 404, "not_found", "a file of another ask");
    let never = get(&board.prod, "draft", &format!("/_blob/{}", "0".repeat(32)));
    assert_eq!(through_draft.2, never.2);
    assert_eq!(board.eng.fetch("open", in_open).1, PNG);
    for query in [
        "mine?id=draft&file=",
        "mine?id=draft&file=../board.db",
        "mine?file=0&id=draft",
    ] {
        assert_refused(&board.prod.get(query), 400, "bad_query", query);
    }
    board.eng.does(
        "push",
        json!({ "id": "draft", "version": 1, "publish": true }),
    );
    let published = get(&board.prod, "draft", in_draft);
    assert_refused(&published, 403, "wrong_role", "no longer a draft");
}

/// The bytes are written ahead of the push, into a directory that isn't there for once.
#[test]
fn files_that_cannot_be_written_refuse_the_push_and_give_its_place_back() {
    let board = Served::on_disk(|api| api.body_timeout = Duration::from_millis(600));
    let files = board.owner.data_dir.join("blobs");
    std::fs::remove_dir(&files).unwrap();
    // More of them than may be in memory at once.
    for _ in 0..3 {
        let refused = board.eng.push_files("q", showing(1), &[("image/png", PNG)]);
        assert_refused(&refused, 500, "internal", "no directory");
        assert!(!refused.2.to_string().contains("os error"), "{refused:?}");
    }
    std::fs::create_dir(&files).unwrap();
    assert_nothing_stored(&board, "no directory");
    assert_eq!(
        board
            .eng
            .push_files("q", showing(1), &[("image/png", PNG)])
            .0,
        200
    );
}

#[test]
fn files_the_quota_has_no_room_for_are_refused_together() {
    let small = |dir: &Path| Store::open(dir.join("board.db")).unwrap();
    let board = Served::on(|dir| small(dir).with_blob_quota(100), |_| {});
    let two: [File; 2] = [("image/png", &[1; 60]), ("image/png", &[2; 60])];
    let refused = board.eng.push_files("q", showing(2), &two);
    assert_refused(&refused, 507, "quota_full", "120 of 100 bytes");
    assert_nothing_stored(&board, "quota");
    assert_eq!(board.eng.push_files("q", showing(1), &two[..1]).0, 200);
}

// ---- the templates of the board (ADR-0017) ----

fn seats(title: &str) -> String {
    template_file(
        title,
        &json!({ "rows": [{ "name": "Row 1", "note?": "Aisle" }] }),
    )
}

#[test]
fn a_template_that_the_owner_has_accepted_is_there_for_every_role_of_the_project() {
    let board = Served::new();
    let (eng, prod) = (&board.eng, &board.prod);
    let names = |list: &Value| -> Vec<String> {
        let all = list["templates"].as_array().unwrap().iter();
        all.map(|one| format!("{} {}", one["name"].as_str().unwrap(), one["version"]))
            .collect()
    };
    assert_eq!(
        names(&eng.reads("template")),
        ["compare 0", "gallery 0", "table 0"]
    );
    let saved = eng.does(
        "template",
        json!({ "name": "seats", "html": seats("Seats") }),
    );
    let proposed = |ask: &str, version: i64| json!({ "name": "seats", "version": version, "state": "proposed", "ask": ask });
    assert_eq!(saved, proposed("template-seats-1", 1));
    assert_eq!(names(&prod.reads("template")).len(), 3);
    let early = prod.push("early", with("template", json!("seats")));
    assert_refused(&early, 422, "unknown_template", "no yes yet");
    let known = early.2["message"].as_str().unwrap();
    assert!(
        known.ends_with("compare, gallery, table, or send the ask without template and data"),
        "{known}"
    );
    board.accepts(&saved["ask"]);
    // Another session, of another role, finds all it needs.
    let list = prod.reads("template");
    let seats_entry = json!({
        "name": "seats", "version": 1, "about": "Seats", "interface": 1,
        "example": { "rows": [{ "name": "Row 1", "note?": "Aisle" }] }
    });
    assert_eq!(list["templates"][3], seats_entry);
    assert_eq!(list["templates"][0]["ours"], true);

    let other = json!({ "name": "seats", "html": seats("Other"), "version": 1 });
    assert_eq!(
        prod.does("template", other.clone()),
        proposed("template-seats-2", 2)
    );
    assert_eq!(prod.reads("template")["templates"][3]["version"], 1);
    board.accepts(&json!("template-seats-2"));
    let done =
        |version: i64, state: &str| json!({ "name": "seats", "version": version, "state": state });
    assert_eq!(prod.does("template", other), done(2, "in use"));
    let gone = json!({ "name": "seats", "version": 2 });
    let removed = eng.does("template/remove", gone.clone());
    assert_eq!(removed, proposed("template-seats-out", 2));
    assert_eq!(names(&eng.reads("template")).len(), 4);
    board.accepts(&removed["ask"]);
    assert_eq!(eng.does("template/remove", gone), done(2, "removed"));
    assert_eq!(
        names(&eng.reads("template")),
        ["compare 0", "gallery 0", "table 0"]
    );
}

/// What the page sends counts, and nothing else: no call of an agent, and no answer without the page's sign.
#[test]
fn no_call_but_the_pages_own_says_yes_to_a_template() {
    let board = Served::new();
    let eng = &board.eng;
    eng.does(
        "template",
        json!({ "name": "seats", "html": seats("Seats") }),
    );
    let quoted = json!({ "id": "template-seats-1", "version": 1, "choice": "a", "quote": "Yes." });
    assert_refused(&eng.post("relay", &quoted), 403, "only_on_page", "relayed");
    let owner = [&*board.owner.header(), JSON];
    let created = eng.reads("mine?id=template-seats-1")["ask"]["createdAt"].clone();
    let yes = json!({ "choice": "a", "for": created, "askVersion": 1 }).to_string();
    let answers = |more: &[&str]| {
        let line = "POST /api/asks/template-seats-1/answer";
        let mut s = open(board.addr, line, &[&owner, more, &[&length(&yes)]].concat());
        s.write_all(yes.as_bytes()).unwrap();
        reply(s)
    };
    let all = json!({ "answers": { "template-seats-1": { "choice": "a", "for": created, "askVersion": 1 } } }).to_string();
    let mut s = open(
        board.addr,
        "POST /api/answers",
        &[&owner[..], &[&length(&all)]].concat(),
    );
    s.write_all(all.as_bytes()).unwrap();
    assert_eq!(
        reply(s).2["refused"]["template-seats-1"]["code"],
        "only_on_page"
    );
    for direct in [&[][..], &["Origin: http://127.0.0.1:8080"]] {
        assert_refused(
            &answers(direct),
            403,
            "only_on_page",
            "without the page's sign",
        );
    }
    let count = || eng.reads("template")["templates"].as_array().unwrap().len();
    assert_eq!(count(), 3);
    assert_eq!(answers(&["Keelboard-Page: 1"]).0, 200);
    assert_eq!(count(), 4);
}

#[test]
fn what_is_told_of_an_ask_names_the_version_of_its_template() {
    let board = Served::new();
    let prod = &board.prod;
    let save = |title: &str, version: Value| {
        let call = json!({ "name": "seats", "html": seats(title), "version": version });
        let saved = board.eng.does("template", call);
        board.accepts(&saved["ask"]);
        saved["version"].clone()
    };
    save("Seats", Value::Null);
    let mut doc = with("template", json!("seats"));
    doc["data"] = json!({ "rows": [{}] });
    let pushed = |doc: &Value, version: Value| {
        prod.does("push", json!({ "id": "q", "ask": doc, "version": version }))
    };
    let up = pushed(&doc, Value::Null);
    let at = |version: i64| json!({ "name": "seats", "version": version });
    assert_eq!(
        (&up["template"], &up["dataLacks"]),
        (&at(1), &json!(["rows[].name"]))
    );
    assert_eq!(save("Other", json!(1)), 2);
    // It is still version 1 that the owner sees, and that an agent can read.
    let whole = prod.reads("mine?id=q");
    assert_eq!(whole["template"], at(1));
    assert_eq!(whole["ask"].get("templateVersion"), None);
    let old = prod.reads("template?name=seats&version=1");
    assert!(old["html"]
        .as_str()
        .unwrap()
        .contains("<title>Seats</title><meta name="));

    // What the page sends has only the name.
    let made = json!({
        "choice": "a", "for": whole["ask"]["createdAt"], "askVersion": 1, "words": "Row 1.",
        "template": { "name": "seats" }
    });
    assert_eq!(board.owner_posts("answer", &made), 200);
    assert_eq!(prod.reads("inbox")["asks"][0]["template"], at(1));
    let problem = json!({
        "for": whole["ask"]["createdAt"], "askVersion": 1,
        "problem": { "what": "x is not a function", "when": "in use" }
    });
    assert_eq!(board.owner_posts("problem", &problem), 204);
    assert_eq!(
        prod.reads("inbox")["asks"][0]["problems"]["template"],
        at(1)
    );
    // The ask as it was read takes the mended template.
    let renewed = pushed(&whole["ask"], json!(1));
    assert_eq!(
        (&renewed["version"], &renewed["template"]),
        (&json!(2), &at(2))
    );
}

#[test]
fn a_refused_template_says_what_to_do_next() {
    let board = Served::new();
    let eng = &board.eng;
    let save = |name: &str, html: &str, version: Option<i64>| {
        let call = json!({ "name": name, "html": html, "version": version });
        eng.post("template", &call)
    };
    let saved = save("seats", &seats("A"), None);
    board.accepts(&saved.2["ask"]);
    let other = seats("B");
    let newer = other.replace(
        "</title>",
        "</title><meta name=\"keelboard\" content=\"2\">",
    );
    let control = "\u{1}".repeat(700_000);
    let large = " ".repeat((1 << 20) + 1);
    for (name, html, version, status, code) in [
        ("seats", &other, None, 409, "version_required 1"),
        ("seats", &other, Some(4), 409, "version_moved 1"),
        ("table", &other, None, 409, "version_required 0"),
        ("saets", &other, Some(1), 404, "not_found"),
        ("Seats", &other, None, 422, "invalid"),
        ("x", &"<p>x</p>".into(), None, 422, "invalid"),
        ("x", &newer, None, 422, "newer_interface"),
        // Its JSON is over what a call may bring, or only the template is over its limit.
        ("x", &control, None, 413, "too_big"),
        ("x", &large, None, 413, "too_big"),
    ] {
        let reply = save(name, html, version);
        let (code, current) = code.split_once(' ').unwrap_or((code, "null"));
        assert_refused(&reply, status, code, name);
        assert_eq!(reply.2["version"].to_string(), current, "{reply:?}");
    }
}

#[test]
fn a_call_for_a_template_that_is_not_there_or_not_whole_is_refused() {
    let board = Served::new();
    let eng = &board.eng;
    let saved = eng.does("template", json!({ "name": "seats", "html": seats("A") }));
    board.accepts(&saved["ask"]);
    for (path, status, code) in [
        ("template?name=saets", 404, "not_found"),
        ("template?name=seats&version=3", 404, "not_found"),
        ("template?version=3", 400, "bad_query"),
        ("template?name=seats&version=x", 400, "bad_query"),
        ("template/remove", 404, "unknown_call"),
    ] {
        assert_refused(&eng.get(path), status, code, path);
    }
    for (body, status, code) in [
        (
            json!({ "name": "seats", "version": 2 }),
            409,
            "version_moved",
        ),
        (json!({ "name": "saets", "version": 1 }), 404, "not_found"),
        (json!({ "name": "table", "version": 0 }), 422, "invalid"),
        (json!({ "name": "seats" }), 400, "malformed"),
    ] {
        let refused = eng.post("template/remove", &body);
        assert_refused(&refused, status, code, &body.to_string());
    }
    let new = eng.push("q", with("template", json!("seat")));
    assert_refused(&new, 422, "unknown_template", "a name nobody saved");
    let known = new.2["message"].as_str().unwrap();
    assert!(known.contains("compare, gallery, seats, table"), "{known}");
}

/// A list has every template, and nobody pays for more of one than its example.
#[test]
fn a_list_announces_an_example_that_is_too_large_for_it() {
    let board = Served::new();
    let example = json!({ "text": "я".repeat(1100) });
    let html = template_file(&"Long ".repeat(100), &example);
    let call = json!({ "name": "long", "html": html });
    board.accepts(&board.eng.does("template", call)["ask"]);
    let entry = &board.eng.reads("template")["templates"][3];
    assert_eq!(entry["about"].as_str().unwrap().chars().count(), 301);
    assert_eq!(
        (entry.get("example"), &entry["exampleBytes"]),
        (None, &json!(2211))
    );
    assert_eq!(entry.get("ours"), None);
}

/// A template takes more room than any other call, so nobody unknown can have it read.
#[test]
fn a_template_is_read_only_for_a_known_role() {
    let board = Served::new();
    let html = " ".repeat(3 << 20);
    let body = json!({ "name": "x", "html": html }).to_string();
    let stranger = Agent {
        header: bearer(&format!("kbr_{}", "0".repeat(64))),
        ..board.eng.clone()
    };
    // Only the start is sent, and the reply doesn't wait for the rest.
    let sent = stranger.starts("template", JSON, body.len(), &body[..100]);
    assert_refused(&early_reply(&sent), 401, "no_token", "a stranger");
    drop(sent);
    assert_refused(
        &stranger.send("template", JSON, &body),
        401,
        "no_token",
        "the whole of it",
    );
    // One whose token ends while the file comes in.
    let mut slow = board.eng.starts("template", JSON, body.len(), &body[..100]);
    std::thread::sleep(SETTLED);
    let mut access = Access::open(&board.owner.data_dir).unwrap();
    access.revoke(&eng()).unwrap();
    slow.write_all(&body.as_bytes()[100..]).unwrap();
    assert_refused(&reply(slow), 401, "no_token", "a token that has ended");
    for path in ["template", "template?name=table"] {
        assert_refused(&stranger.get(path), 401, "no_token", path);
    }
    let foreign = [&*board.prod.header, "Sec-Fetch-Site: same-site"];
    let foreign = reply(open(board.addr, "GET /api/agent/template", &foreign));
    assert_refused(&foreign, 403, "foreign", "a page on another port");
}
