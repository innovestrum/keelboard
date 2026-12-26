//! Several sessions of Claude Code in one project (ADR-0026): each says its role itself or none, and has its own
//! answers; what one that is gone has left goes to the next. Nothing is set. The real binary through the lines of
//! the plugin, and a shell in the place of Claude Code, with the program as its MCP server.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::fs::{self, File, TryLockError};
use std::io::{BufRead, BufReader, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Output};
use std::thread::sleep;
use std::time::{Duration, Instant};

use keelboard::http::{router, Board, HostPolicy};
use keelboard::{Access, AnswerIn, Api, Config, Door, Limits, Role, Store};
use serde_json::{json, Value};

#[path = "common/client.rs"]
mod client;
#[path = "common/computer.rs"]
mod computer;
#[path = "common/serving.rs"]
mod serving;
#[path = "common/temp.rs"]
mod temp;
use client::{open, reply};
use computer::{given, question, send, Home, PLUGIN};
use serving::{start, stop, Running};

/// A computer with the project `Garden Shop` on its board, which waits a second at the most.
struct Shop {
    home: Home,
    folder: PathBuf,
    board: Board,
    running: Option<Running>,
}

impl Shop {
    fn new() -> Self {
        let home = Home::new();
        let board = Board::new(Store::open_in_memory().unwrap());
        let config = Config::default();
        let api = Api {
            door: Door::home(&home.0, false),
            poll_wait: Duration::from_secs(1),
            ..Api::from(&config)
        };
        let app = router(board.clone(), HostPolicy::new(&[]), api);
        let running = start(app, board.clone(), Limits::from(&config));
        let url = format!("KEELBOARD_URL=http://{}", running.addr);
        home.well(&home.0, &["board", &url]);
        let folder = home.folder("Garden Shop");
        home.well(&folder, &["join"]);
        Shop {
            home,
            folder,
            board,
            running: Some(running),
        }
    }

    fn addr(&self) -> SocketAddr {
        self.running.as_ref().unwrap().addr
    }

    fn store<T: Send + 'static>(&self, f: impl FnOnce(&mut Store) -> T + Send + 'static) -> T {
        let rt = tokio::runtime::Builder::new_current_thread().build();
        rt.unwrap().block_on(self.board.call_once(f)).unwrap()
    }

    /// The owner takes the first option of the ask.
    fn answer(&self, id: &str) {
        let id = format!("garden-shop:{id}");
        self.store(move |s| {
            let asked = s.ask(&id).unwrap().unwrap();
            let given = AnswerIn {
                choice: Some("a".into()),
                for_created_at: asked.doc["createdAt"].as_str().unwrap().into(),
                ask_version: asked.version,
                ..AnswerIn::default()
            };
            s.answer_ask(&id, given).unwrap();
        });
    }

    /// The ask as the page gets it.
    fn shown(&self, id: &str) -> Value {
        let (_, _, board) = reply(open(self.addr(), "GET /api/board", &[]));
        let asks = board["asks"].as_array().unwrap();
        let ask = asks
            .iter()
            .find(|ask| ask["id"].as_str().unwrap().starts_with(id));
        ask.unwrap_or_else(|| panic!("no {id}: {board}")).clone()
    }
}

impl Drop for Shop {
    fn drop(&mut self) {
        stop(self.running.take().unwrap());
    }
}

/// A Claude Code with the plugin, at a session.
struct Claude<'a> {
    shop: &'a Shop,
    folder: PathBuf,
    process: Child,
    to_server: Option<ChildStdin>,
    from_server: BufReader<ChildStdout>,
}

/// What it says of a session that has just begun.
fn begins(id: &str, source: &str, more: &Value) -> String {
    let mut said = json!({ "session_id": id, "cwd": "/work", "hook_event_name": "SessionStart", "source": source });
    let more = more.as_object().into_iter().flatten();
    for (name, value) in more {
        said[name] = value.clone();
    }
    said.to_string()
}

impl<'a> Claude<'a> {
    fn new(shop: &'a Shop, session: &str) -> Self {
        Self::named(shop, session, &json!({}))
    }

    /// `more` is what the hook hears of it beside its id.
    fn named(shop: &'a Shop, session: &str, more: &Value) -> Self {
        Self::at(shop, &shop.folder, session, more)
    }

    fn at(shop: &'a Shop, folder: &Path, session: &str, more: &Value) -> Self {
        // With something after it, the shell doesn't become the server but waits for it, as Claude Code does.
        let line = r#"sh "$CLAUDE_PLUGIN_ROOT/run.sh" mcp; :"#;
        let mut process = shop.home.command(folder, "/bin/sh", &["-c", line]);
        process
            .env("CLAUDE_PLUGIN_ROOT", PLUGIN)
            .env("CLAUDE_PROJECT_DIR", folder)
            .env("CLAUDE_CODE_SESSION_ID", session)
            // As in one that was started by the agent of another.
            .env("CLAUDE_PID", "1")
            .stdin(std::process::Stdio::piped());
        let mut process = process.spawn().unwrap();
        let claude = Claude {
            shop,
            folder: folder.to_owned(),
            to_server: process.stdin.take(),
            from_server: BufReader::new(process.stdout.take().unwrap()),
            process,
        };
        claude.hook("SessionStart", &begins(session, "startup", more));
        claude
    }

    /// The same, once the others can see it. In a project that is left out they never do.
    fn seen(self) -> Self {
        let until = Instant::now() + Duration::from_secs(10);
        while !self.is_there() {
            assert!(Instant::now() < until, "its server holds no lock");
            sleep(Duration::from_millis(10));
        }
        self
    }

    fn file(&self, end: &str) -> PathBuf {
        let sessions = self.shop.home.0.join(".keelboard/_sessions");
        sessions.join(format!("{}.{end}", self.process.id()))
    }

    fn is_there(&self) -> bool {
        let lock = File::open(self.file("lock"));
        lock.is_ok_and(|lock| matches!(lock.try_lock_shared(), Err(TryLockError::WouldBlock)))
    }

    fn clear(&self, session: &str) {
        self.hook("SessionStart", &begins(session, "clear", &json!({})));
    }

    /// Of the plugin's hooks on `event`, the first.
    fn hook(&self, event: &str, input: &str) -> Value {
        given(self.hook_line(event), input).0
    }

    fn hook_line(&self, event: &str) -> Command {
        let mut hook = self.shop.home.hook(&self.folder, event);
        hook.env("CLAUDE_PID", self.process.id().to_string());
        hook
    }

    /// A command in the agent's shell.
    fn command(&self, args: &[&str]) -> Command {
        let program = env!("CARGO_BIN_EXE_keelboard");
        let mut command = self.shop.home.command(&self.folder, program, args);
        command.env("CLAUDE_PID", self.process.id().to_string());
        command
    }

    fn run(&self, args: &[&str]) -> (i32, Value) {
        read(self.command(args).output().unwrap())
    }

    fn push(&self, id: &str, role: Option<&str>) {
        let ask =
            json!({ "title": "T", "question": "Q?", "options": [{ "key": "a", "label": "A" }] });
        let file = self.shop.home.0.join(format!("{id}.json"));
        fs::write(&file, ask.to_string()).unwrap();
        let mut args = vec!["push", id, file.to_str().unwrap()];
        args.extend(role.into_iter().flat_map(|role| ["--role", role]));
        let (code, said) = self.run(&args);
        assert_eq!(code, 0, "{said}");
    }

    /// The ids in its inbox.
    fn inbox(&self, args: &[&str]) -> Vec<String> {
        let (_, inbox) = self.run(&[&["inbox"], args].concat());
        ids(&inbox)
    }

    /// A tool of its MCP server.
    fn tool(&mut self, name: &str, arguments: &Value) -> Value {
        let call = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": name, "arguments": arguments },
        });
        writeln!(self.to_server.as_mut().unwrap(), "{call}").unwrap();
        let mut line = String::new();
        self.from_server.read_line(&mut line).unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        let text = reply["result"]["content"][0]["text"].as_str();
        serde_json::from_str(text.unwrap_or_else(|| panic!("{reply}"))).unwrap()
    }

    /// It ends, and nobody says so. Its server hears that nobody writes to it any more.
    fn killed(mut self) {
        self.process.kill().unwrap();
        self.leave();
    }

    fn leave(&mut self) {
        drop(self.to_server.take());
        let _ = self.process.wait();
        let until = Instant::now() + Duration::from_secs(10);
        while self.is_there() {
            assert!(Instant::now() < until, "its server goes on");
            sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Claude<'_> {
    fn drop(&mut self) {
        self.leave();
    }
}

fn read(output: Output) -> (i32, Value) {
    let said = serde_json::from_slice(&output.stdout);
    let said = said.unwrap_or_else(|e| panic!("{e}: {output:?}"));
    (output.status.code().unwrap(), said)
}

fn ids(inbox: &Value) -> Vec<String> {
    let asks = inbox["asks"]
        .as_array()
        .unwrap_or_else(|| panic!("{inbox}"));
    let ids = asks.iter().map(|ask| ask["id"].as_str().unwrap().into());
    ids.collect()
}

const NONE: [&str; 0] = [];

#[test]
fn three_sessions_with_three_roles_and_nothing_set_have_their_own_answers_only() {
    let shop = Shop::new();
    let mut engineering = Claude::new(&shop, "e").seen();
    let product = Claude::new(&shop, "p").seen();
    let operations = Claude::new(&shop, "o").seen();
    // Once each way to say it: beside the ask, in it, and on the command line.
    let ask = json!({ "title": "T", "question": "Q?", "options": [{ "key": "a", "label": "A" }] });
    let said = engineering.tool(
        "push",
        &json!({ "id": "q-e", "ask": ask, "role": "engineering" }),
    );
    assert_eq!(said["state"], "open", "{said}");
    let mut with_role = ask.clone();
    with_role["role"] = "Product manager".into();
    fs::write(shop.home.0.join("p.json"), with_role.to_string()).unwrap();
    let file = shop.home.0.join("p.json");
    let (code, said) = product.run(&["push", "q-p", file.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    operations.push("q-o", Some("operations"));
    for (id, who) in [
        ("q-e", "Engineering"),
        ("q-p", "Product manager"),
        ("q-o", "Operations"),
    ] {
        let shown = shop.shown(&format!("garden-shop:{id}"));
        assert_eq!(
            (&shown["who"], &shown["project"]),
            (&json!(who), &json!("garden-shop"))
        );
    }

    let wait = |claude: &Claude, time| {
        let mut wait = claude.command(&["inbox", "--wait", time]);
        wait.spawn().unwrap()
    };
    let (waits, others) = (
        wait(&engineering, "20s"),
        [wait(&product, "2s"), wait(&operations, "2s")],
    );
    sleep(Duration::from_millis(500));
    let listening = |id: &str| shop.shown(&format!("garden-shop:{id}"))["listening"].clone();
    assert_eq!(
        [listening("q-e"), listening("q-p")],
        [json!("yes"), json!("yes")]
    );
    shop.answer("q-e");
    let (code, inbox) = read(waits.wait_with_output().unwrap());
    assert_eq!((code, ids(&inbox)), (0, vec!["q-e".into()]));
    for other in others {
        let (code, inbox) = read(other.wait_with_output().unwrap());
        assert_eq!((code, ids(&inbox).len()), (6, 0), "another one was woken");
    }
    shop.answer("q-p");
    shop.answer("q-o");
    // The role was said once, and nothing says it now.
    assert_eq!(ids(&engineering.tool("inbox", &json!({}))), ["q-e"]);
    assert_eq!(product.inbox(&[]), ["q-p"]);
    assert_eq!(operations.inbox(&[]), ["q-o"]);
    let settled = engineering.tool("settle", &json!({ "id": "q-e", "answerVersion": 1 }));
    assert_eq!(settled["state"], "settled", "{settled}");
    let (code, refused) = product.run(&["settle", "q-o", "--answer", "1"]);
    assert_eq!((code, &refused["code"]), (3, &json!("wrong_role")));
}

#[test]
fn what_a_session_has_left_goes_to_the_next_one_of_its_role_however_it_ended() {
    let shop = Shop::new();
    // Somebody in the project with another role, who is there all the time.
    let product = Claude::new(&shop, "p").seen();
    product.push("q-p", Some("product"));
    for how in ["clear", "exit", "kill"] {
        let (left, id) = (format!("left-{how}"), format!("q-{how}"));
        // Of its own in each round: what the round before leaves goes on to the next session too.
        let (role, as_said) = (format!("engineering-{how}"), format!("Engineering {how}"));
        let old = Claude::new(&shop, &left).seen();
        old.push(&id, Some(&role));
        let next = Claude::new(&shop, &format!("next-{how}")).seen();
        shop.answer(&id);
        assert_eq!(next.inbox(&["--role", &as_said]), NONE, "{how}");
        let old = match how {
            "clear" => {
                old.clear("another");
                // The same process goes on, at a session that has said no role.
                assert_eq!(old.inbox(&[]), NONE);
                Some(old)
            }
            "exit" => {
                drop(old);
                None
            }
            _ => {
                old.killed();
                None
            }
        };
        let (code, inbox) = next.run(&["inbox"]);
        assert_eq!((code, ids(&inbox)), (0, vec![id.clone()]), "{how}: {inbox}");
        assert_eq!(inbox["asks"][0]["askedBy"], "an earlier session");
        let (code, said) = next.run(&["settle", &id, "--answer", "1", "--record", "log.md"]);
        assert_eq!((code, &said["state"]), (0, &json!("settled")), "{said}");
        assert_eq!(product.inbox(&[]), NONE, "{how}");
        // Now it is that session's, also if the owner takes the decision back.
        let full = format!("garden-shop:{id}");
        shop.store(move |s| s.reopen(&full).unwrap());
        assert_eq!(next.inbox(&[]), [&*id], "{how}");
        let third = Claude::new(&shop, "third").seen();
        assert_eq!(third.inbox(&["--role", &role]), NONE, "{how}");
        drop(old);
    }
}

#[test]
fn without_a_role_the_session_that_asked_has_the_answer_and_if_it_is_gone_the_next_one() {
    let shop = Shop::new();
    let old = Claude::new(&shop, "old").seen();
    let other = Claude::new(&shop, "other").seen();
    old.push("q1", None);
    shop.answer("q1");
    assert_eq!(
        (old.inbox(&[]), other.inbox(&[])),
        (vec!["q1".into()], vec![])
    );
    let shown = shop.shown("garden-shop:q1");
    assert_eq!(
        (&shown["who"], &shown["noRole"]),
        (&json!(null), &json!(true))
    );
    // Another project's session is none of this one.
    let cafe = shop.home.folder("cafe");
    shop.home.well(&cafe, &["join"]);
    let elsewhere = Claude::at(&shop, &cafe, "cafe", &json!({})).seen();

    // It waits already when the first one goes, and the owner does nothing more.
    let wait = other.command(&["inbox", "--wait", "20s"]).spawn().unwrap();
    let quiet = ["inbox", "--wait", "20s", "--quiet", "1s"];
    let quiet = other.command(&quiet).spawn().unwrap();
    sleep(Duration::from_millis(500));
    let began = Instant::now();
    old.killed();
    for wait in [wait, quiet] {
        let (code, inbox) = read(wait.wait_with_output().unwrap());
        assert_eq!((code, ids(&inbox)), (0, vec!["q1".into()]), "{inbox}");
    }
    assert!(began.elapsed() < Duration::from_secs(10));
    assert_eq!(elsewhere.inbox(&[]), NONE);
    // One that has a role has it as well, or nobody might come.
    let engineering = Claude::new(&shop, "e").seen();
    assert_eq!(engineering.inbox(&["--role", "engineering"]), ["q1"]);
    let (code, said) = engineering.run(&["settle", "q1", "--answer", "1"]);
    assert_eq!((code, &said["state"]), (0, &json!("settled")), "{said}");
    assert_eq!(other.inbox(&[]), NONE);
}

#[test]
fn of_two_sessions_with_one_role_the_first_settles_and_the_second_learns_the_record() {
    let shop = Shop::new();
    let (one, two) = (
        Claude::new(&shop, "one").seen(),
        Claude::new(&shop, "two").seen(),
    );
    one.push("q1", Some("engineering"));
    two.push("q2", Some("engineering"));
    shop.answer("q1");
    assert_eq!(
        (one.inbox(&[]), two.inbox(&[])),
        (vec!["q1".into()], vec![])
    );
    // It isn't told of it, and may settle it all the same.
    let settle = |claude: &Claude, record: &str| {
        let args = ["settle", "q1", "--answer", "1", "--record", record];
        let mut settle = claude.command(&args);
        settle.spawn().unwrap()
    };
    let both = [settle(&one, "one.md"), settle(&two, "two.md")];
    let both = both.map(|settle| read(settle.wait_with_output().unwrap()));
    let codes = both.each_ref().map(|(code, _)| *code);
    assert!(codes == [0, 3] || codes == [3, 0], "{both:?}");
    let won = usize::from(codes[0] != 0);
    let (_, lost) = &both[1 - won];
    assert_eq!(lost["code"], "already_settled");
    assert_eq!(lost["record"], ["one.md", "two.md"][won]);
}

#[test]
fn a_session_with_subagents_settles_what_each_of_them_has_asked() {
    let shop = Shop::new();
    let mut claude = Claude::new(&shop, "s").seen();
    let ask = json!({ "title": "T", "question": "Q?", "options": [{ "key": "a", "label": "A" }] });
    claude.tool("push", &json!({ "id": "before", "ask": ask }));
    for (id, role) in [("main", "engineering"), ("sub", "reviewer")] {
        claude.tool("push", &json!({ "id": id, "ask": ask, "role": role }));
    }
    for id in ["before", "main", "sub"] {
        shop.answer(id);
    }
    assert_eq!(
        ids(&claude.tool("inbox", &json!({}))),
        ["before", "main", "sub"]
    );
    // Corrected without a word about the role, each keeps its own.
    let (_, one) = claude.run(&["mine", "sub"]);
    assert_eq!(one["ask"]["role"], "reviewer", "{one}");
    for id in ["before", "main", "sub"] {
        let said = claude.tool("settle", &json!({ "id": id, "answerVersion": 1 }));
        assert_eq!(said["state"], "settled", "{said}");
    }
    // The first one is the session's.
    let asking = send(
        claude.hook_line("PermissionRequest"),
        &question("PermissionRequest").replace("5e55", "s"),
    );
    until(&shop, "garden-shop:claude-", "Engineering");
    ended(asking);
}

fn until(shop: &Shop, id: &str, who: &str) {
    let start = Instant::now();
    loop {
        let (_, _, board) = reply(open(shop.addr(), "GET /api/board", &[]));
        let mut asks = board["asks"].as_array().unwrap().iter();
        let ask =
            asks.find(|ask| ask["id"].as_str().unwrap().starts_with(id) && ask["status"] == "open");
        if let Some(ask) = ask {
            assert_eq!(ask["who"].as_str().unwrap_or_default(), who, "{ask}");
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "{board}");
        sleep(Duration::from_millis(20));
    }
}

/// With the shell that Claude Code starts it in, a signal reaches the program itself.
fn ended(mut hook: Child) {
    let pid = hook.id().to_string();
    Command::new("kill").args(["-TERM", &pid]).status().unwrap();
    hook.wait().unwrap();
}

#[test]
fn a_question_of_the_hook_says_whose_it_is_by_the_title_the_agent_or_not_at_all() {
    let shop = Shop::new();
    for (session, more, who) in [
        ("s1", json!({}), ""),
        ("s2", json!({ "agent_type": "ops" }), "ops"),
        (
            "s3",
            json!({ "agent_type": "ops", "session_title": "Ранкова зміна" }),
            "Ранкова зміна",
        ),
    ] {
        let claude = Claude::named(&shop, session, &more).seen();
        let ask = question("PermissionRequest").replace("5e55", session);
        let asking = send(claude.hook_line("PermissionRequest"), &ask);
        until(&shop, "garden-shop:claude-", who);
        ended(asking);
        // A new title counts from the next message on.
        let prompt = json!({
            "session_id": session, "cwd": "/work", "hook_event_name": "UserPromptSubmit",
            "prompt": "Go on.", "session_title": "Нова назва",
        });
        claude.hook("UserPromptSubmit", &prompt.to_string());
        let asking = send(claude.hook_line("PermissionRequest"), &ask);
        until(&shop, "garden-shop:claude-", "Нова назва");
        ended(asking);
    }
}

/// Other words for the same role would leave the answers of the last time to nobody.
#[test]
fn a_session_hears_of_answers_left_under_another_role() {
    let shop = Shop::new();
    let old = Claude::new(&shop, "old").seen();
    old.push("q1", Some("Engineering coordinator"));
    let next = Claude::new(&shop, "next").seen();
    shop.answer("q1");
    let (_, inbox) = next.run(&["inbox", "--role", "engineering"]);
    assert_eq!((ids(&inbox).len(), &inbox["unclaimed"]), (0, &json!(null)));
    drop(old);
    let (_, inbox) = next.run(&["inbox"]);
    assert_eq!(
        inbox["unclaimed"]["roles"],
        json!(["Engineering coordinator"])
    );
    assert_eq!(next.inbox(&["--role", "engineering coordinator"]), ["q1"]);
}

#[test]
fn one_that_is_resumed_has_its_asks_and_its_role_again() {
    let shop = Shop::new();
    let claude = Claude::new(&shop, "s").seen();
    claude.push("q1", Some("engineering"));
    drop(claude);
    shop.answer("q1");
    let again = Claude::new(&shop, "s").seen();
    assert_eq!(again.inbox(&[]), ["q1"]);
    again.push("q2", None);
    assert_eq!(shop.shown("garden-shop:q2")["who"], "Engineering");
}

#[test]
fn a_client_without_a_session_a_set_name_and_a_token_have_their_whole_role_as_before() {
    let shop = Shop::new();
    let claude = Claude::new(&shop, "s").seen();
    claude.push("q1", None);
    claude.push("q2", Some("engineering"));
    shop.answer("q1");
    shop.answer("q2");
    // Such as an agent of another client in the same project, or the owner's own terminal.
    let plain = |args: &[&str]| shop.home.well(&shop.folder, args);
    let inbox = |args: &[&str]| ids(&serde_json::from_str(&plain(args)).unwrap());
    assert_eq!(inbox(&["inbox"]), ["q1"]);
    assert_eq!(inbox(&["inbox", "--role", "engineering"]), ["q2"]);
    // Inside a session too: the name was set for all of them.
    let named = |args: &[&str]| {
        let mut command = claude.command(args);
        read(
            command
                .env("KEELBOARD_ROLE_NAME", "engineering")
                .output()
                .unwrap(),
        )
    };
    let (_, all) = named(&["inbox"]);
    assert_eq!(ids(&all), ["q2"]);
    assert_eq!(all["asks"][0]["askedBy"], json!(null));
    let (code, refused) = named(&["inbox", "--role", "product"]);
    let why = refused["message"].as_str().unwrap();
    assert!(
        code == 2 && why.contains("KEELBOARD_ROLE_NAME says"),
        "{refused}"
    );
    // A token's role is the board's to know, and an ask of another one is refused, not renamed.
    let mut access = Access::open(&shop.home.0).unwrap();
    let token = access.new_role_token(&Role::new("engineering").unwrap());
    let with_token = |role: &str| {
        let file = shop.home.0.join("q1.json");
        let args = ["push", "q4", file.to_str().unwrap(), "--role", role];
        let mut command = claude.command(&args);
        // Beside a token an address has to stand, or it goes to the one that is the default.
        command.env("KEELBOARD_URL", format!("http://{}", shop.addr()));
        let token = token.as_ref().unwrap().reveal();
        read(command.env("KEELBOARD_TOKEN", token).output().unwrap())
    };
    let (code, refused) = with_token("product");
    assert_eq!((code, &refused["code"]), (3, &json!("wrong_role")));
    assert_eq!(with_token("Engineering").0, 0);
    assert_eq!(shop.shown("q4")["who"], json!(null));

    // A client that isn't Claude Code: its server remembers the role that it was told.
    let program = env!("CARGO_BIN_EXE_keelboard");
    let mut server = shop.home.command(&shop.folder, program, &["mcp"]);
    let calls = [
        json!({ "id": "q3", "role": "Product", "ask": { "title": "T", "question": "Q?" } }),
        json!({ "id": "q3", "version": 1, "reason": "moot" }),
    ];
    let calls = ["push", "withdraw"].iter().zip(calls).map(|(tool, given)| {
        let params = json!({ "name": tool, "arguments": given });
        json!({ "jsonrpc": "2.0", "id": tool, "method": "tools/call", "params": params })
    });
    let mut server = server.stdin(std::process::Stdio::piped()).spawn().unwrap();
    let mut replies = BufReader::new(server.stdout.take().unwrap()).lines();
    for call in calls {
        writeln!(server.stdin.as_mut().unwrap(), "{call}").unwrap();
        let reply: Value = serde_json::from_str(&replies.next().unwrap().unwrap()).unwrap();
        assert_ne!(reply["result"]["isError"], true, "{reply}");
    }
    drop(server.stdin.take());
    server.wait().unwrap();
    assert_eq!(shop.shown("garden-shop:q3")["who"], "Product");
    // As one from before calls, with no word about a session.
    let call = |headers: &[&str]| reply(open(shop.addr(), "GET /api/agent/inbox", headers));
    let (status, _, inbox) = call(&["Authorization: Role garden-shop:engineering"]);
    assert_eq!((status, ids(&inbox)), (200, vec!["q2".into()]));
}

#[test]
fn a_project_that_is_left_out_leaves_no_trace_of_a_session_and_nobody_brings_one_along() {
    let shop = Shop::new();
    let private = shop.home.folder("private");
    shop.home.start(&private);
    shop.home.well(&private, &["disconnect"]);
    let claude = Claude::at(&shop, &private, "s", &json!({}));
    assert!(!claude.file("json").exists());
    sleep(Duration::from_millis(300));
    assert!(!claude.file("lock").exists());
    drop(claude);

    let call = |from: &str| {
        let from = format!("Keelboard-From: {from}");
        let headers = ["Authorization: Role garden-shop:engineering", &from];
        reply(open(shop.addr(), "GET /api/agent/inbox", &headers))
    };
    assert_eq!(call(r#"{"session":"s","there":["s"]}"#).0, 200);
    let long = format!(r#"{{"session":"{}"}}"#, "s".repeat(200));
    for bad in [
        "s",
        "{}x",
        r#"{"session":7}"#,
        r#"{"name":"<b>\u0000"}"#,
        &long,
    ] {
        let (status, _, refused) = call(bad);
        assert_eq!(
            (status, &refused["code"]),
            (400, &json!("malformed")),
            "{bad}"
        );
    }
}

/// What the wait has brought, and whether it was woken: otherwise its time was over.
fn waited(claude: &Claude, since: &Value, more: &[&str]) -> (bool, Vec<String>) {
    let since = since.to_string();
    let args = [&["inbox", "--wait", "3s", "--since", &since], more].concat();
    let (code, inbox) = claude.run(&args);
    assert!([0, 6].contains(&code), "{inbox}");
    (code == 0, ids(&inbox))
}

#[test]
fn a_wait_that_goes_on_from_a_cursor_hears_of_an_older_answer_that_was_left_meanwhile() {
    for quiet in [&[][..], &["--quiet", "1s"]] {
        let shop = Shop::new();
        let old = Claude::new(&shop, "old").seen();
        let next = Claude::new(&shop, "next").seen();
        old.push("q-old", Some("engineering"));
        next.push("q-new", Some("engineering"));
        shop.answer("q-old");
        shop.answer("q-new");
        next.run(&["settle", "q-new", "--answer", "1"]);
        let since = next.run(&["inbox"]).1["cursor"].clone();
        assert_eq!(waited(&next, &since, quiet), (false, vec![]));
        old.killed();
        assert_eq!(waited(&next, &since, quiet), (true, vec!["q-old".into()]));
        // It leaves it there, and isn't woken for it time and again.
        assert_eq!(waited(&next, &since, quiet), (false, vec!["q-old".into()]));
    }
}

/// The answer of the one that closes is older than all that the other has heard of.
#[test]
fn a_session_that_closes_during_a_wait_is_noticed_whatever_the_cursor_says() {
    let shop = Shop::new();
    let old = Claude::new(&shop, "old").seen();
    let next = Claude::new(&shop, "next").seen();
    old.push("q-old", Some("engineering"));
    next.push("q-new", Some("engineering"));
    shop.answer("q-old");
    shop.answer("q-new");
    let since = next.run(&["inbox"]).1["cursor"].to_string();
    let waits = [&[][..], &["--quiet", "1s"]].map(|quiet| {
        let args = [&["inbox", "--wait", "20s", "--since", &since], quiet].concat();
        next.command(&args).spawn().unwrap()
    });
    sleep(Duration::from_millis(1500));
    old.killed();
    for wait in waits {
        let (code, inbox) = read(wait.wait_with_output().unwrap());
        assert_eq!(
            (code, ids(&inbox)),
            (0, vec!["q-old".into(), "q-new".into()])
        );
    }
}

#[test]
fn what_another_session_has_settled_ends_no_wait() {
    for quiet in [&[][..], &["--quiet", "1s"]] {
        let shop = Shop::new();
        let old = Claude::new(&shop, "old").seen();
        for id in ["q-x", "q-y", "q-z"] {
            old.push(id, Some("engineering"));
        }
        drop(old);
        let one = Claude::new(&shop, "1").seen();
        let two = Claude::new(&shop, "2").seen();
        let third = Claude::new(&shop, "3").seen();
        for id in ["q-x", "q-y", "q-z"] {
            shop.answer(id);
        }
        let (_, inbox) = one.run(&["inbox", "--role", "engineering"]);
        assert_eq!(ids(&inbox).len(), 3);
        two.run(&["inbox", "--role", "engineering"]);
        let settle = |id| {
            let (_, settled) = two.run(&["settle", id, "--answer", "1"]);
            assert_eq!(settled["state"], "settled", "{settled}");
        };
        // The last one moves the cursor of the first session back. It has left one there, and knows it.
        settle("q-z");
        let since = &inbox["cursor"];
        assert!(!waited(&one, since, quiet).0);
        // The same while it waits, with a session that closes and so has it look again.
        let since = since.to_string();
        let args = [&["inbox", "--wait", "4s", "--since", &since], quiet].concat();
        let wait = one.command(&args).spawn().unwrap();
        sleep(Duration::from_millis(500));
        settle("q-y");
        third.killed();
        let (code, inbox) = read(wait.wait_with_output().unwrap());
        assert_eq!((code, ids(&inbox)), (6, vec!["q-x".into()]));
    }
}

/// The cursor is one that this board has never given: it was restored from before.
#[test]
fn a_session_with_a_cursor_from_before_a_restore_is_told_what_there_is() {
    let shop = Shop::new();
    let claude = Claude::new(&shop, "s").seen();
    claude.push("q", Some("engineering"));
    shop.answer("q");
    // By the second time the board has gone further than that cursor, with what others did.
    let other = Claude::new(&shop, "t").seen();
    other.push("q2", Some("product"));
    shop.answer("q2");
    let further = other.run(&["inbox"]).1["cursor"].clone();
    for since in [&json!(999), &further] {
        for quiet in [&[][..], &["--quiet", "1s"]] {
            let told = waited(&claude, since, quiet);
            assert_eq!(told, (true, vec!["q".into()]), "{since} {quiet:?}");
        }
    }
    // A caller without a session is told of the lower cursor, with nothing else to tell.
    let program = env!("CARGO_BIN_EXE_keelboard");
    let args = [
        "inbox", "--wait", "3s", "--since", "999", "--role", "design",
    ];
    let output = shop.home.command(&shop.folder, program, &args).output();
    let (code, inbox) = read(output.unwrap());
    assert_eq!((code, &inbox["cursor"]), (0, &json!(0)));
}

/// With a number that a Claude Code had before it: the shell is the server's parent, and writes what that left.
#[test]
fn a_server_of_another_client_takes_no_session_for_its_own() {
    let shop = Shop::new();
    let claude = Claude::new(&shop, "s").seen();
    let sessions = claude.file("json").parent().unwrap().to_owned();
    let left = r#"{"id":"dead","role":{"role":"engineering","name":"Engineering"}}"#;
    let program = env!("CARGO_BIN_EXE_keelboard");
    let line = format!(
        "printf '%s' '{left}' > {}/$$.json; {program} mcp; :",
        sessions.display()
    );
    let mut server = shop.home.command(&shop.folder, "/bin/sh", &["-c", &line]);
    let mut server = server.stdin(std::process::Stdio::piped()).spawn().unwrap();
    let ask = json!({ "title": "T", "question": "Q?" });
    let params = json!({ "name": "push", "arguments": { "id": "q", "ask": ask } });
    let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params });
    writeln!(server.stdin.as_mut().unwrap(), "{call}").unwrap();
    let mut reply = String::new();
    let mut replies = BufReader::new(server.stdout.take().unwrap());
    replies.read_line(&mut reply).unwrap();
    drop(server.stdin.take());
    server.wait().unwrap();
    let shown = shop.shown("garden-shop:q");
    assert_eq!(
        (&shown["noRole"], shown.get("who")),
        (&json!(true), None),
        "{reply}"
    );
}

#[test]
fn a_role_with_odd_signs_is_no_worse_than_another() {
    let shop = Shop::new();
    for (n, said) in ["engineering-", "product--manager", "snake__case"]
        .iter()
        .enumerate()
    {
        let claude = Claude::new(&shop, &format!("s{n}")).seen();
        assert_eq!(claude.run(&["inbox", "--role", said]).0, 0, "{said}");
        // It is remembered, so a bad one would stay.
        claude.push(&format!("q{n}"), None);
    }
    assert_eq!(shop.shown("garden-shop:q2")["who"], "Snake case");
    let claude = Claude::new(&shop, "none").seen();
    let (code, refused) = claude.run(&["inbox", "--role", "---"]);
    assert_eq!((code, &refused["code"]), (2, &json!("bad_ask")));
    assert_eq!(claude.run(&["inbox"]).0, 0);
}

/// As agents do: read it, change a field, send it back with all that the board has written in it.
#[test]
fn a_correction_that_repeats_the_role_says_none() {
    let shop = Shop::new();
    let claude = Claude::new(&shop, "s").seen();
    let correct = |id: &str| {
        let (_, mine) = claude.run(&["mine", id]);
        let mut ask = mine["ask"].clone();
        ask["title"] = "Another".into();
        ask.as_object_mut().unwrap().remove("status");
        let file = shop.home.0.join("again.json");
        fs::write(&file, ask.to_string()).unwrap();
        let (code, said) = claude.run(&["push", id, file.to_str().unwrap(), "--version", "1"]);
        assert_eq!((code, &said["version"]), (0, &json!(2)), "{said}");
        shop.shown(&format!("garden-shop:{id}"))
    };
    claude.push("q1", None);
    assert_eq!(correct("q1")["noRole"], true);
    claude.push("q2", None);
    assert_eq!(shop.shown("garden-shop:q2")["noRole"], true);
    // The first real one is still the session's, and its words stay.
    claude.push("q3", Some("Розробка"));
    assert_eq!(correct("q3")["who"], "Розробка");
    assert_eq!(correct("q1").get("who"), None);
    claude.push("q4", None);
    assert_eq!(shop.shown("garden-shop:q4")["who"], "Розробка");
}

/// By an older program, or by one whose role was set: the board hears no more of it than the role.
#[test]
fn an_answer_that_nobody_known_waits_for_is_pointed_out_to_a_session_with_another_role() {
    let shop = Shop::new();
    let file = shop.home.0.join("a.json");
    let ask = r#"{"title":"T","question":"Q?","options":[{"key":"a","label":"A"}]}"#;
    fs::write(&file, ask).unwrap();
    let theirs = |args: &[&str]| {
        let program = env!("CARGO_BIN_EXE_keelboard");
        let mut command = shop.home.command(&shop.folder, program, args);
        read(
            command
                .env("KEELBOARD_ROLE_NAME", "design")
                .output()
                .unwrap(),
        )
    };
    assert_eq!(theirs(&["push", "q", file.to_str().unwrap()]).0, 0);
    shop.answer("q");
    let claude = Claude::new(&shop, "s").seen();
    let (_, inbox) = claude.run(&["inbox", "--role", "engineering"]);
    assert_eq!(ids(&inbox), NONE);
    assert_eq!(inbox["unclaimed"]["roles"], json!(["design"]));
    assert_eq!(claude.inbox(&["--role", "design"]), ["q"]);
    assert_eq!(ids(&theirs(&["inbox"]).1), ["q"]);
}

#[test]
fn a_session_that_is_resumed_after_a_clear_has_its_role_again() {
    let shop = Shop::new();
    let claude = Claude::new(&shop, "s").seen();
    claude.push("q1", Some("engineering"));
    claude.clear("t");
    claude.push("q2", None);
    assert_eq!(shop.shown("garden-shop:q2")["noRole"], true);
    claude.hook("SessionStart", &begins("s", "resume", &json!({})));
    claude.push("q3", None);
    assert_eq!(shop.shown("garden-shop:q3")["who"], "Engineering");
}
