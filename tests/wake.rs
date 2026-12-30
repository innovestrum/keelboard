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

use keelboard::{Access, Role};
use serde_json::{json, Value};

#[path = "common/client.rs"]
mod client;
#[path = "common/computer.rs"]
mod computer;
#[path = "common/owner.rs"]
mod owner;
#[path = "common/temp.rs"]
mod temp;
use client::{open, reply};
use computer::{free_port, given, is_there, send, write_program, Home, PLUGIN};
use owner::Owner;

/// It goes by files in the home folder: those that a test has put there, and `running`, which has those it has begun.
const CLAUDE: &str = r#"#!/bin/sh
was=$([ -e "$HOME/.claude/jobs/$(echo "$2" | cut -c1-8)" ] && echo there)
echo "$PWD|$*" >>"$HOME/called"
case "$1" in
--resume)
    env >"$HOME/env"
    [ ! -e "$HOME/slow" ] || sleep 2
    short=$(echo "$2" | cut -c1-8)
    if [ -e "$HOME/says" ]; then cat "$HOME/says"; [ ! -e "$HOME/fails" ]; exit; fi
    if [ "$4" = --permission-mode ] && [ "$was" ]; then echo "backgrounded · ffffffff"; exit; fi
    echo "{\"sessionId\":\"$2\",\"pid\":7,\"status\":\"busy\",\"kind\":\"background\"}" >>"$HOME/running"
    echo "backgrounded · $short"
    echo "  claude agents             list sessions" ;;
agents) cat "$HOME/agents" 2>/dev/null || echo "[$(paste -sd , "$HOME/running" 2>/dev/null)]" ;;
stop)
    [ ! -e "$HOME/slow-stop" ] || sleep 2
    [ ! -e "$HOME/stop-fails" ] || exit 1
    rm -f "$HOME/agents" "$HOME/running" ;;
rm)
    [ ! -e "$HOME/rm-fails" ] || exit 1
    rm -rf "$HOME/.claude/jobs/$2" ;;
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

const BUSY: &str = r#""kind":"background","status":"busy","state":"working""#;
const IDLE: &str = r#""kind":"background","status":"idle","state":"done""#;
const WAITING: &str = r#""kind":"background","status":"waiting","state":"blocked""#;
const UNWATCHED: &str = r#","unwatched":true"#;
const APP: [(&str, &str); 1] = [("CLAUDE_CODE_ENTRYPOINT", "claude-desktop")];
/// Claude Code says of one in the background that nobody is there.
const BACKGROUND: [(&str, &str); 3] = [
    ("CLAUDE_CODE_ENTRYPOINT", "cli"),
    ("CLAUDE_CODE_SESSION_ATTENDED", "0"),
    ("CLAUDE_JOB_DIR", "/jobs/1a6f0c1e"),
];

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
        self.has_killed_itself();
    }

    fn has_killed_itself(&self) {
        let mut code = None;
        self.until("the board has ended", |c| {
            let mut board = c.board.borrow_mut();
            let ended = board.as_mut().unwrap().try_wait().unwrap();
            code = ended.map(|status| status.code());
            code.is_some()
        });
        assert_eq!(code, Some(Some(137)));
        self.board.take();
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
        self.begins(name, id, env, "startup").0
    }

    /// The same for one that `source` says of how it begins, and what its first hook replies.
    fn begins(
        &self,
        name: &str,
        id: &str,
        env: &[(&str, &str)],
        source: &str,
    ) -> (Session<'_>, Value) {
        let session = Session {
            computer: self,
            folder: self.home.folder(name),
            id: id.into(),
            program: Program::with(&[]),
            mode: "default",
            env: env
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect(),
            lock: None,
        };
        let conversation = session.conversation();
        fs::create_dir_all(conversation.parent().unwrap()).unwrap();
        fs::write(conversation, "{}").unwrap();
        let said = given(session.started(0), &session.says("SessionStart", source)).0;
        if source == "startup" {
            session.is_written_in("Hello");
        }
        (session, said)
    }

    /// What Claude Code says of the session `ONE` in the background: in its list, and in files of its own.
    fn goes_on(&self, listed: &str, process: &str, tasks: u8) {
        let claude = self.home.0.join(".claude");
        for folder in ["sessions", "jobs/1a6f0c1e"] {
            fs::create_dir_all(claude.join(folder)).unwrap();
        }
        let lists = |listed: &str| {
            let listed = format!(r#"[{{"sessionId":"{ONE}","pid":7,{listed}}}]"#);
            // The board can be reading it.
            self.says("agents.new", &listed);
            fs::rename(self.home.0.join("agents.new"), self.home.0.join("agents")).unwrap();
        };
        // Nor may it see one half of this with the other half of what was before.
        let looks = self.calls("agents").len();
        lists(BUSY);
        // Once it asks anew it is through with what it has read, if it looks at all.
        let until = Instant::now() + Duration::from_secs(1);
        while self.calls("agents").len() == looks && Instant::now() < until {
            sleep(Duration::from_millis(10));
        }
        let process = format!(r#"{{"sessionId":"{ONE}"{process}}}"#);
        fs::write(claude.join("sessions/7.json"), process).unwrap();
        let job = json!({
            "inFlight": { "tasks": tasks, "queued": 0, "kinds": [] },
            "respawnFlags": ["--permission-mode", "default", "--model", "haiku"],
        });
        let job = job.to_string();
        fs::write(claude.join("jobs/1a6f0c1e/state.json"), job).unwrap();
        lists(listed);
    }

    /// The copy of a session of the app that an answer to `id` has woken. It has read the answer.
    fn copy_of_app(&self, id: &str) -> Session<'_> {
        // It was open in a terminal before that, which must not count any more.
        drop(self.session("Garden Shop", ONE));
        self.session_with("Garden Shop", ONE, &APP).push(id);
        self.is(id, "asleep", "");
        self.answer(id);
        self.until("it is awake", |c| c.wakes().len() == 1);
        self.goes_on(BUSY, "", 0);
        let copy = self.session_with("Garden Shop", ONE, &BACKGROUND).opens();
        copy.runs(&["read-answers"]);
        self.is(id, "wokenApp", "");
        copy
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

/// In the place of Claude Code: a hook looks how it was started.
struct Program(Child);

impl Program {
    fn with(flags: &[&str]) -> Self {
        let mut program = Command::new("/bin/sh");
        // One more command, or the shell would become it and lose the flags.
        let program = program.args(["-c", "read line; exit", "claude"]);
        Program(program.args(flags).stdin(Stdio::piped()).spawn().unwrap())
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// One of Claude Code, of which only what the plugin does is there.
struct Session<'a> {
    computer: &'a Computer,
    folder: PathBuf,
    id: String,
    program: Program,
    /// Of its permissions, as Claude Code says it.
    mode: &'static str,
    env: Vec<(String, String)>,
    /// Held while it is open, as its MCP server does.
    lock: Option<File>,
}

impl Session<'_> {
    fn conversation(&self) -> PathBuf {
        let projects = self.computer.home.0.join(".claude/projects");
        projects.join("its").join(format!("{}.jsonl", self.id))
    }

    fn record(&self) -> PathBuf {
        let sessions = self.computer.home.0.join(".keelboard/_sessions");
        sessions.join(format!("{}.json", self.program.0.id()))
    }

    fn opens(mut self) -> Self {
        let lock = File::create(self.record().with_extension("lock")).unwrap();
        lock.try_lock().unwrap();
        self.lock = Some(lock);
        self
    }

    fn says(&self, event: &str, source: &str) -> String {
        let mut call = json!({
            "session_id": self.id, "cwd": self.folder, "hook_event_name": event, "source": source,
            "transcript_path": self.conversation(),
        });
        // The first hook isn't told it.
        if event != "SessionStart" {
            call["permission_mode"] = self.mode.into();
        }
        call.to_string()
    }

    fn within(&self, mut command: Command) -> Command {
        command
            .env("CLAUDE_PID", self.program.0.id().to_string())
            // Or it would be the shell.
            .env("CLAUDE_CODE_EXECPATH", "/gone/claude")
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
        let hook = send(self.started(1), &self.says("SessionStart", "resume"));
        within(hook, Duration::from_millis(2500))
    }

    /// Ends its turn with this message.
    fn ends_with(&self, message: &str) {
        let mut stop: Value = serde_json::from_str(&self.says("Stop", "")).unwrap();
        stop["last_assistant_message"] = message.into();
        given(self.hook("/Stop/0/hooks/1"), &stop.to_string());
    }

    /// The hook of a dialog, and what Claude Code tells it.
    fn dialog(&self) -> (Command, String) {
        let option = |label: &str| json!({ "label": label, "description": "" });
        let options = [option("Red"), option("Blue")];
        let mut call: Value = serde_json::from_str(&self.says("PermissionRequest", "")).unwrap();
        call["tool_name"] = "AskUserQuestion".into();
        call["tool_input"] = json!({ "questions": [{ "question": "Which colour?", "header": "B", "options": options }] });
        let hook = self.hook("/PermissionRequest/0/hooks/0");
        (hook, call.to_string())
    }

    /// The same, once its question is on the board, and the id that this has there.
    fn asks_in_a_dialog(&self) -> (Child, String) {
        let (hook, call) = self.dialog();
        (send(hook, &call), self.computer.has_a_dialog())
    }

    /// By the owner, or by what Claude Code takes for them.
    fn is_written_in(&self, text: &str) {
        let mut call: Value = serde_json::from_str(&self.says("UserPromptSubmit", "")).unwrap();
        call["prompt"] = text.into();
        given(self.hook("/UserPromptSubmit/0/hooks/0"), &call.to_string());
    }

    fn push(&self, id: &str) -> Value {
        let ask = json!({ "title": "T; $(touch hit)", "question": "Q?", "options": [{ "key": "a", "label": "A" }] });
        let file = self.computer.home.0.join(format!("{id}.json"));
        fs::write(&file, ask.to_string()).unwrap();
        self.runs(&["create-or-update-ask", id, file.to_str().unwrap()])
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

/// What a hook in the background tells Claude, if it has something by then.
fn within(mut hook: Child, time: Duration) -> Option<String> {
    let until = Instant::now() + time;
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

fn prompt(asks: &str) -> String {
    format!("The owner answered {asks} with read_answers and go on. You are in the background now, and that allows nothing new: commit, push or open a pull request only if you would have done so anyway.")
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
    let expected = format!("{folder}|--resume {ONE} --bg --permission-mode default {call}");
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

/// Two would act on one answer: the one that is being woken with it, and one that the owner has just opened.
#[test]
fn a_new_session_hears_of_an_answer_that_waits_and_not_of_one_that_is_just_waking_its_session() {
    let computer = Computer::new();
    let cli = [("CLAUDE_CODE_ENTRYPOINT", "cli")];
    let editor = [("CLAUDE_CODE_ENTRYPOINT", "claude-vscode")];
    let hears = || {
        let said = computer.begins("Garden Shop", TWO, &cli, "startup").1;
        let told = said["hookSpecificOutput"]["additionalContext"].as_str();
        let ids = told?.split_once("reopened them: ")?.1;
        Some(ids.split_once(". ")?.0.to_owned())
    };
    computer.session("Garden Shop", ONE).push("q");
    assert_eq!(hears(), None, "it waits for the owner");
    computer.says("slow", "");
    computer.answer("q");
    computer.keeps("q", "waking");
    assert_eq!(hears(), None);
    computer.is("q", "woken", "");
    assert_eq!(hears(), None, "it is coming up");
    // It never does, or it has ended without settling.
    computer.end_all();
    assert_eq!(hears().as_deref(), Some("q"));

    let three = "3c8f0c1e-0000-4000-8000-000000000003";
    let session = computer.session_with("Garden Shop", three, &editor);
    session.push("of-the-editor");
    drop(session);
    computer.answer("of-the-editor");
    computer.is("of-the-editor", "cannot", "editor");
    assert_eq!(hears().as_deref(), Some("q, of-the-editor"));
}

#[test]
fn two_sessions_of_two_projects_go_on_each_with_its_own_answers_after_a_restart() {
    let computer = Computer::new();
    for (name, id, asks) in [
        ("Garden Shop", ONE, ["a1", "a2"]),
        ("Café", TWO, ["b1", "b2"]),
    ] {
        let mut session = computer.session(name, id).opens();
        if id == TWO {
            session.mode = "plan";
            session.is_written_in("Only plan it");
        }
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
        wakes.contains(&format!(
            "Garden Shop|--resume {ONE} --bg --permission-mode default {one}"
        )),
        "{wakes}"
    );
    assert!(
        wakes.contains(&format!(
            "Café|--resume {TWO} --bg --permission-mode plan {two}"
        )),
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
    session.runs(&["read-answers"]);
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

/// Also if the answer came first, and the old one was just to be woken with it.
#[test]
fn an_answer_wakes_the_session_that_has_taken_the_ask_and_not_the_one_that_put_it_up() {
    let computer = Computer::new();
    let old = computer.session("Garden Shop", ONE);
    for id in ["answered", "open", "put-off"] {
        old.push(id);
    }
    old.ends_with("Shall I use blue?");
    computer.answers(&["put-off"], "later", &["Keelboard-Page: 1"]);
    computer.kill();
    computer.start("hold", &[]);
    computer.answer("answered");
    computer.keeps("answered", "due");
    computer.is("answered", "waking", "");
    {
        let new = computer.session("Garden Shop", TWO).opens();
        let took = new.runs(&["take-over-asks"]);
        assert_eq!(took["yours"].as_array().unwrap().len(), 3, "{took}");
        assert!(new.hears().unwrap().contains("(answered)"));
    }
    computer.kill();
    computer.start("", &[]);
    computer.stays_at(0);
    computer.is("answered", "", "");
    for id in ["open", "put-off"] {
        computer.is(id, "asleep", "");
    }
    computer.answers(&["open", "put-off"], "a", &["Keelboard-Page: 1"]);
    computer.until("it is awake", |c| c.wakes().len() == 1);
    let wakes = computer.wakes();
    assert!(
        wakes[0].contains(&format!("--resume {TWO} ")) && wakes[0].contains("2 of your asks"),
        "{wakes:?}"
    );
    computer.is("open", "woken", "");
    computer.stays_at(1);
}

/// It is the old one that was woken, and the ask is no longer that one's.
#[test]
fn the_page_says_of_an_ask_that_was_taken_nothing_about_the_wake_of_the_old_session() {
    let computer = Computer::new();
    computer.session("Garden Shop", ONE).push("q");
    computer.answer("q");
    computer.is("q", "woken", "");
    let new = computer.session("Garden Shop", TWO).opens();
    new.runs(&["take-over-asks", "q"]);
    computer.is("q", "", "");
    assert!(new.hears().unwrap().contains("(q)"));
    computer.stays_at(1);
}

/// It is no answer. Theirs wakes the session as always.
#[test]
fn a_later_that_an_agent_brought_from_the_chat_wakes_no_closed_session() {
    let computer = Computer::new();
    let session = computer.session("Garden Shop", ONE);
    session.push("q");
    let said = session.runs(&[
        "relay-owner-words",
        "q",
        "--version=1",
        "--later",
        "--quote=Tomorrow",
    ]);
    assert_eq!(said["state"], "later");
    drop(session);
    computer.stays_at(0);
    computer.is("q", "asleep", "");
    computer.answer("q");
    computer.is("q", "woken", "");
    computer.stays_at(1);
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
    session.runs(&["read-answers"]);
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
fn a_session_of_an_editor_is_the_owners_to_open_and_a_script_is_nobodys() {
    let computer = Computer::new();
    for (n, (from, state, why)) in [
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

/// It ends its turn as any other.
#[test]
fn a_session_in_the_background_waits_for_its_next_answer_like_any_other() {
    let computer = Computer::new();
    let session = computer
        .session_with("Garden Shop", ONE, &BACKGROUND)
        .opens();
    assert_eq!(session.push("q")["wakes"], true);
    computer.answer("q");
    assert!(session.hears().unwrap().contains("(q)"));
    // What its shell starts is a script.
    let script = [
        ("CLAUDE_CODE_ENTRYPOINT", "sdk-cli"),
        BACKGROUND[1],
        BACKGROUND[2],
    ];
    let script = computer.session_with("Garden Shop", TWO, &script).opens();
    assert_eq!(script.push("s")["wakes"], Value::Null);
}

// ---- what its session has asked in the chat, once that is closed ----

impl Computer {
    /// The id of its question, once it is there.
    fn has_a_dialog(&self) -> String {
        let mut own = None;
        self.until("it is on the board", |c| {
            let page = c.page();
            let mut asks = page["asks"].as_array().unwrap().iter();
            let ask = asks.find(|ask| ask["refs"]["call"].is_string());
            let id = ask.and_then(|ask| ask["id"].as_str()?.split_once(':'));
            own = id.map(|(_, id)| id.to_owned());
            own.is_some()
        });
        own.unwrap()
    }

    fn status(&self, id: &str) -> String {
        let page = self.page();
        let mut asks = page["asks"].as_array().unwrap().iter();
        let ask = asks.find(|ask| ask["id"].as_str().unwrap().ends_with(id));
        ask.unwrap()["status"].as_str().unwrap().into()
    }
}

/// As Claude Code ends its hooks when it is closed.
fn ends(mut hook: Child) {
    let pid = hook.id().to_string();
    assert!(Command::new("kill").arg(&pid).status().unwrap().success());
    assert_eq!(hook.wait().unwrap().code(), Some(0));
}

/// The button leads there still, and what the owner has to do for it is still to be done.
#[test]
fn a_session_that_is_closed_goes_on_waiting_in_its_chat() {
    let computer = Computer::new();
    let session = computer.session_with("Garden Shop", ONE, &[APP[0], (HOST, IN_APP)]);
    session.opens().ends_with("Have you signed in?");
    let terminal = [("CLAUDE_CODE_ENTRYPOINT", "cli")];
    let terminal = computer.session_with("Garden Shop", TWO, &terminal);
    terminal.opens().ends_with("Have you typed it in?");
    // The computer is started again.
    computer.kill();
    computer.start("", &[]);
    // The board looks every three seconds here at what it knows of sessions.
    sleep(Duration::from_secs(4));
    let page = computer.page();
    let ways = [0, 1].map(|n| page["inChat"][n]["appSession"].clone());
    assert_eq!(ways, [json!(IN_APP), Value::Null], "{page}");
    assert_eq!(page["asks"], json!([]));
}

#[test]
fn a_dialog_goes_with_its_session_also_if_that_can_be_woken() {
    let computer = Computer::new();
    let session = computer.session("Garden Shop", ONE).opens();
    let (hook, id) = session.asks_in_a_dialog();
    ends(hook);
    assert_eq!(computer.status(&id), "withdrawn");
}

/// The hook sees only after up to a second that Claude Code is gone, and what it locks then nobody would hear.
#[test]
fn an_answer_in_the_moment_after_a_crash_wakes_the_session() {
    let computer = Computer::new();
    let mut session = computer.session("Garden Shop", ONE).opens();
    let (line, call) = session.dialog();
    let mut claude = Command::new("/bin/sh");
    claude
        .args(["-c", r#"exec 3<&0; /bin/sh -c "$1" <&3 & wait"#, "sh"])
        .arg(line.get_args().nth(1).unwrap())
        .current_dir(line.get_current_dir().unwrap())
        .env_clear()
        .envs(line.get_envs().filter_map(|(k, v)| Some((k, v?))))
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut claude = send(claude, &call);
    let id = computer.has_a_dialog();
    // It waits by now, so that an answer reaches it at once.
    sleep(QUIET);
    claude.kill().unwrap();
    claude.wait().unwrap();
    session.lock = None;
    computer.answer(&id);
    computer.until("it is awake", |c| c.wakes().len() == 1);
    assert_eq!(computer.status(&id), "open", "the session settles it");
}

// ---- the desktop app (#216) ----

#[test]
fn a_session_of_the_app_goes_on_in_the_background_and_its_copy_ends_once_nothing_runs_there() {
    let computer = Computer::new();
    let mut copy = computer.copy_of_app("q");
    let wake = &computer.wakes()[0];
    assert!(wake.contains(&format!("--resume {ONE} --bg ")), "{wake}");
    for (listed, process, tasks, why) in [
        (BUSY, UNWATCHED, 0, "in the middle of its turn"),
        (IDLE, UNWATCHED, 1, "it has planned something"),
        (WAITING, UNWATCHED, 1, "a command runs beside the prompt"),
        (IDLE, "", 0, "a terminal shows it"),
        (IDLE, r#","unwatched":false"#, 0, "a terminal shows it"),
        (
            r#""kind":"interactive","status":"idle""#,
            UNWATCHED,
            0,
            "it isn't in the background",
        ),
        (r#""kind":"background""#, UNWATCHED, 0, "it isn't said"),
    ] {
        computer.goes_on(listed, process, tasks);
        sleep(QUIET);
        assert_eq!(computer.calls("stop"), [""; 0], "{why}");
    }
    let job = computer.home.0.join(".claude/jobs/1a6f0c1e/state.json");
    computer.goes_on(IDLE, UNWATCHED, 1);
    fs::write(&job, r#"{"another":"shape"}"#).unwrap();
    sleep(QUIET);
    assert_eq!(computer.calls("stop"), [""; 0], "it can't be known");
    assert_eq!(computer.shown("q").0, "wokenApp");

    computer.goes_on(IDLE, UNWATCHED, 0);
    computer.until("it is ended", |c| c.calls("stop 1a6f0c1e").len() == 1);
    copy.lock = None;
    computer.is("q", "ended", "");
    computer.until("it is written down", |c| {
        let kept = fs::read_to_string(c.home.0.join("data/wakes.json")).unwrap();
        !kept.contains("copies")
    });
    assert_eq!(
        computer.calls("rm"),
        [""; 0],
        "its worktree is still needed"
    );
    computer.stays_at(1);
    assert_eq!(computer.calls("stop").len(), 1);
    // The owner looks at it there, and closes it.
    drop(
        computer
            .begins("Garden Shop", ONE, &APP, "resume")
            .0
            .opens(),
    );
    computer.is("q", "", "");
}

#[test]
fn a_copy_that_waits_for_a_permission_is_ended_and_the_page_says_so_until_the_owner_was_there() {
    let computer = Computer::new();
    let mut copy = computer.copy_of_app("q");
    computer.goes_on(WAITING, "", 0);
    computer.is("q", "needsOwner", "");
    computer.goes_on(WAITING, UNWATCHED, 0);
    computer.until("it is ended", |c| c.calls("stop").len() == 1);
    copy.lock = None;
    computer.is("q", "endedForOwner", "");
    computer.kill();
    computer.start("", &[]);
    computer.is("q", "endedForOwner", "");
    let (session, said) = computer.begins("Garden Shop", ONE, &APP, "resume");
    assert_eq!(said, Value::Null, "it has the answer");
    let session = session.opens();
    computer.is("q", "endedForOwner", "");
    session.is_written_in("go on");
    computer.is("q", "", "");
    computer.stays_at(1);
}

/// Also if it has settled all that it was woken with, and so nothing on the page is about it any more.
#[test]
fn a_board_that_is_killed_before_it_has_ended_a_copy_leaves_that_to_the_next_one() {
    for step in ["kill:ending", "kill:ended"] {
        let computer = Computer::new();
        let mut copy = computer.copy_of_app("q");
        copy.push("later");
        computer.kill();
        computer.start(step, &[]);
        copy.runs(&["settle-answer", "q", "--answer", "1", "--record", "done"]);
        computer.goes_on(IDLE, UNWATCHED, 0);
        computer.has_killed_itself();
        let stops = usize::from(step == "kill:ended");
        assert_eq!(computer.calls("stop").len(), stops);
        computer.start("", &[]);
        computer.until("it is ended", |c| c.calls("stop").len() == 1);
        copy.lock = None;
        // What comes next is a wake of its own.
        computer.answer("later");
        computer.until("it is woken again", |c| c.wakes().len() == 2);
        computer.stays_at(2);
        assert!(computer.wakes()[1].contains("your ask later on the board"));
        assert_eq!(computer.calls("stop").len(), 1, "{step}");
    }
}

#[test]
fn an_answer_that_comes_while_the_board_ends_a_copy_is_the_next_wake_and_no_hook_takes_it() {
    let computer = Computer::new();
    let mut copy = computer.copy_of_app("q");
    copy.push("next");
    computer.says("slow-stop", "");
    // It was woken so long ago that nothing is kept for one that is just coming up.
    sleep(Duration::from_millis(3200));
    let mut hook = send(copy.started(1), &copy.says("SessionStart", "resume"));
    computer.goes_on(IDLE, UNWATCHED, 0);
    computer.until("it is being ended", |c| c.calls("stop").len() == 1);
    computer.answer("next");
    computer.until("it has ended", |c| !c.home.0.join("agents").exists());
    assert_eq!(hook.try_wait().unwrap(), None, "the hook has taken it");
    hook.kill().unwrap();
    hook.wait().unwrap();
    copy.lock = None;
    computer.until("it is woken again", |c| c.wakes().len() == 2);
    computer.stays_at(2);
    assert!(computer.wakes()[1].contains("your ask next on the board"));
    assert_eq!(computer.session("Garden Shop", ONE).hears(), None);
}

/// Claude Code begins the turn a moment after the hook has ended.
#[test]
fn a_copy_is_not_ended_right_after_its_hook_has_taken_an_answer() {
    let computer = Computer::new();
    let copy = computer.copy_of_app("q");
    copy.push("next");
    computer.answer("next");
    assert!(copy.hears().unwrap().contains("(next)"));
    computer.goes_on(IDLE, UNWATCHED, 0);
    sleep(2 * QUIET);
    assert_eq!(computer.calls("stop"), [""; 0]);
    computer.stays_at(1);
}

#[test]
fn a_copy_that_cannot_be_ended_is_tried_again() {
    let computer = Computer::new();
    let mut copy = computer.copy_of_app("q");
    computer.says("stop-fails", "");
    computer.goes_on(IDLE, UNWATCHED, 0);
    computer.until("it is tried again", |c| c.calls("stop").len() > 2);
    assert_eq!(computer.shown("q").0, "wokenApp");
    // Meanwhile its hook has what comes.
    copy.push("next");
    computer.answer("next");
    computer.until("its hook has it", |_| {
        copy.hears().is_some_and(|heard| heard.contains("(next)"))
    });
    fs::remove_file(computer.home.0.join("stop-fails")).unwrap();
    computer.until("it is ended", |c| !c.home.0.join("agents").exists());
    copy.lock = None;
    computer.is("q", "ended", "");
    computer.stays_at(1);
}

/// Claude Code keeps what a hook brings to such a session until somebody writes in it.
#[test]
fn a_session_that_was_only_opened_in_the_app_gets_its_answer_with_the_first_word() {
    let computer = Computer::new();
    computer.session_with("Garden Shop", ONE, &APP).push("q");
    let (session, said) = computer.begins("Garden Shop", ONE, &APP, "resume");
    assert_eq!(said, Value::Null, "there is no answer yet");
    let session = session.opens();
    computer.is("q", "cannot", "untouched");
    computer.answer("q");
    assert_eq!(session.hears(), None);
    computer.is("q", "cannot", "untouched");
    session.is_written_in("go on");
    computer.is("q", "", "");
    assert!(session.hears().unwrap().contains("(q)"));
    computer.stays_at(0);
}

#[test]
fn a_session_that_was_only_opened_in_the_app_is_woken_if_it_is_closed_without_a_word() {
    let computer = Computer::new();
    computer.session_with("Garden Shop", ONE, &APP).push("q");
    let session = computer
        .begins("Garden Shop", ONE, &APP, "resume")
        .0
        .opens();
    computer.answer("q");
    computer.keeps("q", "due");
    computer.stays_at(0);
    computer.is("q", "cannot", "untouched");
    drop(session);
    computer.until("it is awake", |c| c.wakes().len() == 1);
    computer.stays_at(1);
}

/// Such as one that Claude Code begins by itself, with no word that a hook hears of.
#[test]
fn a_session_that_was_only_opened_and_has_had_a_turn_gets_its_answer() {
    let computer = Computer::new();
    computer.session_with("Garden Shop", ONE, &APP).push("q");
    let session = computer.begins("Garden Shop", ONE, &APP, "resume").0;
    let session = session.opens();
    computer.answer("q");
    assert_eq!(session.hears(), None);
    given(session.hook("/Stop/0/hooks/0"), &session.says("Stop", ""));
    assert!(session.hears().unwrap().contains("(q)"));
}

#[test]
fn a_copy_that_no_program_is_left_for_holds_back_no_answer() {
    let computer = Computer::new();
    let mut copy = computer.copy_of_app("q");
    copy.push("next");
    let (program, away) = (
        computer.home.0.join(".local/bin/claude"),
        computer.home.0.join("away"),
    );
    let has_copy = || {
        let kept = fs::read_to_string(computer.home.0.join("data/wakes.json")).unwrap();
        kept.contains("copies")
    };
    // An update puts another one in its place, and that more than once: each time counts for itself.
    for _ in 0..3 {
        fs::rename(&program, &away).unwrap();
        sleep(QUIET);
        fs::rename(&away, &program).unwrap();
        let looks = computer.calls("agents").len();
        computer.until("it is looked at again", |c| {
            c.calls("agents").len() > looks + 1
        });
    }
    assert!(has_copy(), "it is still to be ended");

    fs::rename(&program, &away).unwrap();
    copy.lock = None;
    computer.answer("next");
    computer.keeps("next", "due");
    computer.is("next", "cannot", "noProgramApp");
    assert!(!has_copy());
}

/// The hook that put it up and waited for its answer has ended with the copy.
#[test]
fn a_dialog_that_a_copy_has_left_brings_its_answer_also_to_a_session_that_does_not_wake() {
    for is_answered_first in [false, true] {
        let computer = Computer::new();
        let mut copy = computer.copy_of_app("q");
        let (hook, id) = copy.asks_in_a_dialog();
        copy.ends_with("Have you signed in?");
        computer.goes_on(IDLE, UNWATCHED, 0);
        computer.until("the copy is ended", |c| c.calls("stop").len() == 1);
        ends(hook);
        copy.lock = None;
        drop(copy);
        computer.is("q", "ended", "");
        let page = computer.page();
        assert_eq!(page["inChat"][0]["question"], "Have you signed in?");
        if is_answered_first {
            computer.says("fails", "");
            computer.says("says", "Something else.");
            computer.answer(&id);
            computer.is(&id, "cannot", "app");
        }
        let (session, said) = computer.begins("Garden Shop", ONE, &APP, "resume");
        let session = session.opens();
        let waits = send(session.started(1), &session.says("SessionStart", "resume"));
        sleep(QUIET);
        if is_answered_first {
            let first = &said["hookSpecificOutput"]["initialUserMessage"];
            assert!(first.as_str().unwrap().contains(&id), "{said}");
        } else {
            computer.answer(&id);
            sleep(QUIET);
        }
        session.is_written_in("go on");
        assert!(within(waits, SOON).unwrap().contains(&id));
    }
}

/// It would settle the ask, and nobody would hear of the answer.
#[test]
fn the_hook_of_a_dialog_takes_no_answer_while_its_copy_is_ended() {
    let computer = Computer::new();
    let mut copy = computer.copy_of_app("q");
    let (mut hook, id) = copy.asks_in_a_dialog();
    computer.says("slow-stop", "");
    computer.goes_on(IDLE, UNWATCHED, 0);
    computer.until("it is being ended", |c| c.calls("stop").len() == 1);
    computer.answer(&id);
    computer.until("it has ended", |c| !c.home.0.join("agents").exists());
    assert_eq!(hook.try_wait().unwrap(), None, "the hook has taken it");
    hook.kill().unwrap();
    hook.wait().unwrap();
    copy.lock = None;
    computer.until("it is woken again", |c| c.wakes().len() == 2);
    assert!(computer.wakes()[1].contains(&format!("your ask {id} on the board")));
}

#[test]
fn a_session_that_is_opened_in_the_app_with_an_answer_waiting_goes_on_by_itself() {
    let computer = Computer::new();
    computer.kill();
    computer.start("", &[("KEELBOARD_WAKE", "off")]);
    let session = computer.session_with("Garden Shop", ONE, &APP);
    session.push("q");
    computer.is("q", "", "");
    computer.answer("q");
    computer.stays_at(0);
    let first = |env: &[(&str, &str)]| {
        let (session, said) = computer.begins("Garden Shop", ONE, env, "resume");
        let first = said["hookSpecificOutput"]["initialUserMessage"].clone();
        (session, first)
    };
    let in_terminal = first(&[("CLAUDE_CODE_ENTRYPOINT", "cli")]).1;
    assert_eq!(in_terminal, Value::Null, "its hook does it there");
    let (session, said) = first(&APP);
    let message =
        "The owner answered your ask q on the board. Read it with read_answers and go on.";
    assert_eq!(said, message);
    session.is_written_in(message);
    session.runs(&["read-answers"]);
    assert_eq!(session.hears(), None, "once is enough");
    assert_eq!(first(&APP).1, Value::Null);
}

#[test]
fn the_page_says_of_a_session_of_the_app_what_to_do_there_when_it_does_not_wake() {
    let computer = Computer::new();
    let session = computer.session_with("Garden Shop", ONE, &APP);
    session.push("q");
    computer.says("fails", "");
    for (says, why) in [
        (
            "Workspace not trusted. Run `claude` in /w once.",
            "trustApp",
        ),
        (
            "--bg with bypassPermissions requires accepting the disclaimer first.",
            "rightsApp",
        ),
        (
            "'--bg' is disabled by the 'disableAgentView' setting.",
            "offApp",
        ),
        ("Something else.", "app"),
    ] {
        computer.says("says", says);
        computer.answer("q");
        computer.is("q", "cannot", why);
    }
    for file in ["fails", "says"] {
        fs::remove_file(computer.home.0.join(file)).unwrap();
    }
    computer.says("signed-out", "");
    computer.goes_on(
        r#""kind":"background","status":"idle","state":"blocked""#,
        "",
        0,
    );
    let agents = computer.home.0.join("agents");
    fs::rename(&agents, computer.home.0.join("listed")).unwrap();
    let wakes = computer.wakes().len();
    computer.answer("q");
    computer.until("it begins", |c| c.wakes().len() > wakes);
    fs::rename(computer.home.0.join("listed"), &agents).unwrap();
    computer.is("q", "cannot", "signedOutApp");
    assert_eq!(computer.calls("stop").len(), 1);

    let program = computer.home.0.join(".local/bin/claude");
    fs::rename(&program, computer.home.0.join("away")).unwrap();
    session.push("q2");
    computer.is("q2", "cannot", "noProgramApp");
    // The app has one of its own, which a hook has written down.
    let record: Value = serde_json::from_slice(&fs::read(session.record()).unwrap()).unwrap();
    let mut record = record;
    record["again"]["program"] = computer.home.0.join("away").to_str().unwrap().into();
    fs::write(session.record(), record.to_string()).unwrap();
    computer.is("q2", "asleep", "");
}

// ---- the rights and the conversation that it had (#216) ----

impl Computer {
    /// What Claude Code keeps of `ONE` once it was in the background.
    fn keeps_a_job(&self, flags: &[&str], worktree: Option<&str>) {
        let job = self.home.0.join(".claude/jobs/1a6f0c1e");
        fs::create_dir_all(&job).unwrap();
        let kept = json!({ "respawnFlags": flags, "worktreePath": worktree });
        fs::write(job.join("state.json"), kept.to_string()).unwrap();
    }

    /// The session in the background has ended, and no board has it down as one to end.
    fn closes_the_copy(&self) {
        self.kill();
        let kept = self.home.0.join("data/wakes.json");
        let mut all: Value = serde_json::from_slice(&fs::read(&kept).unwrap()).unwrap();
        all["copies"] = json!([]);
        fs::write(&kept, all.to_string()).unwrap();
        fs::remove_file(self.home.0.join("running")).unwrap();
        // This one doesn't think either that it is just coming up.
        self.start("", &[]);
    }

    /// The flags that the last wake has said beside those of each wake.
    fn flags_said(&self) -> String {
        let wakes = self.wakes();
        let (_, said) = wakes.last().unwrap().split_once(" --bg ").unwrap();
        said.split_once("The owner answered").unwrap().0.into()
    }

    /// The mode that the last wake has said, if any.
    fn mode_said(&self) -> Option<String> {
        let wakes = self.wakes();
        let (_, said) = wakes.last().unwrap().split_once("--permission-mode ")?;
        said.split(' ').next().map(Into::into)
    }
}

/// `claude --bg` goes by the owner's settings, which may allow anything.
#[test]
fn a_session_goes_on_in_the_mode_that_it_had_last() {
    const TERMINAL: [(&str, &str); 1] = [("CLAUDE_CODE_ENTRYPOINT", "cli")];
    for (env, mode) in [
        (APP, "plan"),
        (APP, "acceptEdits"),
        (APP, "auto"),
        (APP, "dontAsk"),
        (APP, "bypassPermissions"),
        (TERMINAL, "plan"),
        (TERMINAL, "bypassPermissions"),
    ] {
        let computer = Computer::new();
        let mut session = computer.session_with("Garden Shop", ONE, &env);
        session.push("q");
        // The owner changes it in the middle, and the end of the turn is the first to say so.
        session.mode = mode;
        given(session.hook("/Stop/0/hooks/0"), &session.says("Stop", ""));
        // Opened once more, and closed without a word.
        given(session.started(0), &session.says("SessionStart", "resume"));
        computer.answer("q");
        computer.until("it begins", |c| c.wakes().len() == 1);
        assert_eq!(computer.mode_said().as_deref(), Some(mode));
    }
}

/// The turn began in another one, and is closed before its end.
#[test]
fn a_mode_that_is_changed_in_the_middle_of_a_turn_counts_and_that_of_a_subagent_does_not() {
    let computer = Computer::new();
    let mut session = computer.session_with("Garden Shop", ONE, &APP);
    let mode = |session: &Session| {
        let record = fs::read(session.record()).unwrap();
        let record: Value = serde_json::from_slice(&record).unwrap();
        record["again"]["mode"].as_str().unwrap().to_owned()
    };
    session.mode = "bypassPermissions";
    session.is_written_in("Go on");
    assert_eq!(mode(&session), "bypassPermissions");
    session.mode = "default";
    let mut dialog: Value = serde_json::from_str(&session.says("PermissionRequest", "")).unwrap();
    dialog["tool_name"] = "AskUserQuestion".into();
    dialog["tool_input"] = json!({ "questions": [{
        "question": "Which?", "header": "H", "multiSelect": false,
        "options": [{ "label": "A", "description": "" }, { "label": "B", "description": "" }],
    }] });
    let asks = |session: &Session, dialog: &Value, n: usize| {
        let hook = session.hook("/PermissionRequest/0/hooks/0");
        let mut hook = send(hook, &dialog.to_string());
        computer.until("it is on the board", |c| {
            c.page()["asks"].as_array().unwrap().len() == n
        });
        hook.kill().unwrap();
        hook.wait().unwrap();
    };
    asks(&session, &dialog, 1);
    assert_eq!(mode(&session), "default");

    dialog["permission_mode"] = "bypassPermissions".into();
    dialog["agent_id"] = "a1".into();
    dialog["tool_input"]["questions"][0]["question"] = "And which now?".into();
    asks(&session, &dialog, 2);
    assert_eq!(mode(&session), "default");

    session.mode = "plan";
    let end = session.says("Interrupt", "");
    given(session.hook("/Interrupt/0/hooks/0"), &end);
    assert_eq!(mode(&session), "plan");
}

#[test]
fn a_session_whose_mode_nobody_can_say_does_not_wake() {
    let computer = Computer::new();
    let mut session = computer.session_with("Garden Shop", ONE, &APP);
    session.push("q");
    computer.is("q", "asleep", "");
    // A later Claude Code may have one more, and what was known before isn't true any longer.
    session.mode = "everything --dangerously-skip-permissions";
    session.is_written_in("Go on");
    computer.is("q", "cannot", "rightsApp");
    // Written down by a program that knew nothing of it.
    session.mode = "plan";
    session.is_written_in("Go on");
    computer.is("q", "asleep", "");
    let mut record: Value = serde_json::from_slice(&fs::read(session.record()).unwrap()).unwrap();
    assert_eq!(record["again"]["mode"], "plan");
    record["again"].as_object_mut().unwrap().remove("mode");
    fs::write(session.record(), record.to_string()).unwrap();
    computer.is("q", "cannot", "rightsApp");
    computer.answer("q");
    computer.stays_at(0);
    computer.is("q", "cannot", "rightsApp");
}

/// Claude Code goes on with the flags that it keeps, and begins a copy by another id if it is given any.
#[test]
fn a_session_that_was_in_the_background_goes_on_in_its_own_mode_and_not_in_the_one_kept_there() {
    let computer = Computer::new();
    let session = computer.session_with("Garden Shop", ONE, &APP);
    let wakes = |ask: &str, removed: usize, said: Option<&str>| {
        session.push(ask);
        let wakes = computer.wakes().len();
        computer.answer(ask);
        computer.until("it begins", |c| c.wakes().len() > wakes);
        computer.is(ask, "wokenApp", "");
        assert_eq!(computer.calls("rm 1a6f0c1e").len(), removed, "{ask}");
        assert_eq!(computer.mode_said().as_deref(), said, "{ask}");
        computer.closes_the_copy();
    };
    computer.keeps_a_job(&["--permission-mode", "default"], Some("/w"));
    wakes("same", 0, None);
    computer.keeps_a_job(&["--permission-mode", "bypassPermissions"], None);
    wakes("another", 1, Some("default"));
    // From an older board, which gave none.
    computer.keeps_a_job(&["--model", "haiku"], None);
    wakes("none", 2, Some("default"));

    // With the job Claude Code would delete the worktree, or lose what else was taken away from the session.
    session.push("q");
    computer.is("q", "asleep", "");
    for (flags, worktree) in [
        (&["--permission-mode", "auto"][..], Some("/w")),
        (&["--permission-mode", "auto", "--tools", "Read"], None),
    ] {
        computer.keeps_a_job(flags, worktree);
        computer.is("q", "cannot", "rightsApp");
    }
    // Nor is there a word of what can't be read, or can't be taken away.
    let job = computer.home.0.join(".claude/jobs/1a6f0c1e/state.json");
    fs::write(&job, "{").unwrap();
    computer.is("q", "cannot", "rightsApp");
    computer.keeps_a_job(&["--permission-mode", "auto"], None);
    computer.says("rm-fails", "");
    let begun = computer.wakes().len();
    computer.answer("q");
    computer.is("q", "cannot", "rightsApp");
    computer.stays_at(begun);
}

/// Else Claude Code has it move into a worktree before it edits, and the app goes on in another file (#226). Claude
/// Code keeps the flags with the session, and begins a copy if it is given any again.
#[test]
fn a_session_of_the_app_edits_in_its_own_folder_at_each_answer_and_one_of_the_terminal_does_not() {
    const IN_PLACE: &str =
        r#"--permission-mode default --settings {"worktree":{"bgIsolation":"none"}} "#;
    let computer = Computer::new();
    let wakes = |session: &Session, ask: &str, removed: usize| {
        session.push(ask);
        computer.is(ask, "asleep", "");
        let wakes = computer.wakes().len();
        computer.answer(ask);
        computer.until("it begins", |c| c.wakes().len() > wakes);
        computer.keeps(ask, "woken");
        assert_eq!(computer.calls("rm 1a6f0c1e").len(), removed, "{ask}");
        let said = computer.flags_said();
        if !said.is_empty() {
            let kept: Vec<_> = said.split_whitespace().collect();
            computer.keeps_a_job(&[&kept[..], &["--model", "haiku"]].concat(), None);
        }
        computer.closes_the_copy();
        said
    };
    let app = computer.session_with("Garden Shop", ONE, &APP);
    assert_eq!(wakes(&app, "first", 0), IN_PLACE);
    assert_eq!(wakes(&app, "second", 0), "");
    assert_eq!(wakes(&app, "third", 0), "");
    // What an older board has left with the session.
    computer.keeps_a_job(&["--permission-mode", "default"], None);
    assert_eq!(wakes(&app, "after-an-update", 1), IN_PLACE);
    assert_eq!(wakes(&app, "and-then", 1), "");
    drop(app);

    // The owner goes on with the same one in a terminal.
    let terminal = computer.session("Garden Shop", ONE);
    let own = "--permission-mode default ";
    assert_eq!(wakes(&terminal, "in-a-terminal", 2), own);
    assert_eq!(wakes(&terminal, "and-again", 2), "");
}

/// Claude Code keeps none of these with the conversation, so in the background it could do more.
#[test]
fn a_session_that_was_started_with_a_flag_that_limits_it_does_not_wake() {
    let computer = Computer::new();
    let mut session = computer.session("Garden Shop", ONE);
    session.push("q");
    let mut opens = |flags: &[&str], state: &str, why: &str| {
        session.program = Program::with(flags);
        given(session.started(0), &session.says("SessionStart", "resume"));
        session.is_written_in("Hello");
        computer.is("q", state, why);
    };
    opens(&["--disallowedTools", "Bash"], "cannot", "rights");
    opens(&["--settings=/x.json"], "cannot", "rights");
    opens(&["--model", "haiku"], "asleep", "");
    // These ran already when the plugin came, so no hook has seen their start.
    let mut ran = |flags: &[&str], state: &str, why: &str| {
        let sessions = session.record().parent().unwrap().to_owned();
        for file in fs::read_dir(sessions).unwrap() {
            fs::remove_file(file.unwrap().path()).unwrap();
        }
        session.program = Program::with(flags);
        given(session.hook("/Stop/0/hooks/0"), &session.says("Stop", ""));
        computer.is("q", state, why);
    };
    ran(&["--tools", "Read"], "cannot", "rights");
    ran(&[], "asleep", "");
    // Nor could anybody say how it was started.
    let mut record: Value = serde_json::from_slice(&fs::read(session.record()).unwrap()).unwrap();
    assert_eq!(record["again"]["is_limited"].take(), false);
    fs::write(session.record(), record.to_string()).unwrap();
    computer.is("q", "cannot", "rights");
    computer.answer("q");
    computer.stays_at(0);
}

/// It went into a worktree in the background, and the app went on in the file that it had.
#[test]
fn a_session_with_two_conversations_does_not_wake() {
    let computer = Computer::new();
    let session = computer.session_with("Garden Shop", ONE, &APP);
    session.push("q");
    let own = session.conversation();
    let projects = own.parent().unwrap().parent().unwrap();
    let worktree = projects.join("its--claude-worktrees-w");
    fs::create_dir(&worktree).unwrap();
    let other = worktree.join(own.file_name().unwrap());
    // It has only moved, and its hook had no time to say so.
    fs::rename(&own, &other).unwrap();
    computer.is("q", "asleep", "");
    fs::copy(&other, &own).unwrap();
    computer.is("q", "cannot", "twofoldApp");
    computer.answer("q");
    computer.stays_at(0);
    computer.is("q", "cannot", "twofoldApp");
}

// ---- the way from an ask to its session in the app (ADR-0031) ----

const HOST: &str = "CLAUDE_CODE_HOST_SESSION_ID";
const IN_APP: &str = "local_0a0f0c1e-0000-4000-8000-00000000000a";
const ELSEWHERE: &str = "local_0b0f0c1e-0000-4000-8000-00000000000b";

/// By what the page makes its link to the session of this ask.
fn way_to(page: &Value, id: &str) -> Option<String> {
    let mut asks = page["asks"].as_array().unwrap().iter();
    let ask = asks.find(|ask| ask["id"].as_str().unwrap().ends_with(id));
    let way = ask
        .unwrap_or_else(|| panic!("no {id}: {page}"))
        .get("appSession");
    way.map(|way| way.as_str().unwrap().to_owned())
}

impl Computer {
    fn way_to(&self, id: &str) -> Option<String> {
        way_to(&self.page(), id)
    }
}

#[test]
fn an_ask_of_a_session_of_the_app_has_the_way_there_whatever_put_it_up() {
    let computer = Computer::new();
    let env = [APP[0], (HOST, IN_APP)];
    let session = computer.session_with("Garden Shop", ONE, &env).opens();
    session.ends_with("Have you signed in?");
    session.push("pushed");
    let grid = computer.home.0.join("grid.html");
    let example = r#"<script type="application/json" id="example">{}</script>"#;
    fs::write(&grid, format!("<title>A grid</title>{example}")).unwrap();
    let proposed = session.runs(&["manage-templates", "save", "grid", grid.to_str().unwrap()]);
    let rule = session.runs(&["rule", "set", "Ask me about money."]);
    let (mut dialog, _) = session.asks_in_a_dialog();
    computer.until("all are up", |c| {
        c.page()["asks"].as_array().unwrap().len() == 4
    });
    let page = computer.page();
    let asks = page["asks"].as_array().unwrap().iter();
    for ask in asks.chain(page["inChat"].as_array().unwrap()) {
        assert_eq!(ask["appSession"], IN_APP, "{ask}");
    }
    assert_eq!(page["inChat"].as_array().unwrap().len(), 1);
    let [template, rule] = [&proposed, &rule].map(|said| said["ask"].as_str().unwrap());
    for id in ["pushed", template, rule] {
        assert_eq!(way_to(&page, id).as_deref(), Some(IN_APP), "{id}");
    }
    dialog.kill().unwrap();
    dialog.wait().unwrap();
}

#[test]
fn an_ask_has_no_way_to_a_session_that_the_app_does_not_show() {
    let computer = Computer::new();
    let long = format!("{IN_APP}0");
    let app = APP[0];
    let cases: [(&str, &[(&str, &str)]); 9] = [
        // Whatever the variable says, the app hasn't started it.
        (
            "terminal",
            &[("CLAUDE_CODE_ENTRYPOINT", "cli"), (HOST, IN_APP)],
        ),
        (
            "script",
            &[app, (HOST, IN_APP), ("CLAUDE_CODE_SESSION_ATTENDED", "0")],
        ),
        ("without", &[app]),
        ("empty", &[app, (HOST, "")]),
        ("no-local", &[app, (HOST, &IN_APP[6..])]),
        ("long", &[app, (HOST, &long)]),
        (
            "path",
            &[app, (HOST, "local_../../new?q=0000-4000-8000-0000000a")],
        ),
        (
            "line",
            &[app, (HOST, "local_0a0f0c1e-0000-4000-8000-0000000000\n0")],
        ),
        ("other", &[app, (HOST, "javascript:alert(1)")]),
    ];
    for (n, (ask, env)) in cases.into_iter().enumerate() {
        let id = ONE.replace("0001", &format!("002{n}"));
        computer.session_with("Garden Shop", &id, env).push(ask);
    }
    let page = computer.page();
    for (ask, _) in cases {
        assert_eq!(way_to(&page, ask), None, "{ask}");
    }
    // What is no session of the hooks at all.
    let body = json!({ "id": "bare", "ask": { "title": "T", "question": "Q?" } });
    computer.post(
        "/api/agent/push",
        &body,
        &["Authorization: Role engineering"],
    );
    assert_eq!(computer.way_to("bare"), None);
}

#[test]
fn the_way_leads_to_the_session_that_has_the_ask_now_and_stays_once_that_is_answered() {
    let computer = Computer::new();
    let at = |id, host| computer.session_with("Garden Shop", id, &[APP[0], (HOST, host)]);
    let old = at(ONE, IN_APP).opens();
    old.push("q");
    old.push("stays");
    let new = at(TWO, ELSEWHERE).opens();
    new.runs(&["take-over-asks", "q"]);
    assert_eq!(computer.way_to("q").as_deref(), Some(ELSEWHERE));
    assert_eq!(computer.way_to("stays").as_deref(), Some(IN_APP));

    computer.answer("q");
    new.runs(&["settle-answer", "q", "--answer", "1"]);
    drop(new);
    let page = computer.page();
    let asks = page["asks"].as_array().unwrap();
    assert!(asks.iter().any(|ask| ask["status"] == "settled"), "{page}");
    assert_eq!(way_to(&page, "q").as_deref(), Some(ELSEWHERE));
}

/// The board doesn't know whose the calls of such a session are (ADR-0026), and the line is about it all the same.
#[test]
fn a_line_leads_to_its_session_also_where_a_role_or_a_token_is_set_and_an_ask_does_not() {
    let computer = Computer::new();
    let mut access = Access::open(&computer.home.0.join("data")).unwrap();
    let token = access.new_role_token(&Role::new("engineering").unwrap());
    let token = token.unwrap();
    // Beside a token an address has to stand.
    let url = format!("http://127.0.0.1:{}", computer.port);
    let app = |host| [APP[0], (HOST, host)];
    let named = [&app(IN_APP)[..], &[("KEELBOARD_ROLE_NAME", "engineering")]].concat();
    let by_token = [("KEELBOARD_TOKEN", token.reveal()), ("KEELBOARD_URL", &url)];
    let by_token = [&app(ELSEWHERE)[..], &by_token].concat();
    let named = computer.session_with("Garden Shop", ONE, &named).opens();
    named.ends_with("Have you signed in?");
    let by_token = computer.session_with("Garden Shop", TWO, &by_token);
    by_token.opens().ends_with("Have you typed it in?");
    named.push("pushed");
    let (mut dialog, asked) = named.asks_in_a_dialog();

    let page = computer.page();
    let line = |n: usize| {
        (
            &page["inChat"][n]["question"],
            &page["inChat"][n]["appSession"],
        )
    };
    assert_eq!(
        line(0),
        (&json!("Have you signed in?"), &json!(IN_APP)),
        "{page}"
    );
    let typed = (&json!("Have you typed it in?"), &json!(ELSEWHERE));
    assert_eq!(line(1), typed, "{page}");
    // These are the role's, which other sessions share, also if the hook has named the session in one.
    for id in ["pushed", &asked] {
        assert_eq!(way_to(&page, id), None, "{id}");
    }
    dialog.kill().unwrap();
    dialog.wait().unwrap();
}

#[test]
fn a_line_that_names_no_session_of_the_app_has_no_way_and_the_board_is_shown() {
    let computer = Computer::new();
    let _known = computer.session_with("Garden Shop", ONE, &[APP[0], (HOST, IN_APP)]);
    let terminal = [("CLAUDE_CODE_ENTRYPOINT", "cli"), (HOST, ELSEWHERE)];
    let _terminal = computer.session_with("Garden Shop", TWO, &terminal);
    let nobody = ONE.replace("0001", "0009");
    let long = "x".repeat(200);
    let named = [
        ONE,
        TWO,
        &nobody,
        IN_APP,
        " ",
        "../_sessions",
        "javascript:alert(1)",
        &long,
    ];
    for (n, session) in named.into_iter().enumerate() {
        let ask = json!({ "title": "T", "question": "Q?", "refs": { "session": session } });
        let body = json!({ "id": format!("claude-{n:016x}-1"), "ask": ask });
        let role = ["Authorization: Role engineering"];
        let said = computer.post("/api/agent/push", &body, &role);
        assert_eq!(said["version"], 1, "{session}: {said}");
    }
    let page = computer.page();
    let lines = page["inChat"].as_array().unwrap();
    let ways = lines.iter().map(|line| line["appSession"].as_str());
    let ways: Vec<_> = ways.collect();
    let mut expected = [None; 8];
    expected[0] = Some(IN_APP);
    assert_eq!(ways, expected, "{page}");
}

/// One that was open before the program knew of this, and one that the owner has gone on with in a terminal.
#[test]
fn a_session_gets_its_way_with_the_next_word_in_it_and_loses_it_outside_the_app() {
    let computer = Computer::new();
    let mut session = computer.session_with("Garden Shop", ONE, &APP);
    session.push("q");
    assert_eq!(computer.way_to("q"), None);
    session.env.push((HOST.into(), IN_APP.into()));
    session.is_written_in("Go on");
    assert_eq!(computer.way_to("q").as_deref(), Some(IN_APP));
    drop(session);

    let resumed = computer.begins(
        "Garden Shop",
        ONE,
        &[("CLAUDE_CODE_ENTRYPOINT", "cli")],
        "resume",
    );
    assert_eq!(computer.way_to("q"), None);
    drop(resumed);
}

/// It is the app's again after that, and has the id still.
#[test]
fn a_session_of_the_app_that_goes_on_in_the_background_keeps_its_way() {
    let computer = Computer::new();
    drop(computer.session_with("Garden Shop", ONE, &[APP[0], (HOST, IN_APP)]));
    let copy = computer
        .session_with("Garden Shop", ONE, &BACKGROUND)
        .opens();
    copy.push("q");
    assert_eq!(computer.way_to("q").as_deref(), Some(IN_APP));
}

#[test]
fn from_outside_nobody_is_told_of_the_way() {
    let computer = Computer::new();
    let session = computer.session_with("Garden Shop", ONE, &[APP[0], (HOST, IN_APP)]);
    session.push("q");
    computer.kill();
    let owner = Owner::of(&computer.home.0.join("data"));
    let outside = free_port();
    computer.start("", &[("KEELBOARD_OUTSIDE_PORT", &outside.to_string())]);
    computer.until("the other door is open", |_| is_there(outside));
    assert_eq!(computer.way_to("q").as_deref(), Some(IN_APP));
    let addr = SocketAddr::from(([127, 0, 0, 1], outside));
    let page = reply(open(addr, "GET /api/board", &[&owner.header()])).2;
    assert_eq!(way_to(&page, "q"), None);
    assert!(!page.to_string().contains("local_"), "{page}");
}
