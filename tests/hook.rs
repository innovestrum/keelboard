//! Claude Code's hook (ADR-0018): the real binary with the hook's JSON on standard input, against a real
//! board. Whatever is in the way, it ends with exit 0 and makes no decision, and then the chat's answer counts.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::io::Write;
use std::net::{SocketAddr, TcpListener};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::{Duration, Instant};

use keelboard::{AnswerIn, Role, Via};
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
/// What the page sends when the owner presses that they don't understand (#219), with a note of theirs.
const SENT_BACK: &str =
    "Explain it better, I don't understand the question.\n\nWhat is the button for?";

fn question(text: &str) -> Value {
    json!({
        "question": text, "header": "Button", "multiSelect": false,
        "options": [{ "label": "Red", "description": "Loud" }, { "label": "Blue", "description": "" }],
    })
}

fn several(labels: &[&str]) -> Value {
    let options: Vec<_> = labels.iter().map(|l| json!({ "label": l })).collect();
    json!({ "question": COLOUR, "header": "Button", "multiSelect": true, "options": options })
}

/// As Claude Code sends it.
fn call(questions: &[Value]) -> Value {
    json!({
        "session_id": "5e55", "cwd": "/Users/me/shop", "hook_event_name": "PermissionRequest",
        "tool_name": "AskUserQuestion", "tool_input": { "questions": questions, "metadata": { "source": "x" } },
    })
}

/// The same once the chat has the answers.
fn told(questions: &[Value], response: &Value) -> Value {
    let mut told = call(questions);
    told["hook_event_name"] = "PostToolUse".into();
    told["tool_response"] = response.clone();
    told
}

/// The end of a turn, or of one that is interrupted.
fn over(event: &str) -> Value {
    json!({ "session_id": "5e55", "cwd": "/Users/me/shop", "hook_event_name": event })
}

fn chat_went_on(board: &Served, input: &Value) {
    let mut command = board.command("engineering", &["hook", "chat-went-on"]);
    // Where the hooks of a session leave word for each other.
    command.env("HOME", &board.dir);
    let (reply, err) = ended(given(command, &input.to_string()));
    assert_eq!((reply, &*err), (Value::Null, ""));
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

/// The same where the hooks of a session can leave word for each other.
fn noting(board: &Served) -> Command {
    let mut command = hook(board, "60s");
    command.env("HOME", &board.dir);
    command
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
    says_by(board, id, choice, note, Via::Page { browser: None });
}

fn says_by(board: &Served, id: &str, choice: Option<&str>, note: &str, via: Via) {
    let id = id.to_owned();
    let (choice, note) = (choice.map(Into::into), note.into());
    board.store(move |s| {
        let asked = s.ask(&id).unwrap().unwrap();
        let given = AnswerIn {
            choice,
            note,
            via: Some(via),
            for_created_at: asked.doc["createdAt"].as_str().unwrap().into(),
            ask_version: asked.version,
            ..AnswerIn::default()
        };
        s.answer_ask(&id, given).unwrap();
    });
}

fn ask_of(board: &Served, id: &str) -> Value {
    let id = id.to_owned();
    board.store(move |s| s.ask(&id).unwrap().unwrap().doc)
}

fn answer_of(board: &Served, id: &str) -> Value {
    let id = id.to_owned();
    board.store(move |s| s.answer(&id).unwrap().unwrap().doc)
}

fn record_of(board: &Served, id: &str) -> Value {
    answer_of(board, id)["record"].clone()
}

/// The choice and the note of an answer from the chat, on an ask that has ended with it.
fn relayed(board: &Served, id: &str) -> (Value, Value) {
    assert_eq!(ask_of(board, id)["status"], "settled", "{id}");
    let answer = answer_of(board, id);
    let link = "Claude Code's chat in shop";
    let via = json!({ "kind": "relayed", "role": "engineering", "link": link });
    assert_eq!((&answer["via"], &answer["auth"]), (&via, &json!("relayed")));
    assert_eq!(answer["record"], "Handed to Claude Code, session 5e55");
    (answer["choice"].clone(), answer["note"].clone())
}

fn answers(reply: &Value) -> &Value {
    &reply["decision"]["updatedInput"]["answers"]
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
        (None, SENT_BACK, SENT_BACK),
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
        let decision = json!({ "behavior": "allow", "updatedInput": updated });
        let allowed = json!({ "hookEventName": "PermissionRequest", "decision": decision });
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
    assert_eq!(statuses(&board), ["settled"; 4]);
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
    assert_eq!(
        answers(&ended(first).0),
        &json!({ COLOUR: "Green", PLACE: "Blue" })
    );
    says(&board, others[1], Some("a"), "");
    assert_eq!(
        answers(&ended(second).0),
        &json!({ COLOUR: "Blue", PLACE: "Red" })
    );
}

/// Claude Code takes one text for each question, also where it lets the owner choose several.
#[test]
fn several_options_go_back_as_one_text_that_can_be_read_in_one_way() {
    let board = Served::new();
    let asked = call(&[several(&["Red", "Blue, but calm", "Green"])]).to_string();
    for (choices, note, words) in [
        (&["a", "c"][..], "", "Red, Green"),
        (&["b"], "", "\"Blue, but calm\""),
        (
            &["a", "b"],
            "for now",
            "Red, \"Blue, but calm\" (note: for now)",
        ),
        (&[], "", "None of these"),
    ] {
        let child = given(hook(&board, "30s"), &asked);
        let open = || {
            let mut asks = asks(&board).into_iter();
            asks.find(|(_, ask)| ask["status"] == "open")
        };
        let (id, ask) = until(open);
        assert_eq!(ask["several"], true);
        let choices = Some(choices.iter().copied().map(String::from).collect());
        board.store(move |s| {
            let given = AnswerIn {
                choices,
                note: note.into(),
                via: Some(Via::Page { browser: None }),
                for_created_at: ask["createdAt"].as_str().unwrap().into(),
                ask_version: 1,
                ..AnswerIn::default()
            };
            s.answer_ask(&id, given).unwrap();
        });
        let (reply, err) = ended(child);
        assert_eq!(answers(&reply), &json!({ COLOUR: words }), "{err}");
    }
}

#[test]
fn several_options_from_the_chat_are_marked_on_the_board() {
    let board = Served::new();
    // One label can be read as two others, so only the text says what was meant.
    let several = several(&["Red", "Blue", "Red, Blue", "Green, dark"]);
    let asked = call(std::slice::from_ref(&several)).to_string();
    for (said, choices, note) in [
        (json!("Blue"), json!(["b"]), ""),
        (json!("Green, dark, Red"), json!(["a", "d"]), ""),
        (json!("Red, Blue"), Value::Null, "Red, Blue"),
        (json!("Red, or warm"), Value::Null, "Red, or warm"),
        // A chat may also give a list, and that can be read in one way only.
        (json!(["Red, Blue", "Red"]), json!(["a", "c"]), ""),
        (json!([]), json!([]), ""),
        (json!(["Red", "Teal"]), Value::Null, "Red, Teal"),
    ] {
        let child = given(hook(&board, "30s"), &asked);
        let open = || {
            let mut asks = asks(&board).into_iter();
            asks.find(|(_, ask)| ask["status"] == "open")
        };
        let (id, _) = until(open);
        let answers = json!({ "answers": { COLOUR: said } });
        chat_went_on(&board, &told(std::slice::from_ref(&several), &answers));
        ended(child);
        assert_eq!(relayed(&board, &id), (Value::Null, json!(note)), "{said}");
        assert_eq!(answer_of(&board, &id)["choices"], choices, "{said}");
    }
}

/// The board compares the two, and the same boxes in another order are no other answer.
#[test]
fn several_options_from_the_chat_are_named_in_the_order_of_the_board() {
    let board = Served::new();
    let several = several(&["Red", "Blue", "Green"]);
    let two = [several, question(PLACE)];
    let child = given(hook(&board, "30s"), &call(&two).to_string());
    let ids = up(&board, 2);
    let id = ids[0].clone();
    board.store(move |s| {
        let asked = s.ask(&id).unwrap().unwrap();
        let given = AnswerIn {
            choices: Some(vec!["a".into(), "c".into()]),
            via: Some(Via::Page { browser: None }),
            for_created_at: asked.doc["createdAt"].as_str().unwrap().into(),
            ask_version: asked.version,
            ..AnswerIn::default()
        };
        s.answer_ask(&id, given).unwrap();
    });
    let said = json!({ "answers": { COLOUR: "Green, Red", PLACE: "Red" } });
    chat_went_on(&board, &told(&two, &said));
    ended(child);
    assert_eq!(
        record_of(&board, &ids[0]),
        "Answered in the chat: Red, Green"
    );
}

/// It refuses the field that it doesn't know, and what went up of the call before that is taken back.
#[test]
fn a_board_from_before_several_options_leaves_the_question_to_the_chat() {
    let board = Served::new();
    let refusal = "Additional properties are not allowed ('several' was unexpected)";
    let refusal = json!({ "code": "invalid", "message": refusal }).to_string();
    let proxy = Proxy::new(board.addr, move |_, request| {
        let is_push = request.starts_with("POST /api/agent/push");
        match is_push && request.contains("\"several\":true") {
            true => says_back("422 Unprocessable Content", &refusal),
            false => Act::Pass,
        }
    });
    let mut command = hook(&board, "30s");
    command.env("KEELBOARD_URL", format!("http://{}", proxy.addr));
    let two = call(&[question(PLACE), several(&["Red", "Blue"])]);
    let (reply, err) = ended(given(command, &two.to_string()));
    assert_eq!(reply, Value::Null);
    assert!(err.contains("in the chat only"), "{err}");
    assert_eq!(statuses(&board), ["withdrawn"]);
}

/// Without a `HOME` no dialog can be noted, so nothing would hold a question back that comes later.
#[test]
fn a_board_that_is_off_or_says_nothing_is_noticed_within_a_second() {
    let board = Served::new();
    // Takes the connection and never answers.
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let silent = silent.local_addr().unwrap().to_string();
    // Nothing listens on port 1. The one of a board that was stopped can go to the next test's.
    for addr in ["127.0.0.1:1", &silent] {
        for (args, input) in [
            (
                &["ask-user-question", "--wait", "30s"][..],
                call(&[question(COLOUR)]),
            ),
            (&["chat-went-on"], over("Stop")),
            (&["say-where"], call(&[question(COLOUR)])),
        ] {
            let mut command = board.command("engineering", &[&["hook"], args].concat());
            command.env("KEELBOARD_URL", format!("http://{addr}"));
            let started = Instant::now();
            let (reply, err) = ended(given(command, &input.to_string()));
            if args == ["say-where"] {
                let asked = &reply["updatedInput"]["questions"][0]["question"];
                let line = "(Not on the board: it doesn't answer, see `keelboard doctor`)";
                assert_eq!(asked, &json!(format!("{COLOUR}\n{line}")));
            } else {
                assert_eq!(reply, Value::Null);
                assert!(err.contains("in the chat only"), "{err}");
            }
            // A second, and the start of the program on a busy computer.
            let took = started.elapsed();
            assert!(took < Duration::from_secs(3), "{took:?}");
        }
    }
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
    let inputs = [
        String::new(),
        "{".into(),
        "[]".into(),
        "null".into(),
        json!({ "tool_name": "AskUserQuestion", "tool_input": 5 }).to_string(),
        call(&[]).to_string(),
        call(&[json!(7)]).to_string(),
        other_tool.to_string(),
        // What follows is a question all the same, and the owner sees why it is in the chat only.
        call(&[question(COLOUR), question(COLOUR)]).to_string(),
        with("type", "number".into()),
        // These break a limit of the board.
        with(
            "options",
            json!([{ "label": "A", "preview": "x".repeat(6001) }]),
        ),
        with("options", ten.into()),
        with("header", "x".repeat(901).into()),
    ];
    for (n, input) in inputs.into_iter().enumerate() {
        let (reply, err) = ended(given(hook(&board, "30s"), &input));
        assert_eq!(reply, Value::Null, "{input}");
        let marked = board.command("engineering", &["hook", "say-where"]);
        let (marked, _) = ended(given(marked, &input));
        match marked["updatedInput"]["questions"][0]["question"].as_str() {
            None => assert!(n < 8 && marked == Value::Null, "{input}"),
            Some(text) => {
                let line = "\n(Not on the board: it can't show this one)";
                assert!(n >= 8 && text.ends_with(line), "{input}: {text}");
            }
        }
        let at_once = err.contains("in the chat only") && !err.contains("in time");
        assert!(at_once, "{input}: {err}");
    }
    assert_eq!(asks(&board).len(), 0);
    let no_token = keelboard(&board.dir, &["hook", "ask-user-question", "--wait", "30s"]);
    let (reply, err) = ended(given(no_token, &call(&[question(COLOUR)]).to_string()));
    assert_eq!(reply, Value::Null);
    assert!(err.contains("which role is this"), "{err}");
    // A newer plugin with an older program: exit code 2 would refuse the question.
    for args in [
        &["hook"][..],
        &["hook", "x"],
        &["hook", "ask-user-question", "--new", "1"],
        &["hook", "chat-went-on", "--wait", "1s"],
    ] {
        let (reply, err) = ended(given(board.command("engineering", args), ""));
        assert_eq!(reply, Value::Null);
        assert!(err.contains("the command is"), "{err}");
    }
}

#[test]
fn when_the_time_is_over_the_asks_are_taken_back_and_an_answer_stays() {
    let board = Served::new();
    let two = [question(COLOUR), question(PLACE)];
    let child = given(hook(&board, "2s"), &call(&two).to_string());
    let ids = up(&board, 2);
    says(&board, &ids[0], Some("a"), "");
    let (reply, err) = ended(child);
    assert_eq!(reply, Value::Null);
    assert!(err.contains("no answer on the board in time"), "{err}");
    let gone = ask_of(&board, &ids[1]);
    assert_eq!(gone["status"], "withdrawn");
    assert!(gone["withdrawReason"]
        .as_str()
        .unwrap()
        .contains("the chat"));
    assert_eq!(ask_of(&board, &ids[0])["status"], "open");
    // The question is still in the chat, and its answer there ends the other ask too.
    let said = json!({ "answers": { COLOUR: "Blue", PLACE: "Red" } });
    chat_went_on(&board, &told(&two, &said));
    assert_eq!(ask_of(&board, &ids[0])["status"], "settled");
    assert_eq!(record_of(&board, &ids[0]), "Answered in the chat: Blue");
}

#[test]
fn the_question_in_the_chat_names_the_board_and_nobody_else_gets_that() {
    let board = Served::new();
    let two = [question(COLOUR), question(PLACE)];
    let mut before = call(&two);
    before["hook_event_name"] = "PreToolUse".into();
    let command = board.command("engineering", &["hook", "say-where"]);
    let (reply, err) = ended(given(command, &before.to_string()));
    assert_eq!(reply["permissionDecision"], "ask", "{err}");
    let mut plain = reply["updatedInput"].clone();
    let marked = plain["questions"].as_array().unwrap().clone();
    let named = |text: &str| format!("{text}\n(Also on the board: http://{})", board.addr);
    for (n, text) in [COLOUR, PLACE].into_iter().enumerate() {
        assert_eq!(marked[n]["question"], named(text));
        plain["questions"][n]["question"] = text.into();
    }
    assert_eq!(plain, before["tool_input"], "nothing else changes");
    assert_eq!(asks(&board).len(), 0);

    // The board and Claude, when the board is first.
    let child = given(hook(&board, "30s"), &call(&marked).to_string());
    let ids = up(&board, 2);
    assert_eq!(ask_of(&board, &ids[0])["question"], COLOUR);
    for id in &ids {
        says(&board, id, Some("a"), "");
    }
    let reply = ended(child).0;
    assert_eq!(answers(&reply), &json!({ COLOUR: "Red", PLACE: "Red" }));
    let updated = &reply["decision"]["updatedInput"]["questions"];
    assert_eq!(updated, &json!(two));

    // And when the chat is, also if the board has been switched off meanwhile.
    let said = json!({
        "questions": marked, "answers": { named(COLOUR): "Blue", named(PLACE): "Red" },
        "annotations": { named(COLOUR): { "notes": "for now" } },
    });
    let clean = json!({
        "questions": two, "answers": { COLOUR: "Blue", PLACE: "Red" },
        "annotations": { COLOUR: { "notes": "for now" } },
    });
    let child = given(hook(&board, "30s"), &call(&marked).to_string());
    let new: Vec<_> = up(&board, 4)
        .into_iter()
        .filter(|id| !ids.contains(id))
        .collect();
    let there = format!("http://{}", board.addr);
    for url in ["http://127.0.0.1:1", &there] {
        let mut command = board.command("engineering", &["hook", "chat-went-on"]);
        command.env("KEELBOARD_URL", url);
        let (reply, _) = ended(given(command, &told(&marked, &said).to_string()));
        assert_eq!(reply["updatedToolOutput"], clean);
    }
    assert_eq!(relayed(&board, &new[0]), (json!("b"), json!("for now")));
    assert_eq!(relayed(&board, &new[1]), (json!("a"), json!("")));
    assert_eq!(ended(child).0, Value::Null);
}

#[test]
fn an_answer_in_the_chat_ends_the_asks_of_its_call_and_says_so_on_the_board() {
    let board = Served::new();
    let two = [question(COLOUR), question(PLACE)];
    let child = given(hook(&board, "30s"), &call(&two).to_string());
    let ids = up(&board, 2);
    // Of the same session, and with the same question in another one.
    let other = given(hook(&board, "30s"), &call(&[question("When?")]).to_string());
    let other_id = up(&board, 3).into_iter().find(|id| !ids.contains(id));
    let mut elsewhere = call(&two);
    elsewhere["session_id"] = "0ther".into();
    let elsewhere = given(hook(&board, "30s"), &elsewhere.to_string());
    up(&board, 5);
    says(&board, &ids[1], Some("a"), "");
    let long = "x".repeat(600);
    let said = json!({
        "answers": { COLOUR: "Blue", PLACE: long },
        "annotations": { COLOUR: { "notes": " for now\n" } },
    });
    chat_went_on(&board, &told(&two, &said));
    assert_eq!(relayed(&board, &ids[0]), (json!("b"), json!("for now")));
    // This one had an answer on the board already.
    assert_eq!(ask_of(&board, &ids[1])["status"], "settled");
    let record = record_of(&board, &ids[1]);
    let record = record.as_str().unwrap();
    assert!(record.starts_with("Answered in the chat: xxx") && record.ends_with("x…"));
    assert_eq!(record.chars().count(), 500);
    let (reply, err) = ended(child);
    assert_eq!(reply, Value::Null, "{err}");
    let open = statuses(&board)
        .into_iter()
        .filter(|status| status == "open");
    assert_eq!(open.count(), 3, "the others stay");

    says(&board, &other_id.unwrap(), Some("a"), "");
    assert_eq!(answers(&ended(other).0), &json!({ "When?": "Red" }));
    signal("-TERM", elsewhere.id());
    ended(elsewhere);
}

#[test]
fn the_owners_own_words_in_the_chat_are_on_the_board_and_so_is_what_they_had_put_off() {
    let board = Served::new();
    let two = [question(COLOUR), question(PLACE)];
    let child = given(hook(&board, "30s"), &call(&two).to_string());
    let ids = up(&board, 2);
    says(&board, &ids[1], Some("later"), "Not before \"Friday\".");
    let long = "x".repeat(5000);
    let said = told(
        &two,
        &json!({ "answers": { COLOUR: long, PLACE: "Neither" } }),
    );
    let command = board.command("engineering", &["hook", "chat-went-on"]);
    let (reply, err) = ended(given(command, &said.to_string()));
    assert_eq!(err, "");
    let context = reply["additionalContext"].as_str().unwrap();
    let wrote = r#"[{"question":"Where does it go?","wrote":"Not before \"Friday\"."}]"#;
    assert!(context.ends_with(wrote), "{context}");
    let (choice, note) = relayed(&board, &ids[0]);
    let note = note.as_str().unwrap();
    assert_eq!((choice, note.chars().count()), (Value::Null, 4000));
    assert!(note.ends_with("x…"));
    assert_eq!(relayed(&board, &ids[1]), (Value::Null, json!("Neither")));
    // Theirs again if they reopen the ask.
    let later = &answer_of(&board, &ids[1])["later"];
    assert_eq!(later["note"], "Not before \"Friday\".");
    let (reply, err) = ended(child);
    assert_eq!(reply, Value::Null);
    assert!(err.contains("answered there first"), "{err}");
}

#[test]
fn the_waiting_hook_leaves_the_rest_to_the_one_that_relays_and_to_nobody_else() {
    let board = Served::new();
    let two = call(&[question(COLOUR), question(PLACE)]).to_string();
    let mut known: Vec<String> = Vec::new();
    for (record, left) in [
        ("Handed to Claude Code, session 5e55", "open"),
        ("docs/log.md", "withdrawn"),
    ] {
        let child = given(hook(&board, "30s"), &two);
        let mut ids = up(&board, known.len() + 2);
        ids.retain(|id| !known.contains(id));
        let relay = [
            "relay-owner-words",
            &ids[0],
            "--version",
            "1",
            "--choice",
            "a",
            "--link",
            "chat",
            "--record",
            record,
        ];
        let done = board.command("engineering", &relay).output().unwrap();
        assert!(done.status.success(), "{done:?}");
        assert_eq!(ended(child).0, Value::Null);
        assert_eq!(ask_of(&board, &ids[1])["status"], left, "{record}");
        known.extend(ids);
    }
}

#[test]
fn a_board_that_cannot_relay_says_the_answer_in_the_reason() {
    let board = Served::new();
    for (status, code) in [
        ("404 Not Found", "unknown_call"),
        ("422 Unprocessable Content", "invalid"),
    ] {
        let reply = json!({ "code": code, "message": "x" }).to_string();
        let proxy = Proxy::new(board.addr, move |_, request| {
            match request.starts_with("POST /api/agent/relay") {
                true => says_back(status, &reply),
                false => Act::Pass,
            }
        });
        let before = up(&board, 0);
        let child = given(hook(&board, "30s"), &call(&[question(COLOUR)]).to_string());
        let id = up(&board, before.len() + 1)
            .into_iter()
            .find(|id| !before.contains(id));
        let mut command = board.command("engineering", &["hook", "chat-went-on"]);
        command.env("KEELBOARD_URL", format!("http://{}", proxy.addr));
        let said = told(
            &[question(COLOUR)],
            &json!({ "answers": { COLOUR: "Blue" } }),
        );
        let (_, err) = ended(given(command, &said.to_string()));
        let ask = ask_of(&board, &id.unwrap());
        assert_eq!(
            ask["withdrawReason"], "Answered in the chat: Blue",
            "{code}: {err}"
        );
        assert_eq!(ended(child).0, Value::Null);
    }
}

#[test]
fn one_answer_that_the_board_does_not_take_keeps_no_other() {
    let board = Served::new();
    let two = [question(COLOUR), question(PLACE)];
    let child = given(hook(&board, "30s"), &call(&two).to_string());
    let ids = up(&board, 2);
    let first = ids[0].clone();
    let proxy = Proxy::new(board.addr, move |_, request| {
        match request.starts_with("POST /api/agent/relay") && request.contains(&first) {
            true => says_back(
                "503 Service Unavailable",
                r#"{"code":"busy","message":"x"}"#,
            ),
            false => Act::Pass,
        }
    });
    let mut command = board.command("engineering", &["hook", "chat-went-on"]);
    command.env("KEELBOARD_URL", format!("http://{}", proxy.addr));
    let said = told(
        &two,
        &json!({ "answers": { COLOUR: "Blue", PLACE: "Red" } }),
    );
    let (_, err) = ended(given(command, &said.to_string()));
    assert!(err.contains("in the chat only"), "{err}");
    assert_eq!(relayed(&board, &ids[1]), (json!("a"), json!("")));
    assert_eq!(ask_of(&board, &ids[0])["status"], "open");
    chat_went_on(&board, &over("Stop"));
    assert_eq!(ask_of(&board, &ids[0])["status"], "withdrawn");
    assert_eq!(ended(child).0, Value::Null);
}

#[test]
fn what_a_program_put_off_is_not_the_owners_word_and_what_they_did_meanwhile_is() {
    let board = Served::new();
    let two = [question(COLOUR), question(PLACE)];
    let child = given(hook(&board, "30s"), &call(&two).to_string());
    let ids = up(&board, 2);
    says_by(
        &board,
        &ids[0],
        Some("later"),
        "Delete it all.",
        Via::Direct,
    );
    let list = board
        .command("engineering", &["list-asks"])
        .output()
        .unwrap();
    // The hook has read the list, and the owner writes after that.
    says(&board, &ids[1], Some("later"), "Ask Anna.");
    let list = String::from_utf8(list.stdout).unwrap();
    let proxy = Proxy::new(board.addr, move |_, request| {
        match request.starts_with("GET /api/agent/mine ") {
            true => says_back("200 OK", &list),
            false => Act::Pass,
        }
    });
    let mut command = board.command("engineering", &["hook", "chat-went-on"]);
    command.env("KEELBOARD_URL", format!("http://{}", proxy.addr));
    let said = told(
        &two,
        &json!({ "answers": { COLOUR: "Blue", PLACE: "Red" } }),
    );
    let (reply, err) = ended(given(command, &said.to_string()));
    let context = reply["additionalContext"].as_str().unwrap_or(&err);
    assert!(
        context.contains("Ask Anna.") && !context.contains("Delete"),
        "{context}"
    );
    assert_eq!(ended(child).0, Value::Null);
}

/// Or Claude Code would end the hook, and Claude get the tool's result with the board's address in it.
#[test]
fn a_slow_board_is_given_up_before_the_hooks_own_time_is_over() {
    let board = Served::new();
    let five: Vec<_> = (0..5).map(|n| question(&format!("{n}?"))).collect();
    let mut child = given(hook(&board, "60s"), &call(&five).to_string());
    up(&board, 5);
    // It would take the asks back itself.
    child.kill().unwrap();
    child.wait().unwrap();
    let proxy = Proxy::new(board.addr, |_, request| {
        if request.starts_with("POST /api/agent/withdraw") {
            std::thread::sleep(Duration::from_secs(4));
        }
        Act::Pass
    });
    let mut command = board.command("engineering", &["hook", "chat-went-on"]);
    command.env("KEELBOARD_URL", format!("http://{}", proxy.addr));
    let started = Instant::now();
    let (_, err) = ended(given(command, &over("Stop").to_string()));
    assert!(err.contains("takes too long"), "{err}");
    assert!(started.elapsed() < Duration::from_secs(25));
    let open = statuses(&board)
        .into_iter()
        .filter(|status| status == "open");
    assert_eq!(open.count(), 1);
}

/// A withdrawal that comes first would make the hook that waits take back the ask that is still to be relayed.
#[test]
fn answers_are_relayed_before_a_question_without_one_is_withdrawn() {
    let board = Served::new();
    let two = [question(COLOUR), question(PLACE)];
    let child = given(hook(&board, "30s"), &call(&two).to_string());
    let ids = up(&board, 2);
    let proxy = Proxy::new(board.addr, |_, _| Act::Pass);
    // In the board's list either can be the first.
    for (n, text) in [COLOUR, PLACE].into_iter().enumerate() {
        let (child, ids) = match n {
            0 => (None, ids.clone()),
            _ => {
                let child = given(hook(&board, "30s"), &call(&two).to_string());
                let new = up(&board, 4).into_iter().filter(|id| !ids.contains(id));
                (Some(child), new.collect())
            }
        };
        let before = proxy.seen().len();
        let mut command = board.command("engineering", &["hook", "chat-went-on"]);
        command.env("KEELBOARD_URL", format!("http://{}", proxy.addr));
        let said = told(&two, &json!({ "answers": { text: "Blue" } }));
        assert_eq!(ended(given(command, &said.to_string())).1, "");
        let seen = proxy.seen().split_off(before);
        let called = seen.iter().filter_map(|request| {
            let request = String::from_utf8_lossy(request);
            let path = request.strip_prefix("POST /api/agent/")?;
            Some(path.split(' ').next()?.to_owned())
        });
        assert_eq!(called.collect::<Vec<_>>(), ["relay", "withdraw"]);
        assert_eq!(relayed(&board, &ids[n]).0, "b");
        assert_eq!(ask_of(&board, &ids[1 - n])["status"], "withdrawn");
        if let Some(child) = child {
            ended(child);
        }
    }
    ended(child);
}

#[test]
fn a_note_with_later_reaches_claude_also_if_the_relays_reply_is_lost() {
    let board = Served::new();
    let one = [question(COLOUR)];
    let child = given(hook(&board, "30s"), &call(&one).to_string());
    let id = up(&board, 1).remove(0);
    says(&board, &id, Some("later"), "Ask Anna.");
    let is_first = std::sync::atomic::AtomicBool::new(true);
    let proxy = Proxy::new(board.addr, move |_, request| {
        let is_relay = request.starts_with("POST /api/agent/relay");
        match is_relay && is_first.swap(false, std::sync::atomic::Ordering::Relaxed) {
            true => Act::Cut(9),
            false => Act::Pass,
        }
    });
    let mut command = board.command("engineering", &["hook", "chat-went-on"]);
    command.env("KEELBOARD_URL", format!("http://{}", proxy.addr));
    let said = told(&one, &json!({ "answers": { COLOUR: "Blue" } }));
    let (reply, err) = ended(given(command, &said.to_string()));
    let context = reply["additionalContext"].as_str().unwrap_or(&err);
    assert!(context.contains("Ask Anna."), "{context}");
    assert_eq!(relayed(&board, &id).0, "b");
    ended(child);
}

/// An older board has no relay, and the reason says it: the hook that waits knows that too.
#[test]
fn the_waiting_hook_knows_the_chats_answer_in_a_reason() {
    let board = Served::new();
    let two = call(&[question(COLOUR), question(PLACE)]).to_string();
    let child = given(hook(&board, "30s"), &two);
    let ids = up(&board, 2);
    let reason = "Answered in the chat: Blue";
    let withdraw = [
        "withdraw-ask",
        &ids[0],
        "--version",
        "1",
        "--reason",
        reason,
    ];
    let done = board.command("engineering", &withdraw).output().unwrap();
    assert!(done.status.success(), "{done:?}");
    assert_eq!(ended(child).0, Value::Null);
    assert_eq!(ask_of(&board, &ids[1])["status"], "open");
}

#[test]
fn an_ask_that_the_owner_reopened_or_another_agent_corrected_is_left_to_them() {
    let board = Served::new();
    let asked = [question(COLOUR)];
    let said = told(&asked, &json!({ "answers": { COLOUR: "Blue" } }));
    let child = given(hook(&board, "30s"), &call(&asked).to_string());
    let id = up(&board, 1).remove(0);
    chat_went_on(&board, &said);
    assert_eq!(relayed(&board, &id), (json!("b"), json!("")));
    ended(child);
    let reopened = id.clone();
    board.store(move |s| s.reopen(&reopened).unwrap());
    chat_went_on(&board, &said);
    chat_went_on(&board, &over("Stop"));
    assert_eq!(ask_of(&board, &id)["status"], "open");

    let child = given(hook(&board, "30s"), &call(&asked).to_string());
    let other = up(&board, 2).into_iter().find(|new| *new != id).unwrap();
    let mut ask = ask_of(&board, &other);
    ask["question"] = "Which shop is deleted?".into();
    board.write("other.json", &ask);
    let push = [
        "create-or-update-ask",
        &other,
        "other.json",
        "--version",
        "1",
    ];
    let pushed = board.command("engineering", &push).output().unwrap();
    assert!(pushed.status.success(), "{pushed:?}");
    chat_went_on(&board, &said);
    assert_eq!(ask_of(&board, &other)["status"], "open");
    assert_eq!(ended(child).0, Value::Null);
}

#[test]
fn a_question_closed_in_the_chat_leaves_the_board_at_the_end_of_the_turn() {
    let board = Served::new();
    let input = call(&[question(COLOUR)]);
    for (n, event) in ["Stop", "Interrupt", "SessionEnd"].into_iter().enumerate() {
        // The chat may even be faster than the ask: there is nothing to end yet.
        let said = json!({ "answers": { COLOUR: "Blue" } });
        chat_went_on(&board, &told(&[question(COLOUR)], &said));
        let child = given(hook(&board, "30s"), &input.to_string());
        up(&board, n + 1);
        assert_eq!(statuses(&board).iter().filter(|s| *s == "open").count(), 1);
        chat_went_on(&board, &over(event));
        // At once, and not when the hook that waits gives up.
        assert_eq!(statuses(&board), vec!["withdrawn"; n + 1], "{event}");
        assert_eq!(ended(child).0, Value::Null, "{event}");
    }
}

#[test]
fn answers_in_both_places_at_once_end_the_ask() {
    let board = Served::new();
    let input = call(&[question(COLOUR)]);
    let said = json!({ "answers": { COLOUR: "Red" } });
    for n in 0..5 {
        let child = given(hook(&board, "30s"), &input.to_string());
        let known = up(&board, n + 1);
        let id = known
            .iter()
            .find(|id| ask_of(&board, id)["status"] == "open");
        let chat = board.command("engineering", &["hook", "chat-went-on"]);
        let chat = given(chat, &told(&[question(COLOUR)], &said).to_string());
        let id = id.unwrap().clone();
        // Refused if the chat was first.
        board.store(move |s| {
            let asked = s.ask(&id).unwrap().unwrap();
            let given = AnswerIn {
                choice: Some("b".into()),
                for_created_at: asked.doc["createdAt"].as_str().unwrap().into(),
                ask_version: asked.version,
                via: Some(Via::Page { browser: None }),
                ..AnswerIn::default()
            };
            let _ = s.answer_ask(&id, given);
        });
        assert_eq!(ended(chat).0, Value::Null);
        let (reply, _) = ended(child);
        assert!(reply.is_null() || answers(&reply) == &json!({ COLOUR: "Blue" }));
        assert!(!statuses(&board).contains(&json!("open")));
    }
}

#[test]
fn an_answer_that_a_program_gave_waits_for_the_owner() {
    let board = Served::new();
    let child = given(hook(&board, "30s"), &call(&[question(COLOUR)]).to_string());
    let id = up(&board, 1).remove(0);
    says_by(&board, &id, Some("a"), "", Via::Direct);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(statuses(&board), ["open"]);
    says(&board, &id, Some("b"), "");
    assert_eq!(answers(&ended(child).0), &json!({ COLOUR: "Blue" }));

    // Nor does it become the owner's when another agent settles it.
    let child = given(hook(&board, "30s"), &call(&[question(COLOUR)]).to_string());
    let id = up(&board, 2).into_iter().find(|new| *new != id).unwrap();
    says_by(&board, &id, Some("a"), "", Via::Direct);
    let settle = [
        "settle-answer",
        &id,
        "--answer",
        "1",
        "--record",
        "another agent",
    ];
    let settled = board.command("engineering", &settle).output().unwrap();
    assert!(settled.status.success(), "{settled:?}");
    assert_eq!(ended(child).0, Value::Null);
}

#[test]
fn a_note_with_later_stays_where_agents_can_read_it() {
    let board = Served::new();
    let mut known = Vec::new();
    for ends in ["the turn", "the time", "the session"] {
        let wait = if ends == "the time" { "2s" } else { "30s" };
        let child = given(hook(&board, wait), &call(&[question(COLOUR)]).to_string());
        let all = up(&board, known.len() + 1);
        let id = all.into_iter().find(|id| !known.contains(id)).unwrap();
        says(&board, &id, Some("later"), "Check the price first.");
        if ends == "the turn" {
            chat_went_on(&board, &over("Stop"));
        }
        if ends != "the time" {
            signal("-TERM", child.id());
        }
        assert_eq!(ended(child).0, Value::Null);
        assert_eq!(ask_of(&board, &id)["status"], "open", "{ends}");
        known.push(id);
    }
}

/// By a newer or older board than this program, which checks an ask itself before.
#[test]
fn an_ask_that_the_board_refuses_takes_the_others_back() {
    let board = Served::new();
    let proxy = Proxy::new(board.addr, |_, request| {
        match request.starts_with("POST /api/agent/push") && request.contains(PLACE) {
            true => says_back(
                "422 Unprocessable Content",
                r#"{"code":"invalid","message":"x"}"#,
            ),
            false => Act::Pass,
        }
    });
    let mut command = hook(&board, "30s");
    command.env("KEELBOARD_URL", format!("http://{}", proxy.addr));
    let two = call(&[question(COLOUR), question(PLACE)]).to_string();
    let (reply, err) = ended(given(command, &two));
    assert_eq!(reply, Value::Null, "{err}");
    assert_eq!(statuses(&board), ["withdrawn"], "{err}");
}

#[test]
fn an_ask_whose_push_got_no_reply_is_taken_back() {
    let board = Served::new();
    let proxy = Proxy::new(board.addr, |_, request| {
        match request.starts_with("POST /api/agent/push") {
            true => Act::Cut(9),
            false => Act::Pass,
        }
    });
    let mut command = hook(&board, "30s");
    command.env("KEELBOARD_URL", format!("http://{}", proxy.addr));
    let (reply, err) = ended(given(command, &call(&[question(COLOUR)]).to_string()));
    assert_eq!(reply, Value::Null, "{err}");
    assert_eq!(statuses(&board), ["withdrawn"], "{err}");
}

#[test]
fn an_ask_that_the_owner_removes_or_another_agent_changes_is_no_answer() {
    let board = Served::new();
    let two = call(&[question(COLOUR), question(PLACE)]).to_string();
    let child = given(hook(&board, "30s"), &two);
    let id = up(&board, 2).remove(1);
    board.store(move |s| s.remove(&id, None).unwrap());
    assert_eq!(ended(child).0, Value::Null);
    let other = up(&board, 2).remove(0);
    let reason = ask_of(&board, &other)["withdrawReason"].clone();
    assert!(!reason.as_str().unwrap().contains("in time"), "{reason}");
    let inbox = board
        .command("engineering", &["read-answers"])
        .output()
        .unwrap();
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
        let push = [
            "create-or-update-ask",
            &ids[0],
            "other.json",
            "--version",
            "1",
        ];
        let pushed = board.command("engineering", &push).output().unwrap();
        assert!(pushed.status.success(), "{pushed:?}");
        if !is_answered {
            says(&board, &ids[0], Some("b"), "");
        }
        let (reply, err) = ended(child);
        assert_eq!(reply, Value::Null, "{field}: {err}");
        assert!(
            err.contains("another agent has changed it"),
            "{field}: {err}"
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
        "settle-answer",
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
    assert_eq!(
        answers(&ended(child).0),
        &json!({ COLOUR: "Blue", PLACE: "Red" })
    );
    assert!(started.elapsed() < Duration::from_secs(10));

    // The board does it, and no reply comes through.
    let ids = up(&board, 2);
    let proxy = Proxy::new(board.addr, |_, request| {
        match request.starts_with("POST /api/agent/settle") {
            true => Act::Cut(9),
            false => Act::Pass,
        }
    });
    let mut command = hook(&board, "60s");
    command.env("KEELBOARD_URL", format!("http://{}", proxy.addr));
    let child = given(command, &call(&[question(COLOUR)]).to_string());
    let mut new = up(&board, 3);
    new.retain(|id| !ids.contains(id));
    says(&board, &new[0], Some("b"), "");
    assert_eq!(answers(&ended(child).0), &json!({ COLOUR: "Blue" }));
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
    // Nor does it see the settings of whoever runs the tests.
    shell.env_clear();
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
    assert_eq!(answers(&ended(child).0), &json!({ COLOUR: "Blue" }));
}

/// The hook of a dialog that has `addr` for the board.
fn dialog(board: &Served, addr: SocketAddr, questions: &[Value]) -> Child {
    let mut command = noting(board);
    command.env("KEELBOARD_URL", format!("http://{addr}"));
    given(command, &call(questions).to_string())
}

/// How many dialogs of any session are noted as open.
fn dialogs(board: &Served) -> usize {
    let notes = std::fs::read_dir(board.dir.join(".keelboard/_sessions"));
    let names = notes.into_iter().flatten().flatten().map(|n| n.file_name());
    names
        .filter(|name| name.to_str().unwrap().ends_with(".dialog"))
        .count()
}

fn open(board: &Served) -> Vec<Value> {
    let open = asks(board)
        .into_iter()
        .filter(|(_, ask)| ask["status"] == "open");
    open.map(|(_, ask)| ask["question"].clone()).collect()
}

/// Nothing would put the question up after this hook, and no dialog waits for it.
#[test]
fn a_dialog_waits_for_a_board_that_is_slow_or_starts_again() {
    let mut board = Served::new();
    let proxy = Proxy::new(board.addr, |_, _| {
        std::thread::sleep(Duration::from_millis(800));
        Act::Pass
    });
    let slow = dialog(&board, proxy.addr, &[question(COLOUR)]);
    let id = up(&board, 1).remove(0);
    says(&board, &id, Some("b"), "");
    assert_eq!(answers(&ended(slow).0), &json!({ COLOUR: "Blue" }));
    board.stop();
    let restarted = dialog(&board, board.addr, &[question(PLACE)]);
    std::thread::sleep(Duration::from_secs(1));
    board.start();
    until(|| (open(&board) == [PLACE]).then_some(()));
    let id = up(&board, 2).into_iter().find(|new| *new != id).unwrap();
    says(&board, &id, Some("a"), "");
    assert_eq!(answers(&ended(restarted).0), &json!({ PLACE: "Red" }));
}

#[test]
fn a_dialog_gives_up_quietly_where_nothing_listens() {
    let board = Served::new();
    let nobody = "127.0.0.1:1".parse().unwrap();
    let started = Instant::now();
    let (reply, err) = ended(dialog(&board, nobody, &[question(COLOUR)]));
    assert_eq!(reply, Value::Null);
    assert!(err.contains("in the chat only"), "{err}");
    let took = started.elapsed();
    let some = Duration::from_secs(3)..Duration::from_secs(25);
    assert!(some.contains(&took), "{took:?}");
}

/// The hook that ends it finds nothing on the board yet, or one of two.
#[test]
fn a_dialog_that_ends_while_its_questions_are_on_their_way_leaves_none() {
    let two = [question(COLOUR), question(PLACE)];
    let said = told(
        &two,
        &json!({ "answers": { COLOUR: "Blue", PLACE: "Red" } }),
    );
    let ends = [&said, &over("Stop"), &over("Interrupt")];
    for (held, before) in [
        ("GET /api/agent/inbox/peek", 0),
        ("POST /api/agent/push", 0),
        ("POST /api/agent/push", 1),
    ] {
        for end in ends {
            let mut board = Served::new();
            // As the real one. The hook is to see the end before it waits.
            board.stop();
            board.poll_wait = Duration::from_secs(25);
            board.start();
            let (come, sent) = channel();
            let (done, is_over) = channel::<()>();
            let mut passed = 0;
            let passing = std::sync::Mutex::new(move |request: &str| {
                if request.starts_with(held) {
                    passed += 1;
                    if passed == before + 1 {
                        come.send(()).unwrap();
                        is_over.recv_timeout(SOON).unwrap();
                    }
                }
            });
            let proxy = Proxy::new(board.addr, move |_, request| {
                passing.lock().unwrap()(request);
                Act::Pass
            });
            let hook = dialog(&board, proxy.addr, &two);
            sent.recv_timeout(SOON).unwrap();
            chat_went_on(&board, end);
            done.send(()).unwrap();
            let started = Instant::now();
            let (reply, err) = ended(hook);
            assert_eq!(reply, Value::Null);
            assert!(err.contains("the dialog there is over"), "{err}");
            assert!(started.elapsed() < Duration::from_secs(10));
            let statuses = statuses(&board);
            let left = match (held, before) {
                ("GET /api/agent/inbox/peek", _) => vec![],
                (_, 0) => vec!["withdrawn"],
                // What was up has the chat's answer.
                _ if *end == said => vec!["settled", "withdrawn"],
                _ => vec!["withdrawn"; 2],
            };
            assert_eq!(statuses, left, "{held} {before} {end}");
            assert_eq!(dialogs(&board), 0);
        }
    }
}

#[test]
fn a_dialog_that_ends_while_the_board_is_away_is_taken_back_once_it_is_there() {
    let two = [question(COLOUR), question(PLACE)];
    let said = told(
        &two,
        &json!({ "answers": { COLOUR: "Blue", PLACE: "Red" } }),
    );
    let ends = |end: Value| {
        let mut board = Served::new();
        let hook = dialog(&board, board.addr, &two);
        up(&board, 2);
        board.stop();
        let mut command = board.command("engineering", &["hook", "chat-went-on"]);
        command.env("HOME", &board.dir);
        let started = Instant::now();
        let (_, err) = ended(given(command, &end.to_string()));
        assert!(err.contains("in the chat only"), "{err}");
        assert!(started.elapsed() < Duration::from_secs(3));
        // The hook has given up its last look by then, and a first try to take them back.
        std::thread::sleep(Duration::from_secs(11));
        board.start();
        let (reply, err) = ended(hook);
        assert_eq!(reply, Value::Null);
        assert!(err.contains("the dialog there is over"), "{err}");
        assert_eq!(statuses(&board), ["withdrawn"; 2], "{end}");
    };
    std::thread::scope(|all| {
        for end in [said, over("Stop"), over("Interrupt")] {
            all.spawn(|| ends(end));
        }
    });
}

/// A computer can be so busy that the owner, or another hook, is faster than the start of this one.
#[test]
fn a_dialog_that_is_over_before_its_hook_begins_leaves_nothing_and_the_same_one_again_goes_up() {
    let board = Served::new();
    let asked = [question(COLOUR)];
    let marked = || {
        let mut before = call(&asked);
        before["hook_event_name"] = "PreToolUse".into();
        let mut command = board.command("engineering", &["hook", "say-where"]);
        command.env("HOME", &board.dir);
        let (reply, _) = ended(given(command, &before.to_string()));
        let mut marked = call(&asked);
        marked["tool_input"] = reply["updatedInput"].clone();
        marked.to_string()
    };
    let input = marked();
    assert_eq!(dialogs(&board), 1);
    let said = json!({ "answers": { COLOUR: "Blue" } });
    chat_went_on(&board, &told(&asked, &said));
    let (reply, err) = ended(given(noting(&board), &input));
    assert_eq!(reply, Value::Null);
    assert!(err.contains("the dialog there is over"), "{err}");
    assert_eq!((asks(&board).len(), dialogs(&board)), (0, 0));

    let again = given(noting(&board), &marked());
    let id = up(&board, 1).remove(0);
    says(&board, &id, Some("a"), "");
    assert_eq!(answers(&ended(again).0), &json!({ COLOUR: "Red" }));
    chat_went_on(&board, &told(&asked, &said));
    assert_eq!(dialogs(&board), 0);
}

#[test]
fn the_end_of_one_dialog_leaves_the_others_and_the_question_in_a_text() {
    let mut board = Served::new();
    board.stop();
    let first = dialog(&board, board.addr, &[question(COLOUR)]);
    let second = dialog(&board, board.addr, &[question(PLACE)]);
    let mut elsewhere = call(&[question(COLOUR)]);
    elsewhere["session_id"] = "5e55-2".into();
    let elsewhere = given(noting(&board), &elsewhere.to_string());
    until(|| (dialogs(&board) == 3).then_some(()));
    let went_on = |input: &Value| {
        let mut command = board.command("engineering", &["hook", "chat-went-on"]);
        command.env("HOME", &board.dir);
        ended(given(command, &input.to_string()));
    };
    went_on(&told(
        &[question(COLOUR)],
        &json!({ "answers": { COLOUR: "Blue" } }),
    ));
    // Nor does a message end one, such as what the owner sends while it is open.
    went_on(&prompt("By the way"));
    assert_eq!(dialogs(&board), 2);
    board.start();
    assert!(ended(first).1.contains("the dialog there is over"));
    up(&board, 2);
    in_text(&board, REPORT);
    let mut left = open(&board);
    left.sort_by_key(ToString::to_string);
    assert_eq!(left, [PLACE, ASKED, COLOUR]);

    chat_went_on(&board, &prompt("Blue"));
    assert_eq!(open(&board).len(), 2);
    chat_went_on(&board, &over("Stop"));
    assert_eq!(open(&board), [COLOUR], "of the other session");
    assert_eq!(ended(second).0, Value::Null);
    signal("-TERM", elsewhere.id());
    ended(elsewhere);
}

/// The board was busy as the owner answered, and the wait of the hook goes on there.
#[test]
fn a_dialog_that_ended_unheard_is_off_the_board_before_the_boards_wait_is_over() {
    let mut board = Served::new();
    board.stop();
    board.poll_wait = Duration::from_secs(25);
    board.start();
    let hook = dialog(&board, board.addr, &[question(COLOUR)]);
    up(&board, 1);
    let mut ends = board.command("engineering", &["hook", "chat-went-on"]);
    ends.env("KEELBOARD_URL", "http://127.0.0.1:1")
        .env("HOME", &board.dir);
    let started = Instant::now();
    ended(given(ends, &over("Stop").to_string()));
    assert_eq!(ended(hook).0, Value::Null);
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(statuses(&board), ["withdrawn"]);
}

/// The hook of the dialog sees that it is over while the other one is still at the board. Killed, that one leaves the ask.
#[test]
fn the_chats_answer_is_on_the_board_before_the_dialogs_hook_takes_the_rest_back() {
    // What the owner puts off while the two are at it stays.
    for (is_killed, is_put_off) in [(false, false), (true, false), (true, true)] {
        let board = Served::new();
        let asked = [question(COLOUR)];
        let waits = dialog(&board, board.addr, &asked);
        let id = up(&board, 1).remove(0);
        let (come, sent) = channel();
        let proxy = Proxy::new(board.addr, move |_, request| {
            if request.starts_with("POST /api/agent/relay") {
                come.send(()).unwrap();
                // The hook that waits looks twice in that time.
                std::thread::sleep(Duration::from_secs(3));
                if is_killed {
                    return Act::Say(String::new());
                }
            }
            Act::Pass
        });
        let mut ends = board.command("engineering", &["hook", "chat-went-on"]);
        ends.env("KEELBOARD_URL", format!("http://{}", proxy.addr))
            .env("HOME", &board.dir);
        let said = told(&asked, &json!({ "answers": { COLOUR: "Blue" } }));
        let mut ends = given(ends, &said.to_string());
        sent.recv_timeout(SOON).unwrap();
        if is_put_off {
            // The hook that waits has seen the end by then, and read the ask.
            std::thread::sleep(Duration::from_secs(2));
            says(&board, &id, Some("later"), "On Friday.");
        }
        if is_killed {
            ends.kill().unwrap();
            ends.wait().unwrap();
            assert_eq!(ended(waits).0, Value::Null);
            let left = if is_put_off { "open" } else { "withdrawn" };
            assert_eq!(statuses(&board), [left]);
        } else {
            assert_eq!(ended(ends).1, "");
            assert_eq!(relayed(&board, &id).0, "b");
            assert_eq!(ended(waits).0, Value::Null);
        }
    }
}

/// The hook has given up on a push, with the ask on the board, and tries to take it back.
#[test]
fn an_answer_in_the_chat_comes_first_also_while_an_ask_is_being_taken_back() {
    let board = Served::new();
    let asked = [question(COLOUR)];
    let is_away = Arc::new(AtomicBool::new(true));
    let away = Arc::clone(&is_away);
    let proxy = Proxy::new(board.addr, move |n, request| {
        let is_push = request.starts_with("POST /api/agent/push");
        match n > 0 && away.load(Ordering::Relaxed) {
            true if is_push => Act::Cut(0),
            true => Act::Say(String::new()),
            false => Act::Pass,
        }
    });
    let waits = dialog(&board, proxy.addr, &asked);
    let id = up(&board, 1).remove(0);
    // The push has given up by then.
    std::thread::sleep(Duration::from_secs(10));
    let relaying = Proxy::new(board.addr, move |_, request| {
        if request.starts_with("POST /api/agent/relay") {
            is_away.store(false, Ordering::Relaxed);
            std::thread::sleep(Duration::from_secs(4));
        }
        Act::Pass
    });
    let mut ends = board.command("engineering", &["hook", "chat-went-on"]);
    ends.env("KEELBOARD_URL", format!("http://{}", relaying.addr))
        .env("HOME", &board.dir);
    let said = told(&asked, &json!({ "answers": { COLOUR: "Blue" } }));
    assert_eq!(ended(given(ends, &said.to_string())).1, "");
    assert_eq!(relayed(&board, &id).0, "b");
    assert_eq!(ended(waits).0, Value::Null);
}

/// After Esc Claude Code ends the hook, and kills it when that takes longer than a second or so.
#[test]
fn a_dialog_that_was_interrupted_while_the_board_was_away_goes_with_the_owners_next_message() {
    let mut board = Served::new();
    let mut hook = dialog(&board, board.addr, &[question(COLOUR)]);
    let id = up(&board, 1).remove(0);
    board.stop();
    let mut ends = board.command("engineering", &["hook", "chat-went-on"]);
    ends.env("HOME", &board.dir);
    ended(given(ends, &over("Interrupt").to_string()));
    hook.kill().unwrap();
    hook.wait().unwrap();
    board.start();
    let next = dialog(&board, board.addr, &[question(PLACE)]);
    up(&board, 2);
    chat_went_on(&board, &prompt("Rather something else"));
    assert_eq!(ask_of(&board, &id)["status"], "withdrawn");
    assert_eq!(open(&board), [PLACE], "that dialog is still there");
    signal("-TERM", next.id());
    ended(next);
}

/// The board has the question, and nothing says that its dialog is still there.
#[test]
fn a_message_takes_no_dialog_off_where_nothing_can_be_noted() {
    let board = Served::new();
    // In the place of the folder for the notes.
    std::fs::write(board.dir.join(".keelboard"), "").unwrap();
    let hook = dialog(&board, board.addr, &[question(COLOUR)]);
    let id = up(&board, 1).remove(0);
    chat_went_on(&board, &prompt("By the way"));
    assert_eq!(open(&board), [COLOUR]);
    says(&board, &id, Some("a"), "");
    assert_eq!(answers(&ended(hook).0), &json!({ COLOUR: "Red" }));
}

#[test]
fn a_killed_hook_leaves_no_note_behind_the_end_of_the_turn() {
    let mut board = Served::new();
    board.stop();
    let mut killed = dialog(&board, board.addr, &[question(COLOUR)]);
    until(|| (dialogs(&board) == 1).then_some(()));
    killed.kill().unwrap();
    killed.wait().unwrap();
    assert_eq!(dialogs(&board), 1);
    board.start();
    chat_went_on(&board, &over("Stop"));
    assert_eq!((dialogs(&board), asks(&board).len()), (0, 0));
}

#[test]
fn previews_are_on_the_board_as_they_stand() {
    let board = Served::new();
    let mut asked = question(COLOUR);
    let labels = ["Red", "Blue", "Green", "None"];
    let options = labels.map(|label| json!({ "label": label, "preview": "" }));
    asked["options"] = options.to_vec().into();
    asked["options"][0]["preview"] = "<b>+---+\n| x |\n+---+</b>\n".into();
    asked["options"][1]["preview"] = "```\nx\n```".into();
    let child = given(hook(&board, "30s"), &call(&[asked]).to_string());
    let id = up(&board, 1).remove(0);
    let shown = &ask_of(&board, &id)["context"];
    assert_eq!(shown[0], "Red:\n```\n<b>+---+\n| x |\n+---+</b>\n```");
    assert_eq!(shown[1], "Blue:\n````\n```\nx\n```\n````");
    says(&board, &id, Some("a"), "");
    assert_eq!(answers(&ended(child).0), &json!({ COLOUR: "Red" }));
}

/// The end of a turn, with Claude's last message.
fn said(message: &str) -> Value {
    let mut over = over("Stop");
    over["last_assistant_message"] = message.into();
    over["prompt_id"] = "p1".into();
    over
}

fn prompt(text: &str) -> Value {
    let mut sent = over("UserPromptSubmit");
    sent["prompt"] = text.into();
    sent
}

fn question_in_text(board: &Served, addr: SocketAddr) -> Command {
    let mut command = board.command("engineering", &["hook", "question-in-text"]);
    command
        .env("KEELBOARD_URL", format!("http://{addr}"))
        .env("HOME", &board.dir);
    command
}

/// What the hook says for the debug log. It never has anything for Claude.
fn quiet(child: Child) -> String {
    let (reply, err) = ended(child);
    assert_eq!(reply, Value::Null);
    err
}

fn in_text(board: &Served, message: &str) -> String {
    let command = question_in_text(board, board.addr);
    quiet(given(command, &said(message).to_string()))
}

/// The questions of the session's chat, or of any, that are up.
fn waiting(board: &Served) -> Vec<String> {
    let asks = asks(board).into_iter().map(|(_, ask)| ask);
    let open = asks.filter(|ask| ask["status"] == "open" && ask["refs"]["call"].is_null());
    open.map(|ask| ask["question"].as_str().unwrap().into())
        .collect()
}

fn push(board: &Served, id: &str, ask: &Value) {
    let push = board.command("engineering", &["create-or-update-ask", id, "-"]);
    assert!(given(push, &ask.to_string()).wait().unwrap().success());
}

const REPORT: &str = "The page is ready. It has one button.\n\nWhich colour does it get?";
const ASKED: &str = "Which colour does it get?";
const NEXT: &str = "And where does it go?";

#[test]
fn a_question_at_the_end_of_a_message_only_says_that_the_session_waits() {
    let board = Served::new();
    assert_eq!(in_text(&board, REPORT), "");
    let id = up(&board, 1).remove(0);
    let ask = ask_of(&board, &id);
    assert_eq!(
        (&ask["title"], &ask["question"]),
        (&json!(ASKED), &json!(ASKED))
    );
    assert_eq!(ask["refs"], json!({ "session": "5e55", "folder": "shop" }));
    for left_out in ["options", "context", "blocks"] {
        assert_eq!(ask[left_out], Value::Null, "{left_out}");
    }
    // The end of this turn or of a later one, and Esc.
    for event in ["Stop", "Interrupt"] {
        chat_went_on(&board, &over(event));
    }
    // The plugin of an older release calls these two at the end of a turn, and this one with a time.
    let where_it_is = board.command("engineering", &["hook", "say-where"]);
    quiet(given(where_it_is, &said(REPORT).to_string()));
    let args = ["hook", "question-in-text", "--wait", "72h"];
    let older = board.command("engineering", &args);
    let twice = quiet(given(older, &said(REPORT).to_string()));
    assert!(twice.contains("on the board already"), "{twice}");
    assert_eq!(waiting(&board), [ASKED]);

    let long = format!("{}?", "x".repeat(900));
    in_text(&board, &long);
    let shown = waiting(&board).remove(0);
    assert!(
        shown.chars().count() == 300 && shown.ends_with('…'),
        "{shown}"
    );
}

#[test]
fn a_message_without_a_question_or_a_project_without_a_board_costs_nothing() {
    let board = Served::new();
    for message in ["", "Done.", "The page asks \"Which colour?\""] {
        in_text(&board, message);
    }
    // Nobody could go there.
    for (name, value) in [
        ("CLAUDE_CODE_SESSION_ATTENDED", "0"),
        ("CLAUDE_CODE_ENTRYPOINT", "sdk-cli"),
    ] {
        let mut command = question_in_text(&board, board.addr);
        command.env(name, value);
        let err = quiet(given(command, &said(REPORT).to_string()));
        assert!(err.contains("nobody is at"), "{err}");
    }
    let mut of_subagent = said(REPORT);
    of_subagent["agent_id"] = "a9".into();
    let command = question_in_text(&board, board.addr);
    quiet(given(command, &of_subagent.to_string()));
    // The home folder is no project.
    let mut command = keelboard(&board.dir, &["hook", "question-in-text"]);
    command.env("KEELBOARD_PROJECT_DIR", &board.dir);
    command.env("HOME", &board.dir);
    let files = || std::fs::read_dir(&board.dir).unwrap().count();
    let before = files();
    let err = quiet(given(command, &said(REPORT).to_string()));
    assert!(err.contains("it is no project"), "{err}");
    assert_eq!((asks(&board).len(), files()), (0, before));
}

#[test]
fn it_goes_with_the_owners_next_message_with_a_clear_and_with_the_next_question() {
    let board = Served::new();
    let mut elsewhere = said(REPORT);
    elsewhere["session_id"] = "0ther".into();
    let command = question_in_text(&board, board.addr);
    quiet(given(command, &elsewhere.to_string()));
    push(
        &board,
        "pictures-1",
        &json!({ "title": "x", "question": "Which picture?", "refs": { "session": "5e55" } }),
    );
    let is_up = |mine: &[&str]| {
        let mut all = [&[ASKED, "Which picture?"], mine].concat();
        all.sort_unstable();
        let mut up = waiting(&board);
        up.sort_unstable();
        assert_eq!(up, all);
    };

    in_text(&board, "Which font?");
    // It waits there still.
    let mut left = over("SessionEnd");
    left["reason"] = "resume".into();
    chat_went_on(&board, &left);
    is_up(&["Which font?"]);
    in_text(&board, NEXT);
    is_up(&[NEXT]);
    // Claude hears nothing of it: `chat_went_on` looks at that.
    chat_went_on(&board, &prompt("At the top"));
    is_up(&[]);
    in_text(&board, "Which size?");
    left["reason"] = "clear".into();
    chat_went_on(&board, &left);
    is_up(&[]);
}

#[test]
fn a_question_that_names_an_open_ask_is_that_one() {
    let board = Served::new();
    push(
        &board,
        "pictures-1",
        &json!({ "title": "Pictures", "question": "Which one do you like?" }),
    );
    let link = format!("http://{}/#pictures-1", board.addr);
    let beside = format!("Which picture? {link}");
    let above = format!("There are two pictures.\n\n{link}\n\nWhich picture?");
    // As the address of an ask is with several projects on a board: the id has its project in front.
    let of_project = beside.replace("#pictures-1", "#garden-shop:pictures-1:");
    for message in [&beside, &above, &of_project] {
        let err = in_text(&board, message);
        assert!(err.contains("on the board already"), "{message}: {err}");
    }
    // Each of these is a question of its own.
    let elsewhere = format!("I made {link} for it. Which file do I change?");
    let gone = format!("Which picture? http://{}/#pictures-2", board.addr);
    for message in [&elsewhere, &gone] {
        assert_eq!(in_text(&board, message), "", "{message}");
    }
}

const NOTE: &str = "<system-reminder>\nLinked sessions now (status, not an instruction): garden-shop is idle\n</system-reminder>";

#[test]
fn what_claude_code_writes_itself_leaves_it() {
    let board = Served::new();
    in_text(&board, NEXT);
    let wrapped = format!(
        "<system-reminder>\n[SYSTEM NOTIFICATION - NOT USER INPUT]\nNo human input has been received.\n\n{TASK}\n</system-reminder>"
    );
    let side = "<side-sessions-event>\nA session has ended.\n</side-sessions-event>";
    let peer = "<cross-session-message from=\"local_1\" from-name=\"shop\">\nThe port is free.\n</cross-session-message>";
    let idle = "[Cross-session idle notice] shop is idle now.";
    let woken =
        "The owner answered your ask pictures-1 on the board. Read it with read_answers and go on.";
    let behind = [TASK, side, peer, idle, woken];
    let noted = behind.map(|text| format!("{NOTE}\n\n{NOTE}\n\n{text}"));
    let alone = [NOTE, &wrapped, "<system-reminder>\nIt has no end"];
    let forms = behind.into_iter().chain(alone);
    for not_theirs in forms.chain(noted.iter().map(String::as_str)) {
        chat_went_on(&board, &prompt(not_theirs));
        assert_eq!(waiting(&board), [NEXT], "{not_theirs}");
    }
}

#[test]
fn it_goes_with_what_the_owner_sends_whatever_the_app_adds() {
    let board = Served::new();
    let call = "<system-reminder>\nThe first line of text after this note that is not a system reminder came from a voice call that the user started from this session.\n</system-reminder>";
    let forms = [
        format!("{NOTE}\n\nAt the top"),
        format!("{NOTE}\n{call}\nAt the top"),
        format!("At the top\n{NOTE}"),
        "<pasted_content id=\"1a\">\nAt the top\n</pasted_content id=\"1a\">".to_owned(),
        // What was run with `!`: the step that the question was about, say.
        format!("{NOTE}\n<bash-input>ssh-add</bash-input><bash-stdout>Added</bash-stdout>"),
        "<create-pr-command>Create a PR</create-pr-command>".to_owned(),
    ];
    let mut sent = forms.map(|form| prompt(&form)).to_vec();
    // A picture alone, before Claude Code 2.1.348.
    sent.push(prompt(""));
    for beside in ["", NOTE] {
        let mut picture = prompt(beside);
        picture["attachments"] = json!([{ "type": "image", "media_type": "image/png" }]);
        sent.push(picture);
    }
    for (n, theirs) in sent.iter().enumerate() {
        let question = format!("Where does heading {n} go?");
        in_text(&board, &question);
        assert_eq!(waiting(&board), [question]);
        chat_went_on(&board, theirs);
        assert_eq!(waiting(&board), [""; 0], "{theirs}");
    }
}

/// The app hands the session a record of what is said in a call, each line as a message.
#[test]
fn the_record_of_a_voice_call_leaves_it_and_the_owners_spoken_message_does_not() {
    let board = Served::new();
    let by_claude = format!("Claude (voice): It asks you this. {NEXT}");
    let by_owner = "User (voice): Tell it to put the heading at the top.".to_owned();
    let noted = format!("{NOTE}\n\n{by_claude}");
    let spoken = "Spoken on a voice call, by a caller who may not know of the latest messages above: At the top";
    let messages = [
        format!("{NOTE}\n{NOTE}\nAt the top"),
        format!("{NOTE}\n{spoken}"),
        // Only the start says that it is the record.
        format!("At the top. You wrote: {by_claude}"),
    ];
    for (n, theirs) in messages.iter().enumerate() {
        let question = format!("Where does heading {n} go?");
        in_text(&board, &question);
        for record in [&by_claude, &by_owner, &noted] {
            chat_went_on(&board, &prompt(record));
            assert_eq!(waiting(&board), [&*question], "{record}");
        }
        chat_went_on(&board, &prompt(theirs));
        assert_eq!(waiting(&board), [""; 0], "{theirs}");
    }
}

/// An older program let the owner answer it on the board, or put it off, and gave it options.
#[test]
fn a_question_that_an_older_program_put_up_is_not_stuck_and_no_answer_is_lost() {
    let board = Served::new();
    // Without the session it is an ask like any other, and takes one.
    let old = |id: &str, is_later: bool, question: &str| {
        let mut ask = json!({ "title": "x", "question": question });
        push(&board, id, &ask);
        if is_later {
            says(&board, id, Some("later"), "Blue");
        }
        ask["refs"] = json!({ "session": "5e55", "hookVersion": "2" });
        ask["options"] = json!([{ "key": "a", "label": "Yes" }]);
        let args = ["create-or-update-ask", id, "-", "--version", "1"];
        let push = board.command("engineering", &args);
        assert!(given(push, &ask.to_string()).wait().unwrap().success());
    };
    let [later, answered, open] = [1, 2, 3].map(|n| format!("claude-0123456789abcde{n}-1"));
    old(&later, true, "Which font?");
    old(&answered, true, "Which size?");
    says(&board, &answered, Some("a"), "");
    old(&open, false, NEXT);
    chat_went_on(&board, &prompt("Go on"));
    let status = |id: &String| ask_of(&board, id)["status"].clone();
    assert_eq!(
        [&later, &answered, &open].map(status),
        ["open", "open", "withdrawn"]
    );
    in_text(&board, REPORT);
    assert_eq!([&later, &answered].map(status), ["open", "open"]);
    says(&board, &later, Some("a"), "");
}

/// Nobody waits for this hook, and nothing would put the question up after it.
#[test]
fn it_waits_for_a_board_that_is_slow_or_starts_again() {
    let mut board = Served::new();
    // The board has it, and the hook hears nothing of that.
    let once = AtomicBool::new(false);
    let proxy = Proxy::new(board.addr, move |_, request| {
        std::thread::sleep(Duration::from_millis(800));
        let is_push = request.starts_with("POST /api/agent/push");
        match is_push && !once.swap(true, Ordering::Relaxed) {
            true => Act::Cut(9),
            false => Act::Pass,
        }
    });
    let slow = given(
        question_in_text(&board, proxy.addr),
        &said(REPORT).to_string(),
    );
    assert_eq!(quiet(slow), "");
    assert_eq!(waiting(&board), [ASKED]);
    board.stop();
    let restarted = given(
        question_in_text(&board, board.addr),
        &said(NEXT).to_string(),
    );
    std::thread::sleep(Duration::from_secs(1));
    board.start();
    assert_eq!(quiet(restarted), "");
    assert_eq!(waiting(&board), [NEXT]);
}

/// Whichever comes first at the board: the line would stay there although nothing waits any more.
#[test]
fn an_owner_who_writes_while_it_is_on_its_way_leaves_no_line() {
    for held in ["GET /api/agent/mine", "POST /api/agent/push"] {
        let board = Served::new();
        let (come, sent) = channel();
        let (done, written) = channel::<()>();
        let proxy = Proxy::new(board.addr, move |_, request| {
            if request.starts_with(held) {
                come.send(()).unwrap();
                written.recv_timeout(SOON).unwrap();
            }
            Act::Pass
        });
        let hook = given(
            question_in_text(&board, proxy.addr),
            &said(REPORT).to_string(),
        );
        sent.recv_timeout(SOON).unwrap();
        chat_went_on(&board, &prompt("Blue"));
        done.send(()).unwrap();
        let err = quiet(hook);
        assert!(err.contains("has written in the session since"), "{err}");
        assert_eq!(waiting(&board), [""; 0], "{held}");
    }
}

/// Both wait for the board, which takes the older one's calls first.
#[test]
fn of_two_questions_that_go_up_at_once_the_later_one_stays() {
    let board = Served::new();
    let (come, sent) = channel();
    let (done, asked) = channel::<()>();
    let proxy = Proxy::new(board.addr, move |n, _| {
        if n == 0 {
            come.send(()).unwrap();
            asked.recv_timeout(SOON).unwrap();
        }
        Act::Pass
    });
    let first = given(
        question_in_text(&board, proxy.addr),
        &said(REPORT).to_string(),
    );
    sent.recv_timeout(SOON).unwrap();
    let second = given(
        question_in_text(&board, board.addr),
        &said(NEXT).to_string(),
    );
    std::thread::sleep(Duration::from_millis(500));
    done.send(()).unwrap();
    quiet(first);
    assert_eq!(quiet(second), "");
    assert_eq!(waiting(&board), [NEXT]);
}

#[test]
fn a_question_that_does_not_get_up_leaves_the_one_before_it_and_one_that_is_just_gone_holds_none_up(
) {
    let board = Served::new();
    in_text(&board, REPORT);
    let older = up(&board, 1).remove(0);
    let proxy = Proxy::new(board.addr, |_, request| {
        match request.starts_with("POST /api/agent/push") {
            true => says_back(
                "507 Insufficient Storage",
                r#"{"code":"disk_full","message":"x"}"#,
            ),
            false => Act::Pass,
        }
    });
    let failed = given(
        question_in_text(&board, proxy.addr),
        &said(NEXT).to_string(),
    );
    assert!(quiet(failed).contains("in the chat only"));
    assert_eq!(waiting(&board), [ASKED]);

    let (come, sent) = channel();
    let (done, removed) = channel::<()>();
    let proxy = Proxy::new(board.addr, move |_, request| {
        if request.starts_with("POST /api/agent/push") && request.contains("replaces") {
            come.send(()).unwrap();
            removed.recv_timeout(SOON).unwrap();
        }
        Act::Pass
    });
    let hook = given(
        question_in_text(&board, proxy.addr),
        &said(NEXT).to_string(),
    );
    sent.recv_timeout(SOON).unwrap();
    board.store(move |s| s.remove(&older, None).map(drop).unwrap());
    done.send(()).unwrap();
    assert_eq!(quiet(hook), "");
    assert_eq!(waiting(&board), [NEXT]);
}

const TASK: &str = "<task-notification>\n<status>completed</status>\n</task-notification>";

/// The end of the turn with this id.
fn ended_as(turn: &str, message: &str) -> Value {
    let mut end = said(message);
    end["prompt_id"] = turn.into();
    end
}

/// What Claude Code calls at the end of a turn, the one that waits and the one that doesn't. Returns what the second says.
fn ends(board: &Served, addr: SocketAddr, end: &Value) -> String {
    let in_text = given(question_in_text(board, addr), &end.to_string());
    chat_went_on(board, end);
    quiet(in_text)
}

/// A turn that `start` has begun, and that ends without a question.
fn works(board: &Served, turn: &str, start: &str) {
    let mut started = prompt(start);
    started["prompt_id"] = turn.into();
    chat_went_on(board, &started);
    ends(board, board.addr, &ended_as(turn, "Done."));
}

/// Whether the session's hooks count the turns after a question.
fn is_counting(board: &Served) -> bool {
    let notes = std::fs::read_dir(board.dir.join(".keelboard/_sessions")).unwrap();
    let mut names = notes.map(|note| note.unwrap().file_name().into_string().unwrap());
    names.any(|name| name.ends_with(".turns"))
}

#[test]
fn a_question_goes_once_the_session_has_ended_three_turns_without_the_owner() {
    let mut board = Served::new();
    ends(&board, board.addr, &ended_as("q1", REPORT));
    works(&board, "t1", TASK);
    // Neither is the count the board's, nor that of one Claude Code.
    board.stop();
    board.start();
    let mut left = over("SessionEnd");
    left["reason"] = "resume".into();
    chat_went_on(&board, &left);
    works(
        &board,
        "t2",
        "[Cross-session idle notice] shop is idle now.",
    );
    assert_eq!(waiting(&board), [ASKED]);
    let woken =
        "The owner answered your ask pictures-1 on the board. Read it with read_answers and go on.";
    works(&board, "t3", woken);
    assert_eq!(waiting(&board), [""; 0]);
    assert!(!is_counting(&board));
}

/// The board is asked for nothing before the last of them, and for nothing after it.
#[test]
fn turns_are_counted_without_the_board() {
    let board = Served::new();
    let proxy = Proxy::new(board.addr, |_, _| Act::Pass);
    let turn = |n: usize| {
        let end = ended_as(&format!("t{n}"), "Done.").to_string();
        quiet(given(question_in_text(&board, proxy.addr), &end));
        proxy.seen().len()
    };
    assert_eq!(turn(0), 0);
    in_text(&board, REPORT);
    assert_eq!((turn(1), turn(2)), (0, 0));
    let last = turn(3);
    assert!(last > 0 && waiting(&board).is_empty());
    assert_eq!((turn(4), turn(5)), (last, last));
}

#[test]
fn each_question_begins_the_count_anew_and_the_owners_message_ends_it() {
    let board = Served::new();
    in_text(&board, REPORT);
    works(&board, "t1", TASK);
    works(&board, "t2", TASK);
    ends(&board, board.addr, &ended_as("q2", NEXT));
    works(&board, "t3", TASK);
    works(&board, "t4", TASK);
    assert_eq!(waiting(&board), [NEXT]);
    chat_went_on(&board, &prompt("At the top"));
    assert_eq!(waiting(&board), [""; 0]);
    assert!(!is_counting(&board));
    ends(&board, board.addr, &ended_as("q3", REPORT));
    works(&board, "t5", TASK);
    assert_eq!(waiting(&board), [ASKED]);
}

/// It names an ask, so it has no line itself, and the one before it still stands there.
#[test]
fn a_question_that_is_on_the_board_already_begins_the_count_anew_too() {
    let board = Served::new();
    let ask = json!({ "title": "Pictures", "question": "Which one do you like?" });
    push(&board, "pictures-1", &ask);
    in_text(&board, REPORT);
    works(&board, "t1", TASK);
    works(&board, "t2", TASK);
    let named = format!("Which picture? http://{}/#pictures-1", board.addr);
    let said = ends(&board, board.addr, &ended_as("q2", &named));
    assert!(said.contains("on the board already"), "{said}");
    works(&board, "t3", TASK);
    works(&board, "t4", TASK);
    assert_eq!(waiting(&board).len(), 2);
    works(&board, "t5", TASK);
    assert_eq!(waiting(&board), ["Which one do you like?"]);
}

#[test]
fn a_step_and_a_permission_stay_however_often_the_session_works() {
    let board = Served::new();
    let step = "👉 Have you signed in?";
    in_text(&board, step);
    let mut behind = ended_as("t0", "Done.");
    // It stands at the prompt, and the session goes on.
    behind["background_tasks"] = json!([{ "id": "a1", "type": "subagent", "status": "running" }]);
    for (tool, line) in [("Bash", TO_RUN), ("ExitPlanMode", "Approve the plan")] {
        prompt_waits(&board, &for_tool(tool));
        for turn in 1..6 {
            behind["prompt_id"] = format!("{tool}{turn}").into();
            ends(&board, board.addr, &behind);
        }
        let mut up = waiting(&board);
        up.sort_unstable();
        assert_eq!(up, [line, step]);
        prompt_over(&board);
    }
}

/// Whatever isn't surely a turn that the session has had by itself leaves the line.
#[test]
fn what_is_no_turn_of_the_session_by_itself_does_not_count() {
    let board = Served::new();
    in_text(&board, REPORT);
    works(&board, "t1", TASK);
    works(&board, "t2", TASK);
    let count = |end: &Value| {
        ends(&board, board.addr, end);
        assert_eq!(waiting(&board), [ASKED], "{end}");
    };
    // The same end once more, also of the turn with the question: another hook has sent Claude on.
    for turn in ["t2", "t1", "p1"] {
        count(&ended_as(turn, "Done."));
    }
    // Without a name it could be the same one too.
    count(&ended_as("", "Done."));
    let mut of_subagent = ended_as("t3", "Done.");
    of_subagent["agent_id"] = "a9".into();
    count(&of_subagent);
    let mut interrupted = over("Interrupt");
    interrupted["prompt_id"] = "t4".into();
    chat_went_on(&board, &interrupted);
    for (turn, record) in [
        ("v1", "Claude (voice): It asks for a colour."),
        ("v2", "User (voice): Hm."),
    ] {
        works(&board, turn, &format!("{NOTE}\n\n{record}"));
        assert_eq!(waiting(&board), [ASKED], "{record}");
    }
    // The owner was there, and had a question of this turn in front of them.
    let asked = [question(PLACE)];
    let mut dialog = told(
        &asked,
        &json!({ "questions": asked, "answers": { PLACE: "Red" } }),
    );
    dialog["prompt_id"] = "t5".into();
    chat_went_on(&board, &dialog);
    count(&ended_as("t5", "Done."));

    works(&board, "t6", TASK);
    assert_eq!(waiting(&board), [""; 0]);
}

#[test]
fn an_end_of_a_turn_that_several_hooks_see_at_once_counts_once() {
    let board = Served::new();
    in_text(&board, REPORT);
    let at_once = |turn: &str| {
        let end = ended_as(turn, "Done.").to_string();
        let hooks = [(); 4].map(|()| given(question_in_text(&board, board.addr), &end));
        for hook in hooks {
            quiet(hook);
        }
    };
    at_once("t1");
    at_once("t2");
    assert_eq!(waiting(&board), [ASKED]);
    at_once("t3");
    assert_eq!(waiting(&board), [""; 0]);
}

/// The turns can be over before the question's own hook has got through to the board.
#[test]
fn a_question_that_is_still_on_its_way_after_three_turns_does_not_stay() {
    let board = Served::new();
    let (come, sent) = channel();
    let (done, worked) = channel::<()>();
    let proxy = Proxy::new(board.addr, move |_, request| {
        if request.starts_with("POST /api/agent/push") {
            come.send(()).unwrap();
            worked.recv_timeout(SOON).unwrap();
        }
        Act::Pass
    });
    let asks = given(
        question_in_text(&board, proxy.addr),
        &said(REPORT).to_string(),
    );
    sent.recv_timeout(SOON).unwrap();
    works(&board, "t1", TASK);
    works(&board, "t2", TASK);
    let third = ended_as("t3", "Done.").to_string();
    let mut third = given(question_in_text(&board, board.addr), &third);
    std::thread::sleep(Duration::from_millis(500));
    assert!(third.try_wait().unwrap().is_none(), "it waits for the line");
    done.send(()).unwrap();
    assert_eq!((quiet(asks), quiet(third)), (String::new(), String::new()));
    assert_eq!(waiting(&board), [""; 0]);
}

/// The third end has counted, and waits its turn behind the hook of a question that has come since.
#[test]
fn the_end_of_the_third_turn_leaves_a_question_that_has_come_meanwhile() {
    let board = Served::new();
    in_text(&board, REPORT);
    works(&board, "t1", TASK);
    works(&board, "t2", TASK);
    let notes = board.dir.join(".keelboard/_sessions");
    let turn = std::fs::File::open(notes.join("asks-5e55")).unwrap();
    turn.lock().unwrap();
    let third = ended_as("t3", "Done.").to_string();
    let third = given(question_in_text(&board, board.addr), &third);
    let has_counted = || {
        let mut files = std::fs::read_dir(&notes)
            .unwrap()
            .map(|f| f.unwrap().path());
        let turns = files.find(|path| path.extension().is_some_and(|end| end == "turns"))?;
        let turns = std::fs::read_to_string(turns).ok()?;
        turns.contains("t3").then_some(())
    };
    until(has_counted);
    // Its hook has its notes elsewhere here, or it would wait for its turn as well.
    let mut next = question_in_text(&board, board.addr);
    next.env("HOME", board.dir.join("elsewhere"));
    quiet(given(next, &ended_as("q2", NEXT).to_string()));
    let ids = asks(&board).into_iter();
    let (id, _) = { ids }.find(|(_, ask)| ask["question"] == NEXT).unwrap();
    std::fs::write(notes.join("asks-5e55"), id).unwrap();
    drop(turn);
    let err = quiet(third);
    assert!(err.contains("has asked another question"), "{err}");
    // This turn has no question that could be there.
    let begins = "keelboard: the end of this turn takes no line off";
    assert!(err.starts_with(begins), "{err}");
    assert_eq!(waiting(&board), [NEXT]);
}

#[test]
fn a_board_that_is_away_at_the_third_turn_loses_the_line_with_a_later_one() {
    let mut board = Served::new();
    in_text(&board, REPORT);
    works(&board, "t1", TASK);
    works(&board, "t2", TASK);
    board.stop();
    let end = |turn: &str| ended_as(turn, "Done.").to_string();
    let mut killed = question_in_text(&board, board.addr);
    killed.stderr(Stdio::null());
    let mut killed = given(killed, &end("t3"));
    std::thread::sleep(Duration::from_secs(1));
    killed.kill().unwrap();
    killed.wait().unwrap();
    // This one waits until the board is there.
    let next = given(question_in_text(&board, board.addr), &end("t4"));
    std::thread::sleep(Duration::from_secs(1));
    board.start();
    assert_eq!(waiting(&board), [ASKED]);
    assert_eq!(quiet(next), "");
    assert_eq!(waiting(&board), [""; 0]);
}

/// Without the sign, and by an older program, it is a question.
#[test]
fn a_step_that_claude_has_marked_is_told_from_a_question() {
    let board = Served::new();
    let marks = |board: &Served| {
        let mut asks = asks(board).into_iter().map(|(_, ask)| ask);
        let ask = asks.find(|ask| ask["status"] == "open").unwrap();
        (ask["refs"]["waits"].clone(), ask["question"].clone())
    };
    for sign in ["👉", "❓ 👉"] {
        let question = format!("{sign} Have you signed in?");
        in_text(&board, &format!("The shop is ready.\n\n{question}"));
        assert_eq!(marks(&board), (json!("step"), json!(question)));
    }
    in_text(&board, "👉 Look at the page.\n\n❓ Which colour?");
    assert_eq!(marks(&board), (Value::Null, json!("❓ Which colour?")));
}

/// As the plugin's module hands it on.
fn prompted(message: &str) -> Value {
    let mut notified = over("Notification");
    notified["message"] = message.into();
    notified
}

fn for_tool(name: &str) -> Value {
    prompted(&format!("Claude needs your permission to use {name}"))
}

fn permission(board: &Served, name: &str, addr: SocketAddr) -> Command {
    let mut command = board.command("engineering", &["hook", name]);
    command
        .env("KEELBOARD_URL", format!("http://{addr}"))
        .env("HOME", &board.dir);
    command
}

fn prompt_waits(board: &Served, input: &Value) -> String {
    let command = permission(board, "permission-waits", board.addr);
    quiet(given(command, &input.to_string()))
}

fn prompt_over(board: &Served) -> String {
    let command = permission(board, "permission-over", board.addr);
    quiet(given(command, &prompted("").to_string()))
}

const TO_RUN: &str = "Allow: run a command";

#[test]
fn a_permission_prompt_has_a_line_until_it_is_answered_and_nothing_of_what_the_tool_gets() {
    let board = Served::new();
    let mut input = for_tool("Bash");
    // No hook gets it today. If one did, it would go no further.
    input["tool_input"] = json!({ "command": "rm tax-2025.pdf" });
    assert_eq!(prompt_waits(&board, &input), "");
    let id = up(&board, 1).remove(0);
    let ask = ask_of(&board, &id);
    let refs =
        json!({ "session": "5e55", "folder": "shop", "waits": "permission", "tool": "Bash" });
    assert_eq!(ask["refs"], refs);
    assert_eq!(
        (&ask["title"], &ask["question"]),
        (&json!(TO_RUN), &json!(TO_RUN))
    );
    assert!(!ask.to_string().contains("tax"), "{ask}");
    assert_eq!(prompt_over(&board), "");
    assert_eq!(waiting(&board), [""; 0]);
    // The next one in the same turn, for the same tool.
    prompt_waits(&board, &for_tool("Bash"));
    assert_eq!(waiting(&board), [TO_RUN]);
    prompt_over(&board);

    // One that Claude Code says more in than a name, and one without any.
    for message in [
        "Claude needs your permission to use Bash(rm tax-2025.pdf)",
        "Claude needs your permission",
        "Allow a connection to tax.example?",
    ] {
        prompt_waits(&board, &prompted(message));
        assert_eq!(waiting(&board), ["Needs your permission"], "{message}");
        assert!(!format!("{:?}", asks(&board)).contains("tax"), "{message}");
        prompt_over(&board);
    }
    assert_eq!(waiting(&board), [""; 0]);
}

#[test]
fn a_dialog_or_a_session_without_anybody_has_no_line_about_a_permission() {
    let board = Served::new();
    let dialog = prompt_waits(&board, &for_tool("AskUserQuestion"));
    assert!(dialog.contains("has its ask"), "{dialog}");
    let mut alone = permission(&board, "permission-waits", board.addr);
    alone.env("CLAUDE_CODE_SESSION_ATTENDED", "0");
    let err = quiet(given(alone, &for_tool("Bash").to_string()));
    assert!(err.contains("nobody is at"), "{err}");
    // Something else than a prompt in its place.
    for input in [over("Stop"), json!("Bash"), json!({})] {
        prompt_waits(&board, &input);
    }
    assert_eq!(asks(&board).len(), 0);
}

#[test]
fn two_prompts_have_one_line_and_a_question_of_the_same_session_stays() {
    let board = Served::new();
    in_text(&board, REPORT);
    prompt_waits(&board, &for_tool("Bash"));
    prompt_waits(&board, &for_tool("Bash"));
    let both = || {
        let mut up = waiting(&board);
        up.sort_unstable();
        up
    };
    assert_eq!(both(), [TO_RUN, ASKED]);
    // Of two tools it can't be said which one stands in front.
    prompt_waits(&board, &for_tool("Write"));
    assert_eq!(both(), ["Needs your permission", ASKED]);
    prompt_over(&board);
    assert_eq!(waiting(&board), [ASKED]);
    // A new question takes the place of the older one, and not of the prompt.
    prompt_waits(&board, &for_tool("Bash"));
    in_text(&board, NEXT);
    assert_eq!(both(), [TO_RUN, NEXT]);
    // Another session has nothing to do with it.
    let mut elsewhere = prompted("");
    elsewhere["session_id"] = "0ther".into();
    let command = permission(&board, "permission-over", board.addr);
    quiet(given(command, &elsewhere.to_string()));
    assert_eq!(both(), [TO_RUN, NEXT]);
}

/// The module tells of the end. If the board was away then, or the module, these are left.
#[test]
fn a_line_about_a_permission_that_is_left_over_goes_with_the_turn_and_the_next_message() {
    let board = Served::new();
    let mut cleared = over("SessionEnd");
    cleared["reason"] = "clear".into();
    for end in [over("Stop"), over("Interrupt"), prompt("Go on"), cleared] {
        prompt_waits(&board, &for_tool("Bash"));
        assert_eq!(waiting(&board), [TO_RUN]);
        chat_went_on(&board, &end);
        assert_eq!(waiting(&board), [""; 0], "{end}");
    }
    let mut behind = over("Stop");
    behind["background_tasks"] = json!([{ "id": "b1", "type": "shell", "status": "running" }]);
    prompt_waits(&board, &for_tool("Bash"));
    chat_went_on(&board, &behind);
    assert_eq!(waiting(&board), [""; 0], "a shell has no prompt");
    // A subagent goes on behind the end of the turn, and it is its prompt.
    behind["background_tasks"] = json!([{ "id": "a1", "type": "subagent", "status": "running" }]);
    prompt_waits(&board, &for_tool("Bash"));
    chat_went_on(&board, &behind);
    assert_eq!(waiting(&board), [TO_RUN]);
    // What Claude Code writes itself is no word of the owner's.
    chat_went_on(
        &board,
        &prompt("<task-notification>\nDone\n</task-notification>"),
    );
    assert_eq!(waiting(&board), [TO_RUN]);
    // The prompt is over, and the board didn't hear it.
    let nowhere = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut lost = permission(&board, "permission-over", nowhere.local_addr().unwrap());
    lost.stderr(Stdio::null());
    let mut lost = given(lost, &prompted("").to_string());
    until(|| (!noted(&board)).then_some(()));
    lost.kill().unwrap();
    lost.wait().unwrap();
    assert_eq!(waiting(&board), [TO_RUN]);
    chat_went_on(&board, &behind);
    assert_eq!(waiting(&board), [""; 0]);
}

/// Whether a hook has written down that a prompt waits.
fn noted(board: &Served) -> bool {
    let notes = board.dir.join(".keelboard/_sessions/prompts-5e55");
    std::fs::read(notes).is_ok_and(|note| !note.is_empty())
}

/// Whichever comes first at the board.
#[test]
fn an_owner_who_answers_the_prompt_while_its_line_is_on_its_way_leaves_none() {
    for held in ["GET /api/agent/mine", "POST /api/agent/push"] {
        let board = Served::new();
        let (come, sent) = channel();
        let (done, answered) = channel::<()>();
        let proxy = Proxy::new(board.addr, move |_, request| {
            if request.starts_with(held) {
                come.send(()).unwrap();
                answered.recv_timeout(SOON).unwrap();
            }
            Act::Pass
        });
        let command = permission(&board, "permission-waits", proxy.addr);
        let hook = given(command, &for_tool("Bash").to_string());
        sent.recv_timeout(SOON).unwrap();
        assert_eq!(prompt_over(&board), "");
        done.send(()).unwrap();
        let err = quiet(hook);
        assert!(err.contains("has answered the prompt since"), "{err}");
        assert_eq!(waiting(&board), [""; 0], "{held}");
    }
}

/// The end of the first one waits for the board, and the second prompt is there by then.
#[test]
fn the_end_of_one_prompt_leaves_the_line_of_the_next() {
    let board = Served::new();
    prompt_waits(&board, &for_tool("Write"));
    let (come, sent) = channel();
    let (done, prompted_again) = channel::<()>();
    let proxy = Proxy::new(board.addr, move |n, _| {
        if n == 0 {
            come.send(()).unwrap();
            prompted_again.recv_timeout(SOON).unwrap();
        }
        Act::Pass
    });
    let command = permission(&board, "permission-over", proxy.addr);
    let slow = given(command, &prompted("").to_string());
    sent.recv_timeout(SOON).unwrap();
    prompt_waits(&board, &for_tool("Bash"));
    done.send(()).unwrap();
    assert_eq!(quiet(slow), "");
    assert_eq!(waiting(&board), [TO_RUN]);
}

#[test]
fn of_two_prompts_at_the_same_moment_one_line_is_left_and_then_none() {
    let board = Served::new();
    let hooks: Vec<_> = (0..4)
        .map(|_| {
            let command = permission(&board, "permission-waits", board.addr);
            given(command, &for_tool("WebFetch").to_string())
        })
        .collect();
    for hook in hooks {
        quiet(hook);
    }
    assert_eq!(waiting(&board), ["Allow: open a page"]);
    prompt_over(&board);
    assert_eq!(waiting(&board), [""; 0]);
}

#[test]
fn a_line_about_a_permission_waits_for_a_board_that_starts_again_and_so_does_its_end() {
    let mut board = Served::new();
    board.stop();
    let command = permission(&board, "permission-waits", board.addr);
    let hook = given(command, &for_tool("Bash").to_string());
    std::thread::sleep(Duration::from_secs(1));
    board.start();
    assert_eq!(quiet(hook), "");
    assert_eq!(waiting(&board), [TO_RUN]);
    board.stop();
    let command = permission(&board, "permission-over", board.addr);
    let hook = given(command, &prompted("").to_string());
    std::thread::sleep(Duration::from_secs(1));
    board.start();
    assert_eq!(quiet(hook), "");
    assert_eq!(waiting(&board), [""; 0]);
}

/// The end of a turn that Claude closes with the tool of its desktop app, and then says `message`. `between` stands in
/// front of that.
fn closed_with(calls: &[(Value, &str)], between: &[Value], message: &str) -> Vec<Value> {
    let line = |kind: &str, block: Value| json!({ "type": kind, "uuid": "x", "promptId": "p1", "message": { "content": [block] } });
    let text = |text: &str| json!({ "type": "text", "text": text });
    let mut lines = vec![line("user", text("Go on"))];
    for (n, (input, result)) in calls.iter().enumerate() {
        let name = "mcp__ccd_turn__wrap_up";
        let call = json!({ "type": "tool_use", "id": n.to_string(), "name": name, "input": input });
        let is_error = result.starts_with("<tool_use_error>");
        let result = json!({ "type": "tool_result", "tool_use_id": n.to_string(), "is_error": is_error, "content": [text(result)] });
        lines.extend([line("assistant", call), line("user", result)]);
    }
    lines.extend_from_slice(between);
    lines.push(line("assistant", text(message)));
    lines
}

/// The one question that is up after a turn with these lines, if any.
fn after_turn(lines: &[Value], message: &str, program: &str) -> Option<String> {
    let board = Served::new();
    let conversation = board.dir.join("conversation.jsonl");
    let lines: String = lines.iter().map(|line| format!("{line}\n")).collect();
    std::fs::write(&conversation, lines).unwrap();
    let mut input = said(message);
    input["transcript_path"] = conversation.to_str().into();
    let mut command = question_in_text(&board, board.addr);
    command.env("CLAUDE_CODE_ENTRYPOINT", program);
    quiet(given(command, &input.to_string()));
    let mut up = waiting(&board);
    assert!(up.len() < 2, "{up:?}");
    up.pop()
}

/// As the app's tool answers.
const IN_BOX: &str = "Shown in the next-step box. Your closing message is your answer to the user.";
const NO_BOX: &str =
    "Nothing is pending, so the app draws no box; the recap is the session's status.";
const APP: &str = "claude-desktop";
/// For what a test waits for in vain only if something is broken.
const SOON: Duration = Duration::from_secs(20);

/// Claude is told to leave the question out of its message then.
#[test]
fn a_question_that_stands_only_in_the_apps_box_is_found() {
    let ask = |ask: &str| json!({ "recap": "x", "ask": ask, "actions": [{ "label": "Hard" }] });
    let done = "The bread is ready.";
    // The last one counts, and not one that the app refuses.
    let calls = [
        (ask("Which oven?"), IN_BOX),
        (ask("\u{2753} Which crust\ndoes it get?"), IN_BOX),
        (ask("Which shop?"), "<tool_use_error>Error"),
    ];
    let crust = "\u{2753} Which crust does it get?";
    let up = |message, program| after_turn(&closed_with(&calls, &[], message), message, program);
    assert_eq!(up(done, APP).as_deref(), Some(crust));
    assert_eq!(
        up(REPORT, APP).as_deref(),
        Some(crust),
        "the box is what the owner sees last"
    );
    // In a terminal there is no box.
    assert_eq!(up(done, "cli"), None);
    assert_eq!(up(REPORT, "cli").as_deref(), Some(ASKED));

    // After the call Claude was told something, or has worked on: its message is another end of the turn.
    let told =
        json!({ "type": "user", "uuid": "x", "promptId": "p1", "message": { "content": "Go on" } });
    let work = json!([{ "type": "tool_use", "id": "w", "name": "Bash", "input": {} }]);
    let work = json!({ "type": "assistant", "uuid": "x", "message": { "content": work } });
    let sent = |mode: &str| {
        let sent = json!({ "type": "queued_command", "commandMode": mode, "prompt": "Go on" });
        json!({ "type": "attachment", "uuid": "x", "attachment": sent })
    };
    for (between, is_boxed) in [
        (told, false),
        (work, false),
        (sent("prompt"), false),
        // The end of a task is nobody's word.
        (sent("task-notification"), true),
    ] {
        let lines = closed_with(&calls, std::slice::from_ref(&between), REPORT);
        let question = if is_boxed { crust } else { ASKED };
        assert_eq!(
            after_turn(&lines, REPORT, APP).as_deref(),
            Some(question),
            "{between}"
        );
    }
}

#[test]
fn a_box_of_another_turn_of_a_subagent_or_that_nobody_sees_asks_nothing() {
    let ask = json!({ "ask": "Shall I go on?" });
    let lines = |result: &str| closed_with(&[(ask.clone(), result)], &[], "Done.");
    let but = |change: fn(&mut Value)| {
        let mut lines = lines(IN_BOX);
        lines.iter_mut().for_each(change);
        lines
    };
    for (case, lines) in [
        ("no box", lines(NO_BOX)),
        ("another turn", but(|line| line["promptId"] = "p0".into())),
        ("a subagent", but(|line| line["isSidechain"] = true.into())),
        (
            "another tool",
            but(|line| {
                if line["message"]["content"][0]["name"].is_string() {
                    line["message"]["content"][0]["name"] = "mcp__my_turn__wrap_up".into();
                }
            }),
        ),
        ("no conversation", Vec::new()),
    ] {
        assert_eq!(after_turn(&lines, "Done.", APP), None, "{case}");
        assert_eq!(
            after_turn(&lines, REPORT, APP).as_deref(),
            Some(ASKED),
            "{case}"
        );
    }
}

/// A turn on `board` that Claude closes with `ask` in the app's box, below `message`. What the hook says to it.
fn closes(board: &Served, result: &str, ask: &str, message: &str) -> String {
    let lines = closed_with(&[(json!({ "ask": ask }), result)], &[], message);
    let conversation = board.dir.join("conversation.jsonl");
    let lines: String = lines.iter().map(|line| format!("{line}\n")).collect();
    std::fs::write(&conversation, lines).unwrap();
    let mut input = said(message);
    input["transcript_path"] = conversation.to_str().into();
    let mut command = question_in_text(board, board.addr);
    command.env("CLAUDE_CODE_ENTRYPOINT", APP);
    quiet(given(command, &input.to_string()))
}

#[test]
fn an_ask_that_the_message_above_the_box_names_is_not_put_up_twice() {
    let board = Served::new();
    push(
        &board,
        "pictures-1",
        &json!({ "title": "Pictures", "question": "Which one do you like?" }),
    );
    let link = format!("http://{}/#pictures-1", board.addr);
    for (message, is_up) in [
        (
            format!("There are two.\n\nSee {link}\n\nI wait for you."),
            true,
        ),
        (
            format!("For {link} I need a font.\n\nThere are two.\n\nBoth are free."),
            false,
        ),
    ] {
        let err = closes(&board, IN_BOX, "Which one is it?", &message);
        assert_eq!(err.contains("on the board already"), is_up, "{err}");
    }
}

const FILM: &str = "Do we take this version in place of the one you know?";
const FILM_ASK: &str = "film-1";

/// A board with an ask about a film, and a message that has its link in the first of four items (#369).
fn with_a_film() -> (Served, String) {
    let board = Served::new();
    let ask = json!({ "title": "«Who ate the bread?»: the girl smiles", "question": FILM });
    push(&board, FILM_ASK, &ask);
    let message = format!(
        "\"The cat\" goes back once more: its paw looks like a mitten.\n\nWhere the others are:\n\n\
         - **\"Who ate the bread?\"** waits for you: [the new version](http://{}/#garden-shop:{FILM_ASK})\n\
         - **\"The cat\"** gets new pictures first\n\
         - **\"Coffee\"** is being cut\n\
         - **\"One more turn\"** comes after it",
        board.addr
    );
    (board, message)
}

/// The board wakes the session for the film, and it ends that turn with nothing to ask.
fn is_woken_for_the_film(board: &Served) {
    let woken = format!(
        "<task-notification>\n<summary>Stop hook feedback</summary>\nThe owner answered your ask {FILM_ASK} on the \
         board. Read it with read_answers and go on.\n</task-notification>"
    );
    chat_went_on(board, &prompt(&woken));
    closes(board, NO_BOX, "", "The new version is in.");
}

#[test]
fn a_box_that_asks_once_more_what_is_on_the_board_leaves_no_line_after_the_answer() {
    let same = [
        "\u{2753} Do we take the new version of «Who ate the bread?»",
        "Do we take the new “Who ate the bread”?",
        "\u{2753} Do we take this version in place\nof the one you know?",
    ];
    for answer in ["yes", "later"] {
        let (board, message) = with_a_film();
        for ask in same {
            let err = closes(&board, IN_BOX, ask, &message);
            assert!(err.contains("on the board already"), "{ask}: {err}");
        }
        // At the end of the message it is the same.
        let err = in_text(&board, &format!("{message}\n\n{}", same[1]));
        assert!(err.contains("on the board already"), "{err}");
        says(
            &board,
            FILM_ASK,
            (answer == "later").then_some(answer),
            "Yes",
        );
        is_woken_for_the_film(&board);
        assert_eq!(waiting(&board), [FILM], "{answer}: only the ask itself");
        // What is put off is on the board still, and what has its answer isn't.
        let err = closes(&board, IN_BOX, same[0], &message);
        let is_up = err.contains("on the board already");
        assert_eq!(is_up, answer == "later", "{answer}: {err}");
    }
}

#[test]
fn a_box_that_asks_something_else_than_the_linked_ask_keeps_its_line_after_that_ones_answer() {
    for ask in [
        "Do we need a third film for parents?",
        "Do we take the new version of «The cat»?",
        // Not in quotation marks, so it could be about anything.
        "Who ate the bread at the shop?",
        // The owner has to do something, and no ask is for that.
        "\u{1f449} Have you put «Who ate the bread?» on your phone?",
        "Do we take the new “Who ate the bread”? And may I push the branch?",
        "Να πάρουμε το νέο «Who ate the bread»; Να κάνω και push;",
    ] {
        let (board, message) = with_a_film();
        assert_eq!(closes(&board, IN_BOX, ask, &message), "", "{ask}");
        says(&board, FILM_ASK, None, "Yes");
        is_woken_for_the_film(&board);
        let mut up = waiting(&board);
        up.retain(|question| question != FILM);
        assert_eq!(up, [ask], "it still waits");
    }
}

#[test]
fn what_is_put_off_or_reopened_is_only_meant_by_a_question_that_repeats_it() {
    let (board, _) = with_a_film();
    let link = format!("http://{}/#{FILM_ASK}", board.addr);
    let (same, other) = (
        format!("{FILM} {link}"),
        format!("Shall I push the branch? {link}"),
    );
    assert!(in_text(&board, &other).contains("on the board already"));
    says(&board, FILM_ASK, Some("later"), "");
    assert!(in_text(&board, &same).contains("on the board already"));
    assert_eq!(in_text(&board, &other), "");
    chat_went_on(&board, &prompt("Yes"));
    says(&board, FILM_ASK, None, "Yes");
    board.store(|s| {
        let role = Role::new("engineering").unwrap();
        let version = s.answer(FILM_ASK).unwrap().unwrap().version;
        s.settle(&role, FILM_ASK, Some(version), None).unwrap();
        s.reopen(FILM_ASK).unwrap();
    });
    assert!(in_text(&board, &same).contains("on the board already"));
    let another = other.replace("branch", "tag");
    assert_eq!(in_text(&board, &another), "");
}
