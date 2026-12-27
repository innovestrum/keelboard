//! The owner's answer wakes a closed session (ADR-0029): once for each answer, also if the board is killed at any step,
//! and never one that is open or that the owner has excepted. The real board and the plugin's own lines, with a
//! stand-in for `claude`, which writes down how it was called.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::cell::RefCell;
use std::fs::{self, File};
use std::io::Write;
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

#[path = "common/client.rs"]
mod client;
#[path = "common/computer.rs"]
mod computer;
#[path = "common/temp.rs"]
mod temp;
use client::{open, reply};
use computer::{free_port, given, is_there, send, write_program, Home, PLUGIN};

/// It goes by files in the home folder: those that a test has put there, and `running`, which has those it has begun.
const CLAUDE: &str = r#"#!/bin/sh
echo "$PWD|$*" >>"$HOME/called"
case "$1" in
--resume)
    env >"$HOME/env"
    [ ! -e "$HOME/slow" ] || sleep 2
    short=$(echo "$2" | cut -c1-8)
    if [ -e "$HOME/says" ]; then cat "$HOME/says"; [ ! -e "$HOME/fails" ]; exit; fi
    echo "{\"sessionId\":\"$2\",\"pid\":7,\"status\":\"busy\",\"kind\":\"background\"}" >>"$HOME/running"
    echo "backgrounded · $short"
    echo "  claude agents             list sessions" ;;
agents) cat "$HOME/agents" 2>/dev/null || echo "[$(paste -sd , "$HOME/running" 2>/dev/null)]" ;;
auth) [ ! -e "$HOME/signed-out" ] || echo '{
  "loggedIn": false
}' ;;
esac
"#;
const ONE: &str = "1a6f0c1e-0000-4000-8000-000000000001";
const TWO: &str = "2b7f0c1e-0000-4000-8000-000000000002";
const SOON: Duration = Duration::from_secs(20);
/// More than the first look of a board after its start, and than the pause after an answer. In a test both are
/// twenty times shorter.
const QUIET: Duration = Duration::from_millis(1500);

/// No process has such a number.
static NEXT: AtomicU32 = AtomicU32::new(4_000_000);

struct Computer {
    home: Home,
    port: u16,
    board: RefCell<Option<Child>>,
}

impl Computer {
    fn new() -> Self {
        let home = Home::new();
        write_program(&home.0.join(".local/bin/claude"), CLAUDE);
        let port = free_port();
        let url = format!("KEELBOARD_URL=http://127.0.0.1:{port}");
        home.well(&home.0, &["board", &url]);
        let computer = Computer {
            home,
            port,
            board: RefCell::default(),
        };
        computer.start("", &[]);
        computer
    }

    /// Starts the board, which kills itself at `step`, if there is one.
    fn start(&self, step: &str, settings: &[(&str, &str)]) {
        let program = env!("CARGO_BIN_EXE_keelboard");
        let mut board = self.home.command(&self.home.0, program, &[]);
        board
            .env("KEELBOARD_DATA_DIR", self.home.0.join("data"))
            .env("KEELBOARD_PORT", self.port.to_string())
            .env("KEELBOARD_TEST_WAKE", format!("fast,{step}"))
            .env("USER", "somebody")
            .env("SECRET_OF_ANOTHER", "x")
            .envs(settings.iter().copied())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit());
        self.board.replace(Some(board.spawn().unwrap()));
        self.until("the board is up", |c| is_there(c.port));
    }

    fn until(&self, what: &str, mut is_so: impl FnMut(&Self) -> bool) {
        let until = Instant::now() + SOON;
        while !is_so(self) {
            assert!(
                Instant::now() < until,
                "not in time: {what}: {:?}",
                self.calls("")
            );
            sleep(Duration::from_millis(20));
        }
    }

    fn kill(&self) {
        let mut board = self.board.take().unwrap();
        board.kill().unwrap();
        board.wait().unwrap();
    }

    /// The answers to these are the last that the board gets before it kills itself. Perhaps it doesn't even reply.
    fn dies_of(&self, ids: &[&str]) {
        let _unheard = self.send_answers(ids, "a", &["Keelboard-Page: 1"]);
        let mut board = self.board.take().unwrap();
        let mut code = None;
        self.until("the board has ended", |_| {
            code = board.try_wait().unwrap().map(|status| status.code());
            code.is_some()
        });
        assert_eq!(code, Some(Some(137)));
    }

    /// Of `claude`, those that begin with `with`.
    fn calls(&self, with: &str) -> Vec<String> {
        let called = fs::read_to_string(self.home.0.join("called")).unwrap_or_default();
        let calls = called.lines().map(Into::into);
        calls
            .filter(|call: &String| call.split_once('|').unwrap().1.starts_with(with))
            .collect()
    }

    fn wakes(&self) -> Vec<String> {
        self.calls("--resume")
    }

    /// Nothing more comes of it.
    fn stays_at(&self, wakes: usize) {
        sleep(QUIET);
        assert_eq!(self.wakes().len(), wakes, "{:?}", self.calls(""));
    }

    /// The sessions in the background have ended.
    fn end_all(&self) {
        let _ = fs::remove_file(self.home.0.join("running"));
        // Nor does the board think that one is just coming up.
        sleep(Duration::from_millis(3200));
    }

    fn says(&self, name: &str, text: &str) {
        fs::write(self.home.0.join(name), text).unwrap();
    }

    fn page(&self) -> Value {
        let addr = SocketAddr::from(([127, 0, 0, 1], self.port));
        reply(open(addr, "GET /api/board", &[])).2
    }

    /// What the page has about the session of the ask: its state, and why not.
    fn shown(&self, id: &str) -> (String, String) {
        let page = self.page();
        let mut asks = page["asks"].as_array().unwrap().iter();
        let ask = asks
            .find(|ask| ask["id"].as_str().unwrap().ends_with(id))
            .unwrap();
        let text = |field: &str| ask["wake"][field].as_str().unwrap_or_default().to_owned();
        (text("state"), text("why"))
    }

    /// On the disk.
    fn keeps(&self, id: &str, state: &str) {
        self.until(&format!("{id} is {state}"), |c| {
            let kept = fs::read(c.home.0.join("data/wakes.json")).unwrap();
            let kept: Value = serde_json::from_slice(&kept).unwrap();
            let mut wakes = kept["wakes"].as_array().unwrap().iter();
            wakes.any(|wake| wake["ask"].as_str().unwrap().ends_with(id) && wake["state"] == state)
        });
    }

    fn is(&self, id: &str, state: &str, why: &str) {
        let wanted = (state.to_owned(), why.to_owned());
        self.until(&format!("{id} is {wanted:?}"), |c| c.shown(id) == wanted);
    }

    /// The owner sends all of these at once, on the page or, without its sign, as a program does.
    fn answers(&self, ids: &[&str], choice: &str, sign: &[&str]) {
        let said = reply(self.send_answers(ids, choice, sign)).2;
        assert_eq!(said["refused"], json!({}), "{said}");
    }

    fn send_answers(&self, ids: &[&str], choice: &str, sign: &[&str]) -> TcpStream {
        let page = self.page();
        let asks = page["asks"].as_array().unwrap().iter();
        let asks = asks.filter(|ask| {
            ids.iter()
                .any(|id| ask["id"].as_str().unwrap().ends_with(id))
        });
        let answers = asks.map(|ask| {
            // The same answer again would be none.
            let note = NEXT.fetch_add(1, Ordering::Relaxed).to_string();
            let (created, version) = (&ask["createdAt"], &ask["version"]);
            let choice = ask["options"].get(0).map(|_| choice);
            let answer =
                json!({ "choice": choice, "note": note, "for": created, "askVersion": version });
            (ask["id"].as_str().unwrap().to_owned(), answer)
        });
        let answers: serde_json::Map<_, _> = answers.collect();
        assert_eq!(answers.len(), ids.len());
        self.send("/api/answers", &json!({ "answers": answers }), sign)
    }

    fn answer(&self, id: &str) {
        self.answers(&[id], "a", &["Keelboard-Page: 1"]);
    }

    fn post(&self, path: &str, body: &Value, more: &[&str]) -> Value {
        reply(self.send(path, body, more)).2
    }

    fn send(&self, path: &str, body: &Value, more: &[&str]) -> TcpStream {
        let addr = SocketAddr::from(([127, 0, 0, 1], self.port));
        let body = body.to_string();
        let length = format!("Content-Length: {}", body.len());
        let headers = [&["Content-Type: application/json", &length], more].concat();
        let mut stream = open(addr, &format!("POST {path}"), &headers);
        stream.write_all(body.as_bytes()).unwrap();
        stream
    }

    /// A session that opens in the project `name`, and is closed once this is dropped.
    fn session(&self, name: &str, id: &str) -> Session<'_> {
        self.session_with(name, id, &[("CLAUDE_CODE_ENTRYPOINT", "cli")])
    }

    fn session_with(&self, name: &str, id: &str, env: &[(&str, &str)]) -> Session<'_> {
        let session = Session {
            computer: self,
            folder: self.home.folder(name),
            id: id.into(),
            pid: NEXT.fetch_add(1, Ordering::Relaxed),
            env: env
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect(),
            lock: None,
        };
        fs::write(session.conversation(), "{}").unwrap();
        given(session.started(0), &session.says("SessionStart", "startup"));
        session
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        if let Some(mut board) = self.board.take() {
            let _ = board.kill();
            let _ = board.wait();
        }
    }
}

/// One of Claude Code, of which only what the plugin does is there.
struct Session<'a> {
    computer: &'a Computer,
    folder: PathBuf,
    id: String,
    pid: u32,
    env: Vec<(String, String)>,
    /// Held while it is open, as its MCP server does.
    lock: Option<File>,
}

impl Session<'_> {
    fn conversation(&self) -> PathBuf {
        self.computer.home.0.join(format!("{}.jsonl", self.id))
    }

    fn record(&self) -> PathBuf {
        let sessions = self.computer.home.0.join(".keelboard/_sessions");
        sessions.join(format!("{}.json", self.pid))
    }

    fn opens(mut self) -> Self {
        let lock = File::create(self.record().with_extension("lock")).unwrap();
        lock.try_lock().unwrap();
        self.lock = Some(lock);
        self
    }

    fn says(&self, event: &str, source: &str) -> String {
        json!({
            "session_id": self.id, "cwd": self.folder, "hook_event_name": event, "source": source,
            "transcript_path": self.conversation(),
        })
        .to_string()
    }

    fn within(&self, mut command: Command) -> Command {
        command
            .env("CLAUDE_PID", self.pid.to_string())
            .env("CLAUDE_CODE_SESSION_ID", &self.id)
            .envs(self.env.iter().map(|(k, v)| (k, v)));
        command
    }

    /// The hook at the start of a session with that number.
    fn started(&self, n: usize) -> Command {
        self.hook(&format!("/SessionStart/{n}/hooks/0"))
    }

    fn hook(&self, at: &str) -> Command {
        let hooks = fs::read_to_string(format!("{PLUGIN}/hooks/hooks.json")).unwrap();
        let hooks: Value = serde_json::from_str(&hooks).unwrap();
        let line = &hooks.pointer(&format!("/hooks{at}/command")).unwrap();
        let line = ["-c", line.as_str().unwrap()];
        let mut shell = self.computer.home.command(&self.folder, "/bin/sh", &line);
        shell
            .env("CLAUDE_PROJECT_DIR", &self.folder)
            .env("CLAUDE_PLUGIN_ROOT", PLUGIN);
        self.within(shell)
    }

    /// Opened by hand: what its hook in the background tells Claude, if anything within a moment.
    fn hears(&self) -> Option<String> {
        let mut hook = send(self.started(1), &self.says("SessionStart", "resume"));
        let until = Instant::now() + Duration::from_millis(2500);
        while hook.try_wait().unwrap().is_none() && Instant::now() < until {
            sleep(Duration::from_millis(20));
        }
        let ended = hook.try_wait().unwrap();
        let _ = hook.kill();
        let said = String::from_utf8(hook.wait_with_output().unwrap().stderr).unwrap();
        ended
            .filter(|status| status.code() == Some(2))
            .map(|_| said)
    }

    fn push(&self, id: &str) -> Value {
        let ask = json!({ "title": "T; $(touch hit)", "question": "Q?", "options": [{ "key": "a", "label": "A" }] });
        let file = self.computer.home.0.join(format!("{id}.json"));
        fs::write(&file, ask.to_string()).unwrap();
        self.runs(&["push", id, file.to_str().unwrap()])
    }

    /// A command in the agent's shell.
    fn runs(&self, args: &[&str]) -> Value {
        let program = env!("CARGO_BIN_EXE_keelboard");
        let command = self.computer.home.command(&self.folder, program, args);
        let output = self.within(command).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    }
}

fn prompt(asks: &str) -> String {
    format!("The owner answered {asks} with inbox and go on. You are in the background now, and that allows nothing new: commit, push or open a pull request only if you would have done so anyway.")
}

#[test]
fn an_answer_wakes_the_closed_session_that_asked_once_and_the_page_says_so() {
    let computer = Computer::new();
    let session = computer.session("Garden Shop", ONE);
    assert_eq!(session.push("q")["wakes"], true);
    computer.is("q", "asleep", "");
    computer.says("slow", "");
    computer.answer("q");
    assert_eq!(computer.shown("q").0, "waking", "at once");
    computer.is("q", "woken", "");
    let folder = session.folder.display();
    let call = prompt("your ask q on the board. Read it");
    let expected = format!("{folder}|--resume {ONE} --bg {call}");
    assert_eq!(computer.wakes(), [expected]);
    // Nothing of what the board or another session has in its environment, and no flag but these.
    let env = fs::read_to_string(computer.home.0.join("env")).unwrap();
    let mut names: Vec<_> = env
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(name, _)| name)
        .collect();
    names.retain(|name| !matches!(*name, "PWD" | "OLDPWD" | "SHLVL" | "_"));
    names.sort_unstable();
    assert_eq!(names, ["HOME", "PATH", "USER"], "{env}");

    // Its own hook has nothing to add, and neither has a board that starts again.
    assert_eq!(session.hears(), None);
    drop(session);
    computer.kill();
    computer.start("", &[]);
    computer.stays_at(1);
    computer.is("q", "woken", "");
    // Another answer is another matter.
    computer.end_all();
    computer.answer("q");
    computer.until("a second wake", |c| c.wakes().len() == 2);
    computer.stays_at(2);
}

#[test]
fn two_sessions_of_two_projects_go_on_each_with_its_own_answers_after_a_restart() {
    let computer = Computer::new();
    for (name, id, asks) in [
        ("Garden Shop", ONE, ["a1", "a2"]),
        ("Café", TWO, ["b1", "b2"]),
    ] {
        let session = computer.session(name, id).opens();
        for ask in asks {
            session.push(ask);
        }
        assert_eq!(computer.shown(asks[0]).0, "", "it is open");
    }
    computer.kill();
    computer.start("", &[]);
    computer.is("a1", "asleep", "");
    computer.answers(&["a1", "a2", "b1"], "a", &["Keelboard-Page: 1"]);
    computer.until("both are awake", |c| c.wakes().len() == 2);
    computer.stays_at(2);
    let wakes = computer.wakes().join("\n");
    let [one, two] = [
        "2 of your asks on the board. Read them",
        "your ask b1 on the board. Read it",
    ]
    .map(prompt);
    assert!(
        wakes.contains(&format!("Garden Shop|--resume {ONE} --bg {one}")),
        "{wakes}"
    );
    assert!(
        wakes.contains(&format!("Café|--resume {TWO} --bg {two}")),
        "{wakes}"
    );
    // One that is just coming up isn't woken again: its hook has the rest.
    computer.answer("b2");
    computer.stays_at(2);
    let session = computer.session("Café", TWO).opens();
    let heard = session.hears().unwrap();
    assert!(heard.contains("(b2)") && !heard.contains("(b1)"), "{heard}");
}

#[test]
fn an_open_session_is_left_to_its_hook_also_if_only_claude_code_knows_of_it() {
    let computer = Computer::new();
    {
        let session = computer.session("Garden Shop", ONE).opens();
        session.push("q1");
        computer.answer("q1");
        computer.stays_at(0);
        assert!(session.hears().unwrap().contains("(q1)"));
        // Closed after the answer: nobody expects it to come back by itself.
        session.push("q2");
        computer.answer("q2");
        computer.stays_at(0);
    }
    computer.kill();
    computer.start("", &[]);
    computer.stays_at(0);
    assert_eq!(computer.shown("q2").0, "");

    let session = computer.session("Garden Shop", ONE);
    session.push("q3");
    for more in [
        r#""kind":"interactive","status":"idle""#,
        r#""kind":"background","state":"done","status":"idle""#,
    ] {
        computer.says(
            "agents",
            &format!(r#"[{{"sessionId":"{ONE}","pid":7,{more}}}]"#),
        );
        computer.answer("q3");
        computer.stays_at(0);
    }
    // It has ended since, and the list still has it.
    computer.says(
        "agents",
        &format!(r#"[{{"sessionId":"{ONE}","kind":"background","state":"stopped"}}]"#),
    );
    computer.answer("q3");
    computer.until("it is awake", |c| c.wakes().len() == 1);
}

#[test]
fn a_board_that_is_killed_before_it_has_written_a_wake_down_makes_up_for_it_once() {
    let computer = Computer::new();
    computer.session("Garden Shop", ONE).push("q");
    computer.kill();
    computer.start("kill:answered", &[]);
    computer.dies_of(&["q"]);
    assert_eq!(computer.wakes().len(), 0);
    for _ in 0..2 {
        computer.start("", &[]);
        computer.is("q", "woken", "");
        computer.stays_at(1);
        computer.kill();
    }
}

#[test]
fn a_board_that_is_killed_in_the_middle_of_a_wake_never_tries_it_again_and_says_so() {
    for step in ["kill:planned", "kill:started"] {
        let computer = Computer::new();
        computer.session("Garden Shop", ONE).push("q");
        computer.kill();
        computer.start(step, &[]);
        computer.dies_of(&["q"]);
        let wakes = computer.wakes().len();
        assert_eq!(wakes, usize::from(step == "kill:started"));
        // `claude` had done its part, or not.
        if wakes == 1 {
            computer.says(
                "agents",
                &format!(
                    r#"[{{"sessionId":"{ONE}","pid":7,"kind":"background","status":"busy"}}]"#
                ),
            );
        }
        computer.start("", &[]);
        match wakes {
            0 => computer.is("q", "cannot", "interrupted"),
            _ => computer.is("q", "woken", ""),
        }
        computer.stays_at(wakes);
        // The answer isn't lost: whoever opens the session has it.
        let heard = computer.session("Garden Shop", ONE).hears();
        assert_eq!(heard.is_some(), wakes == 0, "{step}: {heard:?}");
    }
}

/// It starts the board itself, before that has looked what the one before it left.
#[test]
fn a_session_that_is_opened_right_after_such_an_end_still_gets_its_answer() {
    let computer = Computer::new();
    let session = computer.session("Garden Shop", ONE);
    session.push("q");
    computer.kill();
    computer.start("kill:planned", &[]);
    computer.dies_of(&["q"]);
    let session = session.opens();
    computer.says(
        "agents",
        &format!(r#"[{{"sessionId":"{ONE}","pid":7,"kind":"interactive","status":"idle"}}]"#),
    );
    computer.start("", &[]);
    assert!(session.hears().unwrap().contains("(q)"));
    computer.stays_at(0);
    assert_eq!(computer.shown("q").0, "", "it is open, and wasn't woken");
}

#[test]
fn a_kill_at_the_first_of_two_sessions_leaves_the_other_one_due() {
    let computer = Computer::new();
    computer.session("Garden Shop", ONE).push("one");
    computer.session("Café", TWO).push("two");
    computer.kill();
    computer.start("kill:planned", &[]);
    computer.dies_of(&["one", "two"]);
    computer.start("", &[]);
    computer.until("the other one is awake", |c| c.wakes().len() == 1);
    computer.stays_at(1);
    let states = ["one", "two"].map(|id| computer.shown(id));
    let of = |state: &str, why: &str| (state.to_owned(), why.to_owned());
    assert!(states.contains(&of("cannot", "interrupted")), "{states:?}");
    assert!(states.contains(&of("woken", "")), "{states:?}");
}

/// Who has got what is otherwise only in the board's memory.
#[test]
fn an_answer_that_an_agent_has_taken_by_itself_wakes_nobody_after_a_restart() {
    let computer = Computer::new();
    let mut session = computer.session("Garden Shop", ONE).opens();
    session.push("by-hook");
    computer.answer("by-hook");
    assert!(session.hears().unwrap().contains("(by-hook)"));
    session.lock = None;
    computer.kill();
    // This one was due already.
    computer.start("hold", &[]);
    session.push("by-inbox");
    computer.answer("by-inbox");
    computer.keeps("by-inbox", "due");
    session.runs(&["inbox"]);
    computer.keeps("by-inbox", "taken");
    computer.kill();
    for _ in 0..2 {
        computer.start("", &[]);
        computer.stays_at(0);
        computer.kill();
    }
}

/// Its call is still coming in when the board is told to stop, and what saves such marks has ended by then.
#[test]
fn an_answer_that_a_hook_takes_while_the_board_stops_wakes_nobody_either() {
    let computer = Computer::new();
    computer.session("Garden Shop", ONE).push("q");
    computer.kill();
    computer.start("hold", &[]);
    computer.answer("q");
    computer.keeps("q", "due");
    let body = json!({ "asks": [{ "id": "q", "answerVersion": 1 }] }).to_string();
    let (first, last) = body.split_at(body.len() - 1);
    let headers = [
        "Content-Type: application/json",
        &format!("Content-Length: {}", body.len()),
        "Authorization: Role garden-shop:garden-shop",
        &format!("Keelboard-From: {}", json!({ "session": ONE })),
    ];
    let addr = SocketAddr::from(([127, 0, 0, 1], computer.port));
    let mut call = open(addr, "POST /api/agent/inbox/told", &headers);
    call.write_all(first.as_bytes()).unwrap();
    sleep(Duration::from_millis(500));
    let mut board = computer.board.take().unwrap();
    let pid = board.id().to_string();
    assert!(Command::new("kill")
        .args(["-TERM", &pid])
        .status()
        .unwrap()
        .success());
    sleep(Duration::from_millis(500));
    call.write_all(last.as_bytes()).unwrap();
    assert_eq!(reply(call).2["new"], json!(["q"]));
    assert!(board.wait().unwrap().success());
    computer.keeps("q", "taken");
    computer.start("", &[]);
    computer.stays_at(0);
}

/// Until the session is started they can think again.
#[test]
fn an_answer_that_the_owner_takes_back_in_time_wakes_nobody() {
    let computer = Computer::new();
    let session = computer.session("Garden Shop", ONE);
    for id in ["put-off", "changed"] {
        session.push(id);
    }
    computer.kill();
    computer.start("hold", &[]);
    for id in ["put-off", "changed"] {
        computer.answer(id);
        computer.keeps(id, "due");
    }
    computer.answers(&["put-off"], "later", &["Keelboard-Page: 1"]);
    computer.answer("changed");
    computer.kill();
    computer.start("", &[]);
    computer.until("the other one wakes", |c| c.wakes().len() == 1);
    assert!(
        computer.wakes()[0].contains("your ask changed on"),
        "{:?}",
        computer.wakes()
    );
    computer.stays_at(1);
    computer.is("put-off", "asleep", "");
}

#[test]
fn a_page_that_waits_hears_of_a_session_that_opens_or_closes() {
    let computer = Computer::new();
    let mut session = computer.session("Garden Shop", ONE);
    session.push("q");
    let mut lock = None;
    for state in ["", "asleep", ""] {
        let page = computer.page();
        let path = format!(
            "GET /api/board?since={}&signIns=0&beside={}",
            page["cursor"], page["beside"]
        );
        let addr = SocketAddr::from(([127, 0, 0, 1], computer.port));
        let waits = open(addr, &path, &[]);
        match state {
            "" => session = session.opens(),
            _ => lock = session.lock.take(),
        }
        drop(lock.take());
        let since = Instant::now();
        let page = reply(waits).2;
        assert!(
            since.elapsed() < Duration::from_secs(10),
            "{state}: by the limit only"
        );
        assert_eq!(
            page["asks"][0]["wake"]["state"]
                .as_str()
                .unwrap_or_default(),
            state
        );
    }
}

#[test]
fn a_wake_that_cannot_be_written_down_is_none() {
    let computer = Computer::new();
    let session = computer.session("Garden Shop", ONE);
    session.push("q");
    let in_the_way = computer.home.0.join("data/.wakes.json.new");
    fs::create_dir(&in_the_way).unwrap();
    computer.answer("q");
    computer.is("q", "cannot", "other");
    computer.stays_at(0);
    assert!(
        session.hears().unwrap().contains("(q)"),
        "opened by hand it has it"
    );
    fs::remove_dir(in_the_way).unwrap();
    session.push("next");
    computer.answer("next");
    computer.until("the next one works", |c| c.wakes().len() == 1);
}

#[test]
fn an_answer_that_comes_while_a_session_comes_up_is_not_lost_if_it_never_does() {
    let computer = Computer::new();
    let session = computer.session("Garden Shop", ONE);
    session.push("one");
    session.push("two");
    computer.answer("one");
    computer.is("one", "woken", "");
    computer.answer("two");
    // It has ended before it could read either.
    fs::remove_file(computer.home.0.join("running")).unwrap();
    computer.is("one", "cannot", "other");
    computer.until("the second one wakes it", |c| c.wakes().len() == 2);
    assert!(computer.wakes()[1].contains("your ask two "));
}

/// The session was just being started with the first one.
#[test]
fn an_answer_that_is_changed_during_a_wake_is_not_lost_if_the_session_never_comes_up() {
    let computer = Computer::new();
    computer.session("Garden Shop", ONE).push("q");
    computer.says("slow", "");
    computer.answer("q");
    computer.until("it begins", |c| c.wakes().len() == 1);
    computer.answer("q");
    let running = computer.home.0.join("running");
    computer.until("it has begun", |_| running.exists());
    fs::remove_file(running).unwrap();
    computer.until("the changed one wakes it", |c| c.wakes().len() == 2);
}

#[test]
fn a_session_that_the_owner_opens_in_the_same_moment_gets_no_copy() {
    let computer = Computer::new();
    let session = computer.session("Garden Shop", ONE);
    session.push("q");
    computer.says("slow", "");
    computer.says("says", "note: session 1a6f0c1e is open in another Claude Code process, so this started a copy as a5005550. The original conversation is unchanged.\nbackgrounded · a5005550\n");
    computer.answer("q");
    computer.until("it begins", |c| c.wakes().len() == 1);
    computer.says(
        "agents",
        &format!(r#"[{{"sessionId":"{ONE}","pid":7,"kind":"interactive"}}]"#),
    );
    computer.until("the copy is removed", |c| c.calls("rm a5005550").len() == 1);
    computer.until("it is left alone", |c| c.shown("q").0 != "waking");
    assert!(
        session.hears().unwrap().contains("(q)"),
        "its own hook has the answer"
    );
    computer.stays_at(1);
}

#[test]
fn the_page_says_why_a_session_does_not_wake_and_its_hook_still_has_the_answer() {
    let computer = Computer::new();
    let session = computer.session("Garden Shop", ONE);
    session.push("q");
    computer.says("fails", "");
    for (says, why) in [
        ("Workspace not trusted. Run `claude` in /w once and accept the trust prompt, then retry.", "trust"),
        ("'--bg' is disabled by the 'disableAgentView' setting.", "off"),
        ("Something else.", "other"),
    ] {
        computer.says("says", says);
        computer.answer("q");
        computer.is("q", "cannot", why);
    }
    assert!(session.hears().unwrap().contains("(q)"));
    let wakes = computer.wakes().len();

    // Known before the answer already.
    session.push("q2");
    let conversation = session.conversation();
    fs::remove_file(&conversation).unwrap();
    computer.is("q2", "cannot", "noConversation");
    fs::write(&conversation, "{}").unwrap();
    let program = computer.home.0.join(".local/bin/claude");
    fs::rename(&program, computer.home.0.join("away")).unwrap();
    computer.is("q2", "cannot", "noProgram");
    fs::rename(computer.home.0.join("away"), &program).unwrap();
    let (folder, away) = (&session.folder, computer.home.folder("away"));
    fs::remove_dir(&away).unwrap();
    fs::rename(folder, &away).unwrap();
    computer.is("q2", "cannot", "noFolder");
    computer.answer("q2");
    computer.stays_at(wakes);
    computer.is("q2", "cannot", "noFolder");
}

#[test]
fn a_session_that_was_woken_and_gets_nowhere_says_what_it_needs() {
    let computer = Computer::new();
    let session = computer.session("Garden Shop", ONE);
    session.push("q");
    let listed =
        |more: &str| computer.says("agents", &format!(r#"[{{"sessionId":"{ONE}",{more}}}]"#));
    computer.answer("q");
    computer.until("it begins", |c| c.wakes().len() == 1);
    let mut session = session.opens();
    listed(r#""pid":7,"status":"waiting","state":"blocked""#);
    computer.is("q", "needsOwner", "");
    assert_eq!(session.hears(), None, "it has the answer");
    // They have allowed it.
    listed(r#""pid":7,"status":"busy","state":"working""#);
    computer.is("q", "woken", "");
    // Mostly it needs one for what it does with the answer.
    session.runs(&["inbox"]);
    sleep(Duration::from_secs(4));
    listed(r#""pid":7,"status":"waiting","state":"blocked""#);
    computer.is("q", "needsOwner", "");
    // Also when the board starts again.
    listed(r#""pid":7,"status":"busy","state":"working""#);
    computer.is("q", "woken", "");
    computer.kill();
    computer.start("", &[]);
    listed(r#""pid":7,"status":"waiting","state":"blocked""#);
    computer.is("q", "needsOwner", "");
    // One that has read it and ends is done.
    session.lock = None;
    listed(r#""state":"stopped""#);
    computer.is("q", "", "");

    computer.says("signed-out", "");
    computer.end_all();
    listed(r#""state":"stopped""#);
    computer.answer("q");
    computer.until("it begins", |c| c.wakes().len() == 2);
    listed(r#""pid":7,"status":"idle","state":"blocked""#);
    computer.is("q", "cannot", "signedOut");
    assert_eq!(
        computer.calls("stop 1a6f0c1e").len(),
        1,
        "or it can't be opened by hand"
    );
}

#[test]
fn a_session_of_the_app_or_an_editor_is_the_owners_to_open_and_a_script_is_nobodys() {
    let computer = Computer::new();
    for (n, (from, state, why)) in [
        ("claude-desktop", "cannot", "app"),
        ("claude-vscode", "cannot", "editor"),
        ("sdk-cli", "", ""),
        ("something-new", "", ""),
    ]
    .into_iter()
    .enumerate()
    {
        let (id, ask) = (ONE.replace("0001", &format!("001{n}")), format!("q{n}"));
        computer
            .session_with("Garden Shop", &id, &[("CLAUDE_CODE_ENTRYPOINT", from)])
            .push(&ask);
        computer.is(&ask, state, why);
        computer.answer(&ask);
        computer.stays_at(0);
        computer.is(&ask, state, why);
    }
}

#[test]
fn turned_off_for_all_or_for_one_project_nothing_is_started() {
    let computer = Computer::new();
    let shop = computer.home.folder("Garden Shop");
    let refused = computer
        .home
        .refused(&shop, &["join", "KEELBOARD_WAKE=maybe"]);
    assert!(refused.contains("neither on nor off"), "{refused}");
    computer.session("Garden Shop", ONE).push("one");
    computer.session("Café", TWO).push("two");
    computer.home.well(&shop, &["join", "KEELBOARD_WAKE=off"]);
    computer.is("one", "", "");
    computer.answers(&["one", "two"], "a", &["Keelboard-Page: 1"]);
    computer.until("the other one is awake", |c| c.wakes().len() == 1);
    computer.stays_at(1);
    assert!(computer.wakes()[0].contains(TWO));

    computer.kill();
    computer.end_all();
    computer.start("", &[("KEELBOARD_WAKE", "off")]);
    computer.answers(&["one", "two"], "a", &["Keelboard-Page: 1"]);
    computer.stays_at(1);
    // What one project says goes first.
    computer.home.well(&shop, &["join", "KEELBOARD_WAKE=on"]);
    computer.answers(&["one", "two"], "a", &["Keelboard-Page: 1"]);
    computer.until("this one is awake", |c| c.wakes().len() == 2);
    computer.home.well(&shop, &["disconnect"]);
    computer.stays_at(2);
    assert!(computer.wakes()[1].contains(ONE));
}

#[test]
fn only_an_answer_of_the_owners_wakes_and_only_a_session_that_the_hooks_have_written_down() {
    let computer = Computer::new();
    let session = computer.session("Garden Shop", ONE);
    session.push("q");
    computer.answers(&["q"], "a", &[]);
    computer.answers(&["q"], "later", &["Keelboard-Page: 1"]);
    computer.stays_at(0);
    let page = computer.page();
    let created = page["asks"][0]["createdAt"].clone();
    let removed = json!({ "for": created });
    computer.post(
        "/api/asks/garden-shop%3Aq/remove",
        &removed,
        &["Keelboard-Page: 1"],
    );
    computer.stays_at(0);

    // Whoever calls can name any session. None of these was ever here.
    let ask = json!({ "title": "T", "question": "Q?", "options": [{ "key": "a", "label": "A" }] });
    for (n, id) in [TWO, "--dangerously-skip-permissions", "../../x"]
        .into_iter()
        .enumerate()
    {
        let from = format!("Keelboard-From: {}", json!({ "session": id }));
        let push = json!({ "id": format!("f{n}"), "ask": ask });
        let who = "Authorization: Role garden-shop:garden-shop";
        let said = computer.post("/api/agent/push", &push, &[who, &from]);
        assert_eq!(said["state"], "open", "{said}");
        computer.answer(&format!("f{n}"));
    }
    computer.stays_at(0);
    assert!(!Path::new(&session.folder).join("hit").exists());
}

/// Old answers can be a week old, and their sessions done with.
#[test]
fn a_board_that_comes_from_an_older_program_wakes_nobody_for_what_was_answered_before() {
    let computer = Computer::new();
    {
        let session = computer.session("Garden Shop", ONE).opens();
        session.push("q");
        computer.answer("q");
        computer.stays_at(0);
    }
    computer.kill();
    for left in ["", "not json"] {
        fs::write(computer.home.0.join("data/wakes.json"), left).unwrap();
        computer.start("", &[]);
        computer.stays_at(0);
        computer.kill();
    }
}

/// A power cut leaves what stood at the end of a message on the board, which no hook waits for any more.
#[test]
fn questions_in_the_chat_wake_after_a_crash_and_none_is_left_that_nobody_waits_for() {
    let computer = Computer::new();
    let mut session = computer.session("Garden Shop", ONE).opens();
    session.push("own");
    let mut asked = Vec::new();
    for (n, question) in ["Shall I use blue?", "Which font shall I take?"]
        .iter()
        .enumerate()
    {
        let mut stop: Value = serde_json::from_str(&session.says("Stop", "")).unwrap();
        stop["last_assistant_message"] = (*question).into();
        stop["prompt_id"] = n.into();
        let mut hook = send(session.hook("/Stop/0/hooks/2"), &stop.to_string());
        computer.until("it is on the board", |c| {
            c.page()["asks"].as_array().unwrap().len() == n + 2
        });
        hook.kill().unwrap();
        hook.wait().unwrap();
        let page = computer.page();
        let mut asks = page["asks"].as_array().unwrap().iter();
        let ask = asks.find(|ask| ask["question"] == *question).unwrap();
        asked.push(ask["id"].as_str().unwrap().to_owned());
    }
    session.lock = None;
    computer.is(&asked[0], "asleep", "");
    computer.answers(&["own", &asked[0]], "a", &["Keelboard-Page: 1"]);
    computer.until("it is awake", |c| c.wakes().len() == 1);
    let woken = computer.wakes().remove(0);
    let prompt = woken.split_once(" --bg ").unwrap().1;
    let mut call: Value = serde_json::from_str(&session.says("UserPromptSubmit", "")).unwrap();
    call["prompt"] = prompt.into();
    given(
        session.hook("/UserPromptSubmit/0/hooks/0"),
        &call.to_string(),
    );
    let page = computer.page();
    let asks = page["asks"].as_array().unwrap();
    let is = |id: &str| asks.iter().find(|ask| ask["id"] == *id).unwrap();
    assert_eq!(
        is(&asked[0])["status"],
        "open",
        "its answer is still to be read"
    );
    assert_eq!(is(&asked[1])["status"], "withdrawn");
    let why = is(&asked[1])["withdrawReason"].as_str().unwrap();
    assert!(why.contains("another answer"), "{why}");
}

/// Claude Code says of one in the background that nobody is there, and it ends its turn as any other.
#[test]
fn a_session_in_the_background_waits_for_its_next_answer_like_any_other() {
    let computer = Computer::new();
    let background = [
        ("CLAUDE_CODE_ENTRYPOINT", "cli"),
        ("CLAUDE_CODE_SESSION_ATTENDED", "0"),
        ("CLAUDE_JOB_DIR", "/jobs/1a6f0c1e"),
    ];
    let session = computer
        .session_with("Garden Shop", ONE, &background)
        .opens();
    assert_eq!(session.push("q")["wakes"], true);
    computer.answer("q");
    assert!(session.hears().unwrap().contains("(q)"));
    // What its shell starts is a script.
    let script = [
        ("CLAUDE_CODE_ENTRYPOINT", "sdk-cli"),
        background[1],
        background[2],
    ];
    let script = computer.session_with("Garden Shop", TWO, &script).opens();
    assert_eq!(script.push("s")["wakes"], Value::Null);
}
