//! The owner's page: how it is served, and in a real browser what it does (`tests/page/check.mjs`).

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::process::{ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread::Builder;
use std::time::Duration;

use keelboard::http::{router, Board, HostPolicy};
use keelboard::listening::Patience;
use keelboard::{
    Access, Api, Asker, Backups, Config, Door, Language, Limits, ProjectKey, Relayed, Role, Store,
    Templates,
};
use serde_json::{json, Map, Value};

#[path = "common/lost.rs"]
mod lost;
use lost::without_file;
#[path = "common/owner.rs"]
mod owner;
use owner::Owner;
#[path = "common/serving.rs"]
mod serving;
use serving::{start, start_at, stop, Running, WAIT};
#[path = "common/temp.rs"]
mod temp;
use temp::temp_dir;

/// `HTTPS_NAME` in `tests/page/https.mjs`: the board behind an address of its own.
const HTTPS_NAME: &str = "board.test";

fn role() -> Role {
    Role::new("engineering").unwrap()
}

/// Whose ask this is: only that role of its project, which stands in the id, may correct, settle or withdraw it.
fn role_in(id: &str, ask: &Value) -> Role {
    let name = ask["role"].as_str();
    let role = name.map_or_else(role, |name| Role::new(name).unwrap());
    role.of(id.split_once(':').map(|(project, _)| key(project)))
}

fn key(project: &str) -> ProjectKey {
    ProjectKey::new(project).unwrap()
}

/// The board the browser looks at. The script steers it with one JSON line per step.
struct Bench {
    board: Board,
    server: Option<Running>,
    addr: SocketAddr,
    /// Serves the home door in place of the outside one: `alone`, or `beside` that one.
    home: Option<String>,
    outside: Option<Running>,
    project_name: Option<String>,
    owner: Owner,
    patience: Patience,
    /// The shortest one that a setting takes is too long for a test.
    auto_send: Duration,
    ref_links: BTreeMap<String, String>,
    language: Language,
}

/// So long after its start that the board knows whether somebody listens.
const LONG_UP: Patience = Patience {
    between_waits: Duration::from_secs(10),
    after_start: Duration::ZERO,
};

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.owner.data_dir);
    }
}

impl Bench {
    fn new() -> Self {
        let board = Board::new(Store::open_in_memory().unwrap());
        let mut bench = Bench {
            board: board.with_patience(LONG_UP),
            patience: LONG_UP,
            server: None,
            addr: "127.0.0.1:0".parse().unwrap(),
            home: None,
            outside: None,
            project_name: None,
            owner: Owner::of(&temp_dir()),
            auto_send: Config::default().auto_send,
            ref_links: BTreeMap::new(),
            language: Language::default(),
        };
        bench.start();
        bench
    }

    fn start(&mut self) {
        let outside = Door::new(&self.owner.data_dir);
        let door = match self.home.as_deref() {
            None => outside,
            Some(how) => {
                let beside = how == "beside";
                self.outside = beside.then(|| self.serve("127.0.0.1:0".parse().unwrap(), outside));
                Door::home(&self.owner.data_dir, beside)
            }
        };
        let server = self.serve(self.addr, door);
        self.addr = server.addr;
        self.server = Some(server);
    }

    fn serve(&self, addr: SocketAddr, door: Door) -> Running {
        let api = Api {
            project_name: self.project_name.clone(),
            door,
            auto_send: self.auto_send,
            ref_links: self.ref_links.clone(),
            language: self.language,
            ..Api::from(&Config::default())
        };
        let policy = HostPolicy::new(&[HTTPS_NAME.into()]);
        let app = router(self.board.clone(), policy, api);
        let limits = Limits::from(&Config::default());
        start_at(addr, app, self.board.clone(), limits)
    }

    /// Stops the server and keeps the store, as a restarted process finds it.
    fn stop(&mut self) {
        if let Some(server) = self.server.take() {
            stop(server);
            self.outside.take().map(stop);
            let store = self.board.take().unwrap();
            self.hold(store);
        }
    }

    fn hold(&mut self, store: Store) {
        self.board = Board::new(store).with_patience(self.patience);
    }

    /// Templates of an agent's own, by name, each as its file.
    fn know_templates(&mut self, files: Option<&Map<String, Value>>) {
        let templates = files.into_iter().flatten();
        let templates = templates.fold(Templates::default(), |known, (name, html)| {
            known.with(name, html.as_str().unwrap()).unwrap()
        });
        let store = self.board.take().unwrap();
        self.hold(store.with_templates(templates));
    }

    fn lose(&mut self, url: &str) {
        self.stop();
        let store = self.board.take().unwrap();
        self.hold(without_file(store, url));
        self.start();
    }

    /// The same asks in the data directory, where a backup finds them.
    fn move_to_disk(&mut self) {
        self.stop();
        let old = self.board.take().unwrap();
        let mut store = Store::open(self.owner.data_dir.join("board.db")).unwrap();
        for ask in old.list(None, None).unwrap() {
            store.push(&role(), &ask.id, ask.doc, None).unwrap();
        }
        self.hold(store);
        self.start();
    }

    /// One round of a server that was just started, with the folder as `state` says.
    fn back_up(&self, step: &Value) {
        let state = step["folder"].as_str().unwrap();
        let folder = self.owner.data_dir.join("folder");
        if step["damaged"] == true {
            damage_newest(&folder);
        }
        if state != "missing" {
            let _ = std::fs::create_dir(&folder);
            set_read_only(&folder, state == "read-only");
        }
        let mut backups = Backups::new(&Config {
            data_dir: self.owner.data_dir.clone(),
            backup_dir: Some(folder),
            ..Config::default()
        });
        let round = backups.round();
        let health = backups.health(&round, false);
        self.board.set_backups(health.unwrap());
    }

    /// The last code made, as after its five minutes.
    fn make_code_late(&self) {
        let file = self.owner.data_dir.join("access.db");
        let raw = rusqlite::Connection::open(file).unwrap();
        raw.execute("update device_code set expires_at = '2026-12-01'", [])
            .unwrap();
    }

    fn store<T: Send + 'static>(&self, f: impl FnOnce(&mut Store) -> T + Send + 'static) -> T {
        let rt = tokio::runtime::Builder::new_current_thread().build();
        rt.unwrap().block_on(self.board.call_once(f)).unwrap()
    }

    fn act(&mut self, step: &Value) -> Value {
        match step["do"].as_str().unwrap() {
            "fresh" => {
                self.stop();
                *self = Bench::new();
                self.stop();
                self.project_name = step["name"].as_str().map(Into::into);
                self.home = step["home"].as_str().map(Into::into);
                self.know_templates(step["templates"].as_object());
                self.ref_links =
                    serde_json::from_value(step["refLinks"].clone()).unwrap_or_default();
                if let Some(code) = step["language"].as_str() {
                    self.language = Language::from_code(code).unwrap();
                }
                if let Some(secs) = step["autoSend"].as_u64() {
                    self.auto_send = Duration::from_secs(secs);
                }
                if let Some(name) = self.project_name.clone() {
                    self.store(move |s| s.meet_own(&name)).unwrap();
                }
                self.start();
                json!(format!("http://{}", self.addr))
            }
            // What a browser that signed in before has kept.
            "signed-in" => json!(self.owner.sign_in),
            "address" => json!(format!("http://{}", self.addr)),
            "outside" => json!(format!("http://{}", self.outside.as_ref().unwrap().addr)),
            "key" => json!(self.owner.key.reveal()),
            // As `owner-key` does it; with no key, as on a board from before there were any.
            "new-key" => {
                self.owner = Owner::of(&self.owner.data_dir);
                Value::Null
            }
            "no-key" => {
                std::fs::remove_file(self.owner.data_dir.join("access.db")).unwrap();
                Value::Null
            }
            "expire" => {
                let access = Access::open(&self.owner.data_dir);
                access.unwrap().sign_out_everywhere().unwrap();
                Value::Null
            }
            "on-disk" => json!(self.move_to_disk()),
            "back-up" => json!(self.back_up(step)),
            "code-late" => json!(self.make_code_late()),
            "stop" => json!(self.stop()),
            "start" => {
                if let Ok(links) = serde_json::from_value(step["refLinks"].clone()) {
                    self.ref_links = links;
                }
                self.start();
                Value::Null
            }
            "blob" => {
                let bytes: Vec<u8> = serde_json::from_value(step["bytes"].clone()).unwrap();
                let ty = step["type"].as_str().unwrap().to_owned();
                json!(self.store(move |s| s.put_blob(&bytes, &ty).unwrap().id.url()))
            }
            "lose" => {
                self.lose(step["url"].as_str().unwrap());
                Value::Null
            }
            // Another board at the same address, as after a restore.
            "replace" => {
                self.stop();
                self.hold(Store::open_in_memory().unwrap());
                self.start();
                Value::Null
            }
            // The token of an agent, which then calls by itself.
            "agent" => {
                let mut access = Access::open(&self.owner.data_dir).unwrap();
                let role = Role::new(step["role"].as_str().unwrap()).unwrap();
                json!(access.new_role_token(&role).unwrap().reveal())
            }
            "just-started" => {
                self.stop();
                self.patience = Patience::default();
                let store = self.board.take().unwrap();
                self.hold(store);
                Value::Null
            }
            _ => self.act_on_ask(step),
        }
    }

    /// What an agent, or the owner from elsewhere, does with the ask `id`.
    fn act_on_ask(&self, step: &Value) -> Value {
        let id = step["id"].as_str().unwrap().to_owned();
        match step["do"].as_str().unwrap() {
            "push" => {
                let ask = step["ask"].clone();
                let from = serde_json::from_value(step["from"].clone()).unwrap_or_default();
                self.store(move |s| {
                    let version = s.ask(&id).unwrap().map(|a| a.version);
                    let role = role_in(&id, &ask);
                    s.push(Asker { role, from }, &id, ask, version).unwrap();
                });
                Value::Null
            }
            // A project says its name. Its key is in the place of an id.
            "project" => {
                let name = step["name"].as_str().unwrap().to_owned();
                let links = serde_json::from_value(step["refLinks"].clone()).unwrap_or_default();
                let role = role().of(Some(key(&id)));
                self.store(move |s| s.name_project(&role, &name, &links).unwrap());
                Value::Null
            }
            "settle" => {
                let record = step["record"].as_str().map(str::to_owned);
                self.store(move |s| {
                    // None on a removed ask: its agent has seen the removal.
                    let answer = s.answer(&id).unwrap().map(|a| a.version);
                    let role = role_in(&id, &s.ask(&id).unwrap().unwrap().doc);
                    s.settle(&role, &id, answer, record.as_deref()).unwrap();
                });
                Value::Null
            }
            "relay" => {
                let given = &step["given"];
                let text = |name: &str| given[name].as_str().map(str::to_owned);
                let [choice, quote, link, record] = ["choice", "quote", "link", "record"].map(text);
                let choices = serde_json::from_value(given["choices"].clone()).unwrap();
                let later = given["later"] == true;
                self.store(move |s| {
                    let ask = s.ask(&id).unwrap().unwrap();
                    let role = role_in(&id, &ask.doc);
                    let relayed = Relayed {
                        id,
                        version: ask.version,
                        choice,
                        choices,
                        quote,
                        link,
                        record,
                        later,
                    };
                    s.relay(&role, relayed).unwrap();
                });
                Value::Null
            }
            "withdraw" => {
                let reason = step["reason"].as_str().unwrap_or("moot").to_owned();
                self.store(move |s| {
                    let version = s.ask(&id).unwrap().unwrap().version;
                    let role = role_in(&id, &s.ask(&id).unwrap().unwrap().doc);
                    s.withdraw(&role, &id, version, &reason).unwrap();
                });
                Value::Null
            }
            "remove" => {
                self.store(move |s| s.remove(&id, None).unwrap());
                Value::Null
            }
            "delete" => {
                self.store(move |s| s.delete_now(&id).unwrap());
                Value::Null
            }
            "answer" => self.store(move |s| s.answer(&id).unwrap().map_or(Value::Null, |a| a.doc)),
            other => panic!("no such step: {other}"),
        }
    }
}

/// The backup in the folder becomes one from days ago, with a later one beside it that is none.
fn damage_newest(folder: &Path) {
    let old = folder.join("board-20261219T130500Z.keelboard");
    for entry in std::fs::read_dir(folder).unwrap() {
        std::fs::rename(entry.unwrap().path(), &old).unwrap();
    }
    let newer = folder.join("board-20261220T130500Z.keelboard");
    std::fs::write(newer, b"no database").unwrap();
}

fn set_read_only(folder: &Path, read_only: bool) {
    let mut permissions = std::fs::metadata(folder).unwrap().permissions();
    permissions.set_readonly(read_only);
    std::fs::set_permissions(folder, permissions).unwrap();
}

/// So many runs of `check.mjs` beside each other, each with a board and a Chrome of its own. They mostly wait: for a
/// template that must do nothing for some seconds, say. So there are more of them than CI has processors.
const BROWSERS: usize = 8;

/// CI has several computers for the checks: `PAGE_PART=2/3` is the second of them, and takes each third check.
fn part() -> (usize, usize) {
    let part = std::env::var("PAGE_PART").unwrap_or_else(|_| "1/1".into());
    let numbers = part.split_once('/').map(|(n, of)| (n.parse(), of.parse()));
    match numbers {
        Some((Ok(n), Ok(of))) if (1..=of).contains(&n) => (n, of),
        _ => panic!("PAGE_PART is like 2/3, not {part}"),
    }
}

/// Hands out the checks of this part by their number. All runs have the same ones in the same order; the
/// run that is free takes the next, so nobody has to balance them.
struct Checks {
    taken: &'static AtomicUsize,
    part: (usize, usize),
}

impl Checks {
    fn next(&self) -> usize {
        let (part, parts) = self.part;
        part - 1 + self.taken.fetch_add(parts, Ordering::Relaxed)
    }
}

/// A run ends when no check is left, or by a failure. Then the others get no more either: one alone
/// could need longer than its limit, and would tell of a second fault that is none.
impl Drop for Checks {
    fn drop(&mut self) {
        self.taken.store(usize::MAX / 2, Ordering::Relaxed);
    }
}

/// Does what one run asks for until it ends.
fn serve_run(name: &str, steps: ChildStdout, mut replies: ChildStdin, checks: &Checks) {
    let mut bench = Bench::new();
    for line in BufReader::new(steps).lines() {
        let line = line.unwrap();
        let Ok(step) = serde_json::from_str::<Value>(&line) else {
            println!("{name}: {line}");
            continue;
        };
        let reply = match step["do"].as_str() {
            Some("next") => json!(checks.next()),
            _ => bench.act(&step),
        };
        writeln!(replies, "{reply}").unwrap();
    }
    bench.stop();
}

/// Needs Node 22 or newer and Chrome, so it is ignored where they may be missing; CI's `page` job
/// runs it, and there a missing one is a failure. `CHROME` names another browser binary.
#[test]
#[ignore = "drives Chrome: cargo test --test page -- --ignored"]
fn the_page_in_a_real_browser() {
    static TAKEN: AtomicUsize = AtomicUsize::new(0);
    let part = part();
    let start = |number| {
        let name = format!("browser {number}");
        let mut script = Command::new("node")
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/page/check.mjs"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("node runs");
        let (steps, replies) = (script.stdout.take().unwrap(), script.stdin.take().unwrap());
        let (done, served) = mpsc::channel();
        let serve = {
            let name = name.clone();
            move || {
                let taken = &TAKEN;
                serve_run(&name, steps, replies, &Checks { taken, part });
                let _ = done.send(());
            }
        };
        // The name is in the message of a panic too.
        Builder::new().name(name.clone()).spawn(serve).unwrap();
        (name, script, served)
    };
    let runs: Vec<_> = (1..=BROWSERS).map(start).collect();
    // What went wrong comes after all have ended, a block for each, and last in the log.
    let mut failed = Vec::new();
    for (name, script, served) in runs {
        let ended = script.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&ended.stderr);
        // Not for longer: the board may be what hangs.
        let served = served.recv_timeout(WAIT).is_ok();
        if !ended.status.success() || !served {
            failed.push(format!("{name}, {}:\n{said}", ended.status));
        } else if !said.is_empty() {
            println!("{name}:\n{said}");
        }
    }
    assert!(failed.is_empty(), "\n{}", failed.join("\n"));
}

fn get(addr: SocketAddr, path: &str, host: &str) -> (String, String) {
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(WAIT)).unwrap();
    write!(
        s,
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    let (head, body) = out.split_once("\r\n\r\n").unwrap();
    (head.to_ascii_lowercase(), body.to_owned())
}

/// The addresses of the scripts the page loads.
fn scripts() -> impl Iterator<Item = &'static str> {
    let page = include_str!("../src/page/index.html");
    let tags = page.split("<script src=\"").skip(1);
    tags.map(|tag| tag.split('"').next().unwrap())
}

#[test]
fn the_page_and_its_files_come_with_the_policy_and_behind_the_address_check() {
    let board = Board::new(Store::open_in_memory().unwrap());
    // The page itself needs no key, so nothing here opens a data dir.
    let api = Api::from(&Config::default());
    let app = router(board.clone(), HostPolicy::new(&[]), api);
    let server = start(app, board, Limits::from(&Config::default()));
    for (path, essence, says) in [
        ("/", "text/html", "<!doctype html>"),
        ("/board.css", "text/css", ":root"),
    ]
    .into_iter()
    .chain(scripts().map(|path| (path, "text/javascript", "\"use strict\"")))
    {
        let (head, body) = get(server.addr, path, "localhost");
        assert!(head.starts_with("http/1.1 200"), "{path}: {head}");
        assert!(body.starts_with(says), "{path}: {body}");
        for line in [
            &format!("content-type: {essence}; charset=utf-8"),
            "x-content-type-options: nosniff",
            "cache-control: no-cache",
        ] {
            assert!(head.contains(line), "{path}: no {line} in {head}");
        }
        for rule in [
            "default-src 'none'",
            "script-src 'self';",
            "connect-src 'self';",
            "form-action 'none'",
            "frame-ancestors 'none'",
            "require-trusted-types-for 'script'",
        ] {
            assert!(head.contains(rule), "{path}: no {rule} in {head}");
        }
        // What an ask shows is drawn in a frame. The page itself needs none of these.
        for rule in ["img-src", "media-src"] {
            assert!(!head.contains(rule), "{path}: {rule} in {head}");
        }
        let (foreign, _) = get(server.addr, path, "evil.example");
        assert!(foreign.starts_with("http/1.1 421"), "{path}: {foreign}");
    }
    stop(server);
}
