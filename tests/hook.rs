//! Claude Code's hook (ADR-0018): the real binary with the hook's JSON on standard input, against a real
//! board. Whatever is in the way, it ends with exit 0 and makes no decision, and then the chat asks.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::io::Write;
use std::net::TcpListener;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use keelboard::client::Token;
use keelboard::config::Address;
use keelboard::{AnswerIn, Client, ClientConfig, ClientError, Role};
use serde_json::{json, Value};

#[path = "common/agents.rs"]
mod agents;
use agents::{keelboard, Served};
#[path = "common/proxy.rs"]
mod proxy;
use proxy::{says as says_back, Act, Proxy};
#[path = "common/serving.rs"]
mod serving;
#[path = "common/temp.rs"]
mod temp;

const COLOUR: &str = "Which colour?";
const PLACE: &str = "Where does it go?";

fn question(text: &str) -> Value {
    json!({
        "question": text, "header": "Button", "multiSelect": false,
        "options": [{ "label": "Red", "description": "Loud" }, { "label": "Blue", "description": "" }],
    })
}

/// As Claude Code sends it.
fn call(questions: &[Value]) -> Value {
    json!({
        "session_id": "5e55", "cwd": "/Users/me/shop", "hook_event_name": "PreToolUse",
        "tool_name": "AskUserQuestion", "tool_input": { "questions": questions, "metadata": { "source": "x" } },
    })
}

fn given(mut command: Command, input: &str) -> Child {
    let mut child = command.stdin(Stdio::piped()).spawn().unwrap();
    // One that needs no input may have ended.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    child
}

/// The hook's reply, null if there is none, and what it says on standard error.
fn ended(child: Child) -> (Value, String) {
    let Output {
        status,
        stdout,
        stderr,
    } = child.wait_with_output().unwrap();
    let err = String::from_utf8(stderr).unwrap();
    assert_eq!(status.code(), Some(0), "{err}");
    let reply = match &*stdout {
        [] => Value::Null,
        json => serde_json::from_slice(json).unwrap(),
    };
    (reply["hookSpecificOutput"].clone(), err)
}

fn until<T>(come: impl Fn() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(it) = come() {
            return it;
        }
        assert!(started.elapsed() < Duration::from_secs(20), "it never came");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn hook(board: &Served, wait: &str) -> Command {
    board.command(
        "engineering",
        &["hook", "ask-user-question", "--wait", wait],
    )
}

/// The asks of `engineering` that are on the board, by their question, as (id, ask).
fn asks(board: &Served) -> Vec<(String, Value)> {
    board.store(|s| {
        let role = Role::new("engineering").unwrap();
        let mut asks = s.list(Some(&role), None).unwrap();
        asks.sort_by(|a, b| a.id.cmp(&b.id));
        asks.into_iter().map(|ask| (ask.id, ask.doc)).collect()
    })
}

/// The ids of the first `n` asks, once they are up.
fn up(board: &Served, n: usize) -> Vec<String> {
    let ids = || {
        asks(board)
            .into_iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>()
    };
    until(|| Some(ids()).filter(|ids| ids.len() >= n))
}

fn says(board: &Served, id: &str, choice: Option<&'static str>, note: &'static str) {
    let id = id.to_owned();
    board.store(move |s| {
        let asked = s.ask(&id).unwrap().unwrap();
        let given = AnswerIn {
            choice: choice.map(Into::into),
            note: note.into(),
            for_created_at: asked.doc["createdAt"].as_str().unwrap().into(),
            ask_version: asked.version,
            ..AnswerIn::default()
        };
        s.answer_ask(&id, given).unwrap();
    });
}

fn statuses(board: &Served) -> Vec<Value> {
    let asks = asks(board).into_iter();
    asks.map(|(_, ask)| ask["status"].clone()).collect()
}

fn signal(name: &str, pid: u32) {
    let sent = Command::new("kill").args([name, &pid.to_string()]).status();
    assert!(sent.unwrap().success());
}

#[test]
fn an_answer_goes_back_as_the_tools_own_and_is_settled() {
    let board = Served::new();
    for (choice, note, words) in [
        (Some("b"), "", "Blue"),
        (Some("b"), "but \"calm\"", "Blue (note: but \"calm\")"),
        (None, "What would green cost?", "What would green cost?"),
    ] {
        let before = asks(&board).len();
        let input = call(&[question(COLOUR)]);
        let child = given(hook(&board, "30s"), &input.to_string());
        let new = || {
            asks(&board)
                .into_iter()
                .find(|(_, ask)| ask["status"] == "open")
        };
        let (id, ask) = until(new);
        assert_eq!(asks(&board).len(), before + 1);
        assert_eq!(
            (&ask["title"], &ask["question"], &ask["options"]),
            (
                &json!("Button"),
                &json!(COLOUR),
                &json!([{ "key": "a", "label": "Red", "detail": "Loud" }, { "key": "b", "label": "Blue" }])
            )
        );
        assert!(ask["blocks"]
            .as_str()
            .unwrap()
            .contains("Claude Code in shop"));
        says(&board, &id, choice, note);
        let (reply, err) = ended(child);
        let mut updated = input["tool_input"].clone();
        updated["answers"] = json!({ COLOUR: words });
        let allowed = json!({ "hookEventName": "PreToolUse", "permissionDecision": "allow", "updatedInput": updated });
        assert_eq!(reply, allowed, "{err}");
        let answer = board.store(move |s| s.answer(&id).unwrap().unwrap());
        assert!(
            answer.doc["record"]
                .as_str()
                .unwrap()
                .contains("session 5e55"),
            "{answer:?}"
        );
    }
    assert_eq!(statuses(&board), ["settled"; 3]);
}

#[test]
fn the_questions_of_one_call_are_up_together_and_two_sessions_keep_theirs_apart() {
    let board = Served::new();
    let two = call(&[question(COLOUR), question(PLACE)]).to_string();
    let first = given(hook(&board, "30s"), &two);
    let ids = up(&board, 2);
    let second = given(hook(&board, "30s"), &two);
    let all = up(&board, 4);
    let others: Vec<_> = all.iter().filter(|id| !ids.contains(id)).collect();
    says(&board, &ids[1], Some("a"), "");
    says(&board, others[0], Some("b"), "");
    // The first of the two can still be changed: nothing is locked before both are answered.
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(statuses(&board), ["open"; 4]);
    says(&board, &ids[1], Some("b"), "");
    says(&board, &ids[0], None, "Green");
    let answers = ended(first).0["updatedInput"]["answers"].clone();
    assert_eq!(answers, json!({ COLOUR: "Green", PLACE: "Blue" }));
    says(&board, others[1], Some("a"), "");
    let answers = ended(second).0["updatedInput"]["answers"].clone();
    assert_eq!(answers, json!({ COLOUR: "Blue", PLACE: "Red" }));
}

#[test]
fn a_board_that_is_off_or_says_nothing_is_noticed_within_a_second() {
    let mut board = Served::new();
    board.stop();
    // Takes the connection and never answers.
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    for addr in [board.addr, silent.local_addr().unwrap()] {
        let mut command = hook(&board, "30s");
        command.env("KEELBOARD_URL", format!("http://{addr}"));
        let started = Instant::now();
        let (reply, err) = ended(given(command, &call(&[question(COLOUR)]).to_string()));
        assert_eq!(reply, Value::Null);
        assert!(err.contains("the chat asks"), "{err}");
        // A second, and the start of the program on a busy computer.
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "{:?}",
            started.elapsed()
        );
    }
    board.start();
    assert_eq!(asks(&board).len(), 0);
}

#[test]
fn what_the_board_cannot_ask_is_left_to_the_chat_and_nothing_goes_up() {
    let board = Served::new();
    let with = |field: &str, value: Value| {
        let mut odd = question(PLACE);
        odd[field] = value;
        call(&[question(COLOUR), odd]).to_string()
    };
    let mut other_tool = call(&[question(COLOUR)]);
    other_tool["tool_name"] = "Bash".into();
    let ten: Vec<_> = (0..10).map(|n| json!({ "label": n.to_string() })).collect();
    for input in [
        String::new(),
        "{".into(),
        "[]".into(),
        "null".into(),
        json!({ "tool_name": "AskUserQuestion", "tool_input": 5 }).to_string(),
        call(&[]).to_string(),
        call(&[json!(7)]).to_string(),
        other_tool.to_string(),
        call(&[question(COLOUR), question(COLOUR)]).to_string(),
        with("multiSelect", true.into()),
        with("type", "number".into()),
        with("options", json!([{ "label": "A", "preview": "<b>" }])),
        // These two the board itself refuses, after the first question is up.
        with("options", ten.into()),
        with("header", "x".repeat(901).into()),
    ] {
        let (reply, err) = ended(given(hook(&board, "30s"), &input));
        assert_eq!(reply, Value::Null, "{input}");
        let at_once = err.contains("the chat asks") && !err.contains("no answer in time");
        assert!(at_once, "{input}: {err}");
    }
    assert!(statuses(&board).iter().all(|status| status == "withdrawn"));
    let no_token = keelboard(&board.dir, &["hook", "ask-user-question", "--wait", "30s"]);
    let (reply, err) = ended(given(no_token, &call(&[question(COLOUR)]).to_string()));
    assert_eq!(reply, Value::Null);
    assert!(err.contains("no role token"), "{err}");
    // A newer plugin with an older program: exit code 2 would refuse the question.
    for args in [
        &["hook"][..],
        &["hook", "x"],
        &["hook", "ask-user-question", "--new", "1"],
    ] {
        let (reply, err) = ended(given(board.command("engineering", args), ""));
        assert_eq!(reply, Value::Null);
        assert!(err.contains("the command is"), "{err}");
    }
}

#[test]
fn when_the_time_is_over_the_ask_is_taken_back_and_what_was_said_goes_along() {
    let board = Served::new();
    let (reply, err) = ended(given(
        hook(&board, "1s"),
        &call(&[question(COLOUR)]).to_string(),
    ));
    assert_eq!(reply, Value::Null);
    assert!(err.contains("no answer in time"), "{err}");
    let (_, ask) = asks(&board).remove(0);
    assert_eq!(ask["status"], "withdrawn");
    assert!(ask["withdrawReason"].as_str().unwrap().contains("the chat"));

    let three = [question(COLOUR), question(PLACE), question("When?")];
    let child = given(hook(&board, "3s"), &call(&three).to_string());
    up(&board, 4);
    let open: Vec<_> = asks(&board)
        .into_iter()
        .filter(|(_, ask)| ask["status"] == "open")
        .collect();
    let id = |text: &str| {
        &open
            .iter()
            .find(|(_, ask)| ask["question"] == text)
            .unwrap()
            .0
    };
    says(&board, id(COLOUR), Some("a"), "");
    says(&board, id(PLACE), Some("later"), "after Friday");
    let (reply, _) = ended(child);
    assert_eq!(reply["permissionDecision"], Value::Null, "the chat asks");
    let context = reply["additionalContext"].as_str().unwrap();
    assert!(
        context.contains(r#"{"answer":"Red","question":"Which colour?"}"#),
        "{context}"
    );
    assert!(
        context.contains("after Friday") && !context.contains("When?"),
        "{context}"
    );
    assert!(!statuses(&board).contains(&json!("open")));
}

#[test]
fn an_ask_that_the_owner_removes_or_another_agent_changes_is_no_answer() {
    let board = Served::new();
    let two = call(&[question(COLOUR), question(PLACE)]).to_string();
    let child = given(hook(&board, "30s"), &two);
    let id = up(&board, 2).remove(1);
    board.store(move |s| s.remove(&id, None).unwrap());
    assert_eq!(ended(child).0, Value::Null);
    let inbox = board.command("engineering", &["inbox"]).output().unwrap();
    let inbox: Value = serde_json::from_slice(&inbox.stdout).unwrap();
    assert_eq!(inbox["asks"], json!([]));

    // The same labels under another question, other labels, and a correction after the answer.
    for (field, value, is_answered) in [
        ("question", json!("Which shop is deleted?"), false),
        ("options", json!([{ "key": "b", "label": "Yes" }]), false),
        ("why", json!("Something new."), false),
        ("why", json!("Something newer."), true),
    ] {
        let before = up(&board, 0);
        let child = given(hook(&board, "30s"), &two);
        let mut ids = up(&board, before.len() + 2);
        ids.retain(|id| !before.contains(id));
        if is_answered {
            says(&board, &ids[0], Some("b"), "");
        }
        let id = ids[0].clone();
        let mut ask = board.store(move |s| s.ask(&id).unwrap().unwrap().doc);
        ask[field] = value;
        board.write("other.json", &ask);
        let push = ["push", &ids[0], "other.json", "--version", "1"];
        let pushed = board.command("engineering", &push).output().unwrap();
        assert!(pushed.status.success(), "{pushed:?}");
        if !is_answered {
            says(&board, &ids[0], Some("b"), "");
        }
        says(&board, &ids[1], Some("a"), "");
        let (reply, err) = ended(child);
        assert_eq!(reply["permissionDecision"], Value::Null, "{field}: {err}");
        let context = reply["additionalContext"].as_str().unwrap();
        assert!(
            context.contains(PLACE) && !context.contains(COLOUR),
            "{context}"
        );
        let id = ids[0].clone();
        let ask = board.store(move |s| s.ask(&id).unwrap().unwrap().doc);
        assert_eq!(ask["status"], "open", "it stays for the other agent");
    }
}

#[test]
fn an_answer_that_is_locked_already_is_handed_on() {
    let board = Served::new();
    let two = call(&[question(COLOUR), question(PLACE)]).to_string();
    let child = given(hook(&board, "30s"), &two);
    let ids = up(&board, 2);
    says(&board, &ids[0], Some("b"), "");
    let settle = [
        "settle",
        &ids[0],
        "--answer",
        "1",
        "--record",
        "another agent",
    ];
    let settled = board.command("engineering", &settle).output().unwrap();
    assert!(settled.status.success(), "{settled:?}");
    says(&board, &ids[1], Some("a"), "");
    let started = Instant::now();
    let answers = ended(child).0["updatedInput"]["answers"].clone();
    assert_eq!(answers, json!({ COLOUR: "Blue", PLACE: "Red" }));
    assert!(started.elapsed() < Duration::from_secs(10));

    // Also if the other question gets no answer.
    let child = given(hook(&board, "3s"), &two);
    let mut late = up(&board, 4);
    late.retain(|id| !ids.contains(id));
    says(&board, &late[0], Some("b"), "");
    let settle = [
        "settle",
        &late[0],
        "--answer",
        "1",
        "--record",
        "another agent",
    ];
    let settled = board.command("engineering", &settle).output().unwrap();
    assert!(settled.status.success(), "{settled:?}");
    let (reply, err) = ended(child);
    let context = reply["additionalContext"].as_str().unwrap_or(&err);
    assert!(context.contains("Blue"), "{context}");

    // The board does it, and no reply comes through.
    let ids = up(&board, 4);
    let proxy = Proxy::new(board.addr, |_, request| {
        match request.starts_with("POST /api/agent/settle") {
            true => Act::Cut(9),
            false => Act::Pass,
        }
    });
    let mut command = hook(&board, "60s");
    command.env("KEELBOARD_URL", format!("http://{}", proxy.addr));
    let child = given(command, &call(&[question(COLOUR)]).to_string());
    let mut new = up(&board, 5);
    new.retain(|id| !ids.contains(id));
    says(&board, &new[0], Some("b"), "");
    let answers = ended(child).0["updatedInput"]["answers"].clone();
    assert_eq!(answers, json!({ COLOUR: "Blue" }));
}

#[test]
fn an_answer_that_cannot_be_locked_is_not_handed_on() {
    let board = Served::new();
    let proxy = Proxy::new(board.addr, |_, request| {
        match request.starts_with("POST /api/agent/settle") {
            true => says_back(
                "500 Internal Server Error",
                r#"{"code":"internal","message":"x"}"#,
            ),
            false => Act::Pass,
        }
    });
    let mut command = hook(&board, "30s");
    command.env("KEELBOARD_URL", format!("http://{}", proxy.addr));
    let child = given(command, &call(&[question(COLOUR)]).to_string());
    let id = up(&board, 1).remove(0);
    says(&board, &id, Some("b"), "");
    let (reply, err) = ended(child);
    assert_eq!(reply, Value::Null, "{err}");
    assert_eq!(statuses(&board), ["open"], "the answer waits in the inbox");
}

#[test]
fn the_end_of_the_session_takes_the_asks_back_and_leaves_an_answer_in_the_inbox() {
    let board = Served::new();
    let two = call(&[question(COLOUR), question(PLACE)]).to_string();
    for name in ["-TERM", "-INT", "-HUP"] {
        let before = up(&board, 0);
        let child = given(hook(&board, "30s"), &two);
        let mut ids = up(&board, before.len() + 2);
        ids.retain(|id| !before.contains(id));
        says(&board, &ids[0], Some("a"), "");
        signal(name, child.id());
        assert_eq!(ended(child).0, Value::Null, "{name}");
        let (gone, kept) = (ids.remove(1), ids.remove(0));
        let ask = |id: String| board.store(move |s| s.ask(&id).unwrap().unwrap().doc);
        assert_eq!(ask(gone)["status"], "withdrawn", "{name}");
        assert_eq!(ask(kept)["status"], "open", "{name}");
    }

    // Killed outright, the session tells nobody. The shell in between is its place here.
    let program = env!("CARGO_BIN_EXE_keelboard");
    let mut session = hook(&board, "30s");
    let line = format!("{program} hook ask-user-question --wait 30s <&3 & wait");
    let mut shell = Command::new("sh");
    shell.args(["-c", &format!("exec 3<&0; {line}")]);
    for (name, value) in session.get_envs() {
        shell.env(name, value.unwrap());
    }
    session.stdin(Stdio::null());
    let before = asks(&board).len();
    let mut child = given(
        {
            shell.stdout(Stdio::null()).stderr(Stdio::null());
            shell
        },
        &two,
    );
    up(&board, before + 2);
    signal("-KILL", child.id());
    child.wait().unwrap();
    let open = || {
        statuses(&board)
            .iter()
            .filter(|status| *status == "open")
            .count()
    };
    until(|| (open() == 3).then_some(()));
}

#[test]
fn a_restart_of_the_board_is_waited_for() {
    let mut board = Served::new();
    let child = given(hook(&board, "30s"), &call(&[question(COLOUR)]).to_string());
    let id = up(&board, 1).remove(0);
    board.stop();
    std::thread::sleep(Duration::from_millis(300));
    board.start();
    says(&board, &id, Some("b"), "");
    let answers = ended(child).0["updatedInput"]["answers"].clone();
    assert_eq!(answers, json!({ COLOUR: "Blue" }));
}

#[test]
fn a_board_that_stays_away_is_not_waited_for_to_the_end() {
    let mut board = Served::new();
    let address = Address {
        host: "127.0.0.1".into(),
        port: board.addr.port(),
    };
    let token = Token::from_file(&board.dir.join("engineering")).unwrap();
    let client = Client::new(ClientConfig {
        address,
        token: token.clone(),
    });
    let cursor = client.cursor().unwrap();
    board.stop();
    let started = Instant::now();
    let until = started + Duration::from_secs(60);
    let away = client.owner_moves(cursor, until, Duration::from_millis(300));
    assert!(
        matches!(away, Err(ClientError::Unreachable { .. })),
        "{away:?}"
    );
    // It takes the call and never answers.
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = Address {
        host: "127.0.0.1".into(),
        port: silent.local_addr().unwrap().port(),
    };
    let client = Client::new(ClientConfig { address, token });
    let away = client.owner_moves(cursor, until, Duration::from_millis(300));
    assert!(matches!(away, Err(ClientError::NoReply { .. })), "{away:?}");
    assert!(started.elapsed() < Duration::from_secs(20));
}
