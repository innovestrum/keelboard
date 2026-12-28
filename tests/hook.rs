//! Claude Code's hook (ADR-0018): the real binary with the hook's JSON on standard input, against a real
//! board. Whatever is in the way, it ends with exit 0 and makes no decision, and then the chat's answer counts.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant, SystemTime};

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
    let command = board.command("engineering", &["hook", "chat-went-on"]);
    let (reply, err) = ended(given(command, &input.to_string()));
    assert_eq!((reply, &*err), (Value::Null, ""));
}

/// The owner writes this in the chat, and Claude hears that its question is off the board.
fn takes_off(board: &Served, id: &str, text: &str) {
    let command = board.command("engineering", &["hook", "chat-went-on"]);
    let (reply, err) = ended(given(command, &prompt(text).to_string()));
    let told = format!(
        "Your question is off the owner's board. Only if they will answer it within days, `relay` puts it back, \
         with `later` and a `quote`: id {id}, version 2."
    );
    let told = json!({ "hookEventName": "UserPromptSubmit", "additionalContext": told });
    assert_eq!((reply, &*err), (told, ""));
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
            "relay",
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
    let list = board.command("engineering", &["mine"]).output().unwrap();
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
    let withdraw = ["withdraw", &ids[0], "--version", "1", "--reason", reason];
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
    let push = ["push", &other, "other.json", "--version", "1"];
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
    let settle = ["settle", &id, "--answer", "1", "--record", "another agent"];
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

/// This board can't wake a session, and a token doesn't say which one it is.
#[test]
fn a_question_in_a_text_goes_with_a_session_that_the_board_does_not_know() {
    let board = Served::new();
    let hook = in_text(&board, "Both are done. Shall I commit it?");
    up(&board, 1);
    signal("-TERM", hook.id());
    assert_eq!(left(hook).0, Some(0));
    assert_eq!(statuses(&board), ["withdrawn"]);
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

/// The end of a turn, with Claude's last message.
fn said(message: &str) -> Value {
    let mut over = over("Stop");
    over["last_assistant_message"] = message.into();
    over["prompt_id"] = "p1".into();
    over["stop_hook_active"] = false.into();
    over
}

fn prompt(text: &str) -> Value {
    let mut sent = over("UserPromptSubmit");
    sent["prompt"] = text.into();
    sent
}

fn in_text(board: &Served, message: &str) -> Child {
    let args = ["hook", "question-in-text", "--wait", "30s"];
    given(
        board.command("engineering", &args),
        &said(message).to_string(),
    )
}

/// The exit code of the hook in the background, and what it has for Claude or for the debug log.
fn left(child: Child) -> (Option<i32>, String) {
    let out = child.wait_with_output().unwrap();
    assert!(out.stdout.is_empty(), "{out:?}");
    (out.status.code(), String::from_utf8(out.stderr).unwrap())
}

/// What the owner reads under a message, if anything.
fn line_under(mut command: Command, message: &str) -> Option<String> {
    let dir = command.get_current_dir().unwrap().to_path_buf();
    command.env("TMPDIR", dir);
    let out = given(command, &said(message).to_string());
    let out = out.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let reply: Value = serde_json::from_slice(&out.stdout).ok()?;
    assert_eq!(reply.as_object().unwrap().len(), 1, "it never holds a turn");
    Some(reply["systemMessage"].as_str().unwrap().into())
}

fn say_where(board: &Served) -> Command {
    board.command("engineering", &["hook", "say-where"])
}

const REPORT: &str =
    "The page is ready.\n\n```\n[ Buy ]\n```\n\nIt has one button. Which colour does it get?";
const ASKED: &str = "Which colour does it get?";

#[test]
fn a_question_in_a_text_is_on_the_board_and_an_answer_there_wakes_claude() {
    let mut board = Served::new();
    let also = Some(format!("Also on the board: http://{}", board.addr));
    assert_eq!(line_under(say_where(&board), REPORT), also);
    assert_eq!(asks(&board).len(), 0, "the other hook puts it up");
    let child = in_text(&board, REPORT);
    let id = up(&board, 1).remove(0);
    // The two run at once, and this one can be the second.
    assert_eq!(line_under(say_where(&board), REPORT), also);
    let ask = ask_of(&board, &id);
    assert_eq!(
        (&ask["title"], &ask["question"]),
        (&json!(ASKED), &json!(ASKED))
    );
    let before = "The page is ready.\n\n```\n[ Buy ]\n```\n\nIt has one button.";
    assert_eq!(ask["context"], json!([before]));
    assert_eq!(ask["options"], json!([]));
    let waits =
        "Claude Code in shop. The question is in its chat too, and the first answer counts.";
    assert_eq!(ask["blocks"], waits);
    // The end of this turn or of a later one, and Esc.
    for event in ["Stop", "Interrupt"] {
        chat_went_on(&board, &over(event));
    }
    board.stop();
    std::thread::sleep(Duration::from_millis(300));
    board.start();
    // Not known to be the owner's.
    says_by(&board, &id, None, "Red", Via::Direct);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(statuses(&board), ["open"]);
    says(&board, &id, None, "Blue, but \"calm\"");
    let (code, told) = left(child);
    let expected = format!(
        r#"Your question "{ASKED}" has an answer on the owner's board: "Blue, but \"calm\"". `mine` with the id {id} shows it, and how it was given."#
    );
    assert_eq!((code, told.trim_end()), (Some(2), &*expected));
    assert_eq!(statuses(&board), ["settled"]);
    let record = "Handed to Claude Code, session 5e55";
    assert_eq!(record_of(&board, &id), record);
}

#[test]
fn of_a_long_message_the_board_has_the_last_paragraphs() {
    let board = Served::new();
    let paragraphs: Vec<_> = (0..40)
        .map(|n| format!("{n} {}", "x".repeat(200)))
        .collect();
    let long = |text: &str| format!("{text}\n\n{ASKED}");
    for (text, begins) in [
        (paragraphs.join("\n\n"), "…\n\n26 x"),
        (format!("{}{}", "z".repeat(3000), "y".repeat(2999)), "…yyy"),
    ] {
        let before = up(&board, 0);
        let child = in_text(&board, &long(&text));
        let new = || up(&board, 0).into_iter().find(|id| !before.contains(id));
        let id = until(new);
        let context = ask_of(&board, &id)["context"].clone();
        let shown = context[0].as_str().unwrap();
        let length = shown.chars().count();
        assert!(shown.starts_with(begins) && length < 3100, "{shown}");
        takes_off(&board, &id, "Blue");
        left(child);
    }
}

#[test]
fn a_message_without_a_question_or_a_project_without_a_board_costs_nothing() {
    let board = Served::new();
    for message in ["", "Done.", "The page asks \"Which colour?\""] {
        assert_eq!(line_under(say_where(&board), message), None);
        assert_eq!(left(in_text(&board, message)).0, Some(0));
    }
    // `claude -p` would wait for the hook, and a script for `claude -p`.
    for (name, value) in [
        ("CLAUDE_CODE_SESSION_ATTENDED", "0"),
        ("CLAUDE_CODE_ENTRYPOINT", "sdk-cli"),
    ] {
        let mut command = say_where(&board);
        command.env(name, value);
        assert_eq!(line_under(command, REPORT), None);
        let args = ["hook", "question-in-text", "--wait", "30s"];
        let mut command = board.command("engineering", &args);
        command.env(name, value);
        let (code, err) = left(given(command, &said(REPORT).to_string()));
        assert!(code == Some(0) && err.contains("nobody is at"), "{err}");
    }
    // The home folder is no project.
    let not_connected = |args: &[&str]| {
        let mut command = keelboard(&board.dir, args);
        command.env("KEELBOARD_PROJECT_DIR", &board.dir);
        command.env("HOME", &board.dir);
        command
    };
    let files = || std::fs::read_dir(&board.dir).unwrap().count();
    let before = files();
    let line = line_under(not_connected(&["hook", "say-where"]), REPORT);
    assert_eq!((line, files()), (None, before));
    let args = ["hook", "question-in-text", "--wait", "30s"];
    let child = given(not_connected(&args), &said(REPORT).to_string());
    let (code, err) = left(child);
    assert!(code == Some(0) && err.contains("it is no project"), "{err}");
    assert_eq!(asks(&board).len(), 0);
}

#[test]
fn what_the_owner_writes_in_the_chat_takes_the_question_off_the_board() {
    let board = Served::new();
    let child = in_text(&board, REPORT);
    let id = up(&board, 1).remove(0);
    let task = "<task-notification>\n<summary>The build is done</summary>\n</task-notification>";
    chat_went_on(&board, &prompt(task));
    let mut other = prompt("Blue");
    other["session_id"] = "0ther".into();
    chat_went_on(&board, &other);
    assert_eq!(statuses(&board), ["open"]);
    takes_off(&board, &id, "Blue");
    // Once.
    chat_went_on(&board, &prompt("Blue"));
    let (code, _) = left(child);
    assert_eq!(code, Some(0), "Claude has it from the chat");
    let ask = ask_of(&board, &id);
    let ended = (&ask["status"], &ask["withdrawReason"]);
    assert_eq!(
        ended,
        (&json!("withdrawn"), &json!("You went on in the chat."))
    );

    // What the owner has done on the board isn't lost for it. Where the board doesn't know the session, no other hook
    // would wait, so this one goes on.
    let child = in_text(&board, "And where does it go?");
    let id = up(&board, 2).into_iter().find(|new| *new != id).unwrap();
    says(&board, &id, Some("later"), "");
    chat_went_on(&board, &prompt("Something else"));
    let next = in_text(&board, "Which font?");
    new_one(&board, &up(&board, 2));
    assert_eq!(ask_of(&board, &id)["status"], "open");
    signal("-TERM", next.id());
    next.wait_with_output().unwrap();
    says(&board, &id, None, "At the top");
    chat_went_on(&board, &prompt("Something else"));
    assert_eq!(left(child).0, Some(2));
}

#[test]
fn an_ask_that_the_board_does_not_give_back_keeps_no_other() {
    let board = Served::new();
    let first = in_text(&board, REPORT);
    let id = up(&board, 1).remove(0);
    // The hook of this one is gone.
    let other = "claude-0ther-1".to_owned();
    let ask = json!({ "title": "x", "question": "Which font?", "refs": { "session": "5e55" } });
    let push = board.command("engineering", &["push", &other, "-"]);
    given(push, &ask.to_string()).wait().unwrap();
    for (stays, goes) in [(&id, &other), (&id, &id)] {
        let stuck = (stays != goes).then(|| stays.clone());
        let proxy = Proxy::new(board.addr, move |_, request| {
            let is_stuck = |id: &String| request.contains(id);
            let is_stuck = stuck.as_ref().is_some_and(is_stuck);
            match request.starts_with("POST /api/agent/withdraw") && is_stuck {
                true => says_back(
                    "503 Service Unavailable",
                    r#"{"code":"busy","message":"x"}"#,
                ),
                false => Act::Pass,
            }
        });
        let mut command = board.command("engineering", &["hook", "chat-went-on"]);
        command.env("KEELBOARD_URL", format!("http://{}", proxy.addr));
        let started = Instant::now();
        ended(given(command, &prompt("Blue").to_string()));
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(ask_of(&board, goes)["status"], "withdrawn");
        let is_open = ask_of(&board, stays)["status"] == "open";
        assert_eq!(is_open, stays != goes);
    }
    assert_eq!(left(first).0, Some(0));
}

#[test]
fn a_question_that_claude_comes_back_to_is_on_the_board_once() {
    let board = Served::new();
    let first = in_text(&board, REPORT);
    let id = up(&board, 1).remove(0);
    let agent = board.command("engineering", &["push", "pictures-1", "-"]);
    let pushed = json!({ "title": "Pictures", "question": "Which one do you like?" });
    given(agent, &pushed.to_string()).wait().unwrap();
    let again = "The tests are green too. Still open: which colour does it get?";
    let link = format!("http://{}/#pictures-1", board.addr);
    let beside = format!("Which picture? {link}");
    let above = format!("There are two pictures.\n\n{link}\n\nWhich picture?");
    // As the address of an ask is with several projects on a board: the id has its project in front.
    let of_project = beside.replace("#pictures-1", "#garden-shop:pictures-1:");
    for message in [again, &beside, &above, &of_project] {
        assert_eq!(line_under(say_where(&board), message), None, "{message}");
        let (code, err) = left(in_text(&board, message));
        let is_up = err.contains("on the board already");
        assert!(code == Some(0) && is_up, "{message}: {err}");
    }
    // Each of these is a question of its own.
    let elsewhere = format!("I made {link} for it. Which file do I change?");
    let gone = format!("Which picture? http://{}/#pictures-2", board.addr);
    let more = "Which colour does it get in the dark?";
    for message in [&elsewhere, &gone, more] {
        let also = format!("Also on the board: http://{}", board.addr);
        assert_eq!(
            line_under(say_where(&board), message),
            Some(also),
            "{message}"
        );
    }
    given(
        board.command(
            "engineering",
            &["withdraw", "pictures-1", "--version", "1", "--reason", "x"],
        ),
        "",
    )
    .wait()
    .unwrap();
    signal("-TERM", first.id());
    assert_eq!(left(first).0, Some(0));
    let reason = "The session that asked has ended or was interrupted.";
    assert_eq!(ask_of(&board, &id)["withdrawReason"], reason);
    let second = in_text(&board, "And where does it go?");
    let is_open = |id: &String| ask_of(&board, id)["status"] == "open";
    let second_id = up(&board, 3).into_iter().find(is_open).unwrap();
    // Nobody is left to take this one back but the owner's next message.
    signal("-KILL", second.id());
    left(second);
    let open = || statuses(&board).iter().filter(|s| *s == "open").count();
    assert_eq!(open(), 1);
    takes_off(&board, &second_id, "At the top");
    assert_eq!(open(), 0);

    // After `/clear` it would wake a session that knows nothing of the question.
    let third = in_text(&board, "Which font?");
    until(|| (open() == 1).then_some(()));
    chat_went_on(&board, &over("SessionEnd"));
    assert_eq!((open(), left(third).0), (0, Some(0)));
}

#[test]
fn a_board_that_is_off_is_said_once_under_a_question_and_holds_nothing_up() {
    let board = Served::new();
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let silent = silent.local_addr().unwrap().to_string();
    let args = ["hook", "question-in-text", "--wait", "30s"];
    let mut behind = Vec::new();
    for (addr, asked) in [("127.0.0.1:1", REPORT), (&silent, "Where does it go?")] {
        let url = format!("http://{addr}");
        // In the background, where it tries for longer.
        let mut command = board.command("engineering", &args);
        command.env("KEELBOARD_URL", &url);
        behind.push((
            given(command, &said(asked).to_string()),
            Instant::now(),
            addr,
        ));
        let started = Instant::now();
        let under = |message: &str| {
            let mut command = say_where(&board);
            command.env("KEELBOARD_URL", &url);
            line_under(command, message)
        };
        let line = "Not on the board: it doesn't answer, see `keelboard doctor`";
        assert_eq!(under(asked).as_deref(), Some(line));
        assert_eq!(under(asked), None, "Claude comes back to it");
        // The board was there in between.
        assert!(line_under(say_where(&board), asked).is_some());
        assert_eq!(under(asked).as_deref(), Some(line));
        assert_eq!(under("Done."), None);
        let mut command = board.command("engineering", &["hook", "chat-went-on"]);
        command.env("KEELBOARD_URL", &url);
        ended(given(command, &prompt("Blue").to_string()));
        // Five calls of half a second at the most, and the starts on a busy computer.
        assert!(started.elapsed() < Duration::from_secs(7), "{addr}");
    }
    for (child, started, addr) in behind {
        let (code, err) = left(child);
        assert!(code == Some(0) && err.contains("in the chat only"), "{err}");
        assert!(started.elapsed() < Duration::from_secs(25), "{addr}");
    }
}

/// Nobody waits for this hook, and nothing would put the question up after it.
#[test]
fn a_question_in_a_text_waits_for_a_board_that_is_slow_or_starts_again() {
    let mut board = Served::new();
    let mut gone = in_text(&board, REPORT);
    let id = up(&board, 1).remove(0);
    gone.kill().unwrap();
    gone.wait().unwrap();
    // With an answer there it looks in each of its ways.
    says(&board, &id, None, "Blue");
    let looks = [
        "GET /api/agent/inbox/peek HTTP",
        "GET /api/agent/mine HTTP",
        "GET /api/agent/mine?id=",
    ];
    let proxy = Proxy::new(board.addr, move |_, request| {
        if looks.iter().any(|look| request.starts_with(look)) {
            std::thread::sleep(Duration::from_millis(800));
        }
        Act::Pass
    });
    let args = ["hook", "question-in-text", "--wait", "30s"];
    let mut command = board.command("engineering", &args);
    command.env("KEELBOARD_URL", format!("http://{}", proxy.addr));
    let slow = given(command, &said(NEXT).to_string());
    let next = new_one(&board, std::slice::from_ref(&id));
    let seen = proxy.seen();
    let count = |look: &str| {
        let seen = seen
            .iter()
            .filter(|asked| asked.starts_with(look.as_bytes()));
        seen.count()
    };
    assert_eq!(looks.map(count), [2, 1, 1]);
    says(&board, &next, None, "At the top");
    assert_eq!(left(slow).0, Some(2));

    // Longer than one call may take. The board has done it then, and the hook hears nothing.
    let once = std::sync::atomic::AtomicBool::new(false);
    let proxy = Proxy::new(board.addr, move |_, request| {
        let is_push = request.starts_with("POST /api/agent/push");
        match is_push && !once.swap(true, std::sync::atomic::Ordering::Relaxed) {
            true => {
                std::thread::sleep(Duration::from_millis(5500));
                Act::Cut(9)
            }
            false => Act::Pass,
        }
    });
    let app = App::new(&board, "5e55", "Which size?");
    let slow = app.ends_turn(&board, APP, Some(proxy.addr));
    // They come during the push, and are only for a question that is up.
    until(|| {
        let seen = proxy.seen();
        let mut seen = seen.iter();
        seen.find(|asked| asked.starts_with(b"POST /api/agent/push"))
            .map(drop)
    });
    app.makes(&BUTTONS);
    let size = new_one(&board, &[id.clone(), next.clone()]);
    assert_eq!(app.shown(&board), json!(BUTTONS));
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(ask_of(&board, &size)["status"], "open");
    says(&board, &size, None, "The large one");
    assert_eq!(left(slow).0, Some(2));

    board.stop();
    let restarted = in_text(&board, "Which font?");
    std::thread::sleep(Duration::from_secs(1));
    board.start();
    let font = new_one(&board, &[id, next, size]);
    says(&board, &font, None, "A plain one");
    assert_eq!(left(restarted).0, Some(2));
}

/// Its end can come while the hook still waits for the board. The shell is in the place of Claude Code.
#[test]
fn a_session_that_is_killed_before_its_question_is_up_leaves_none() {
    let board = Served::new();
    let (come, sent) = channel();
    let (done, killed) = channel::<()>();
    let proxy = Proxy::new(board.addr, move |n, _| {
        if n == 0 {
            come.send(()).unwrap();
            killed.recv_timeout(SOON).unwrap();
        }
        Act::Pass
    });
    let program = env!("CARGO_BIN_EXE_keelboard");
    let line =
        format!("exec 3<&0; {program} hook question-in-text --wait 30s <&3 >/dev/null & wait");
    let mut shell = Command::new("sh");
    shell.args(["-c", &line]).env_clear();
    for (name, value) in board.command("engineering", &[]).get_envs() {
        shell.env(name, value.unwrap());
    }
    shell
        .env("KEELBOARD_URL", format!("http://{}", proxy.addr))
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut shell = given(shell, &said(REPORT).to_string());
    sent.recv_timeout(SOON).unwrap();
    shell.kill().unwrap();
    shell.wait().unwrap();
    done.send(()).unwrap();
    // The hook has it too, so this is over with the hook.
    let mut said = String::new();
    let mut from_hook = shell.stderr.take().unwrap();
    from_hook.read_to_string(&mut said).unwrap();
    assert!(said.contains("or has ended"), "{said}");
    assert_eq!(asks(&board).len(), 0);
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

/// As the app's tool answers.
const IN_BOX: &str = "Shown in the next-step box. Your closing message is your answer to the user.";
const NO_BOX: &str =
    "Nothing is pending, so the app draws no box; the recap is the session's status.";
const NEXT: &str = "And where does it go?";

/// The one of `asks` that isn't in `before`, once it is up.
fn new_one(board: &Served, before: &[String]) -> String {
    until(|| up(board, 0).into_iter().find(|id| !before.contains(id)))
}

#[test]
fn a_new_question_takes_the_place_of_the_sessions_one_before_it_and_of_no_other() {
    let board = Served::new();
    let push = board.command("engineering", &["push", "pictures-1", "-"]);
    let pushed = json!({ "title": "Pictures", "question": "Which one do you like?", "refs": { "session": "5e55" } });
    given(push, &pushed.to_string()).wait().unwrap();
    let dialog = given(hook(&board, "30s"), &call(&[question(COLOUR)]).to_string());
    up(&board, 2);
    let args = ["hook", "question-in-text", "--wait", "30s"];
    let mut elsewhere = said(REPORT);
    elsewhere["session_id"] = "0ther".into();
    let elsewhere = given(board.command("engineering", &args), &elsewhere.to_string());
    let others = up(&board, 3);
    let first = in_text(&board, REPORT);
    let id = new_one(&board, &others);

    let mut of_agent = said(NEXT);
    of_agent["agent_id"] = "a9".into();
    let of_agent = given(board.command("engineering", &args), &of_agent.to_string());
    for quiet in [of_agent, in_text(&board, "The build is done.")] {
        assert_eq!(left(quiet).0, Some(0));
    }
    assert_eq!(statuses(&board), ["open"; 4]);

    let second = in_text(&board, NEXT);
    let (code, _) = left(first);
    assert_eq!(code, Some(0), "nobody is woken for it");
    let last = new_one(&board, &[&others[..], std::slice::from_ref(&id)].concat());
    let (old, new) = (ask_of(&board, &id), ask_of(&board, &last));
    assert_eq!(
        (&old["status"], &old["replacedBy"]),
        (&json!("withdrawn"), &json!(last))
    );
    assert_eq!(
        (&new["status"], &new["replaces"]),
        (&json!("open"), &json!(id))
    );
    for other in &others {
        assert_eq!(ask_of(&board, other)["status"], "open", "{other}");
    }

    // Put off with a note, it stays: only there an agent can read that.
    says(&board, &last, Some("later"), "After lunch");
    let third = in_text(&board, "Which font?");
    let font = new_one(&board, &[&others[..], &[id, last.clone()]].concat());
    assert_eq!(ask_of(&board, &last)["status"], "open");
    says(&board, &last, None, "At the top");
    says(&board, &font, None, "A plain one");
    for child in [second, third] {
        assert_eq!(left(child).0, Some(2));
    }
    for child in [dialog, elsewhere] {
        signal("-TERM", child.id());
        child.wait_with_output().unwrap();
    }
}

#[test]
fn an_answer_or_a_note_at_the_moment_of_the_next_question_reaches_claude() {
    let noted = r#" The question before it they had put off, and written there: "Blue"."#;
    for (choice, is_noted) in [(None, false), (Some("later"), true)] {
        let board = Served::new();
        let first = in_text(&board, REPORT);
        let id = up(&board, 1).remove(0);
        let (come, sent) = channel();
        let (done, answered) = channel::<()>();
        let proxy = Proxy::new(board.addr, move |_, request| {
            if request.starts_with("POST /api/agent/push") && request.contains("replaces") {
                come.send(()).unwrap();
                answered.recv_timeout(SOON).unwrap();
            }
            Act::Pass
        });
        let args = ["hook", "question-in-text", "--wait", "30s"];
        let mut command = board.command("engineering", &args);
        command.env("KEELBOARD_URL", format!("http://{}", proxy.addr));
        let second = given(command, &said(NEXT).to_string());
        sent.recv_timeout(SOON).unwrap();
        says(&board, &id, choice, "Blue");
        done.send(()).unwrap();
        let (code, told) = left(first);
        assert_eq!(code, Some(if is_noted { 0 } else { 2 }), "{told}");
        assert!(is_noted || told.contains("\"Blue\""), "{told}");
        let next = new_one(&board, &[id]);
        says(&board, &next, None, "At the top");
        let (code, told) = left(second);
        assert_eq!((code, told.contains(noted)), (Some(2), is_noted), "{told}");
    }
}

#[test]
fn a_question_that_does_not_get_up_leaves_the_one_before_it() {
    let board = Served::new();
    let first = in_text(&board, REPORT);
    let id = up(&board, 1).remove(0);
    let proxy = Proxy::new(board.addr, |_, request| {
        match request.starts_with("POST /api/agent/push") {
            true => says_back(
                "422 Unprocessable Content",
                r#"{"code":"invalid","message":"x"}"#,
            ),
            false => Act::Pass,
        }
    });
    let args = ["hook", "question-in-text", "--wait", "30s"];
    let mut command = board.command("engineering", &args);
    command.env("KEELBOARD_URL", format!("http://{}", proxy.addr));
    assert_eq!(left(given(command, &said(NEXT).to_string())).0, Some(0));
    assert_eq!(statuses(&board), ["open"]);
    says(&board, &id, None, "Blue");
    assert_eq!(left(first).0, Some(2));
}

/// Claude's desktop app and Claude Code at the end of a turn, each with its file. All of it is made up.
struct App {
    session: &'static str,
    message: &'static str,
    file: PathBuf,
    conversation: PathBuf,
}

type Does<'a> = &'a dyn Fn(&App);

/// Of the app's file only the labels are the board's business.
const PRIVATE: &str = "the greenhouse is nobody's business";

impl App {
    fn new(board: &Served, session: &'static str, message: &'static str) -> Self {
        let folder = "Library/Application Support/Claude/claude-code-sessions/0rg/acc0unt";
        let folder = board.dir.join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        let app = App {
            session,
            message,
            file: folder.join(format!("local_{session}.json")),
            conversation: board.dir.join(format!("{session}.jsonl")),
        };
        app.converses(&[("user", "u1", PRIVATE), ("assistant", "a1", message)]);
        app
    }

    fn converses(&self, lines: &[(&str, &str, &str)]) {
        let line = |(kind, uuid, text): &(&str, &str, &str)| {
            let content = json!([{ "type": "text", "text": text }]);
            let mut line = json!({ "type": kind, "uuid": uuid, "message": { "content": content } });
            if *kind == "user" {
                line["promptId"] = uuid.replace('u', "p").into();
            }
            format!("{line}\n")
        };
        let after = "{\"type\":\"system\",\"uuid\":\"s1\"}\n";
        let lines = lines.iter().map(line).collect::<String>();
        std::fs::write(&self.conversation, lines + after).unwrap();
    }

    /// Claude closes its turn with the app's tool, and then says its message.
    fn closes(&self, calls: &[(Value, &str)]) {
        let line = |kind: &str, uuid: &str, block: Value| {
            let message = json!({ "content": [block] });
            let mut line = json!({ "type": kind, "uuid": uuid, "message": message });
            if kind == "user" {
                line["promptId"] = "p1".into();
            }
            line.to_string() + "\n"
        };
        let mut lines = line("user", "u1", json!({ "type": "text", "text": PRIVATE }));
        for (n, (input, result)) in calls.iter().enumerate() {
            let id = format!("t{n}");
            let name = "mcp__ccd_turn__wrap_up";
            let call = json!({ "type": "tool_use", "id": id, "name": name, "input": input });
            lines += &line("assistant", &id, call);
            let is_error = result.starts_with("<tool_use_error>");
            let content = json!([{ "type": "text", "text": result }]);
            let result = json!({ "type": "tool_result", "tool_use_id": id, "is_error": is_error, "content": content });
            lines += &line("user", &format!("r{n}"), result);
        }
        lines += &line(
            "assistant",
            "a1",
            json!({ "type": "text", "text": self.message }),
        );
        std::fs::write(&self.conversation, lines).unwrap();
    }

    fn keeps(&self, session: &str, under: &str, actions: &Value) {
        let made =
            json!({ "afterUuid": under, "recap": PRIVATE, "ask": PRIVATE, "actions": actions });
        let file = json!({ "title": PRIVATE, "cliSessionId": session, "answerBox": made });
        std::fs::write(&self.file, file.to_string()).unwrap();
    }

    fn makes(&self, labels: &[&str]) {
        let actions: Vec<_> = labels.iter().map(|l| json!({ "label": l })).collect();
        self.keeps(self.session, "a1", &actions.into());
    }

    fn ends_turn(&self, board: &Served, program: &str, url: Option<SocketAddr>) -> Child {
        let args = ["hook", "question-in-text", "--wait", "30s"];
        let mut command = board.command("engineering", &args);
        if let Some(addr) = url {
            command.env("KEELBOARD_URL", format!("http://{addr}"));
        }
        self.at_the_end(command, board, program)
    }

    fn at_the_end(&self, mut command: Command, board: &Served, program: &str) -> Child {
        command
            .env("HOME", &board.dir)
            .env("CLAUDE_CODE_ENTRYPOINT", program);
        let mut input = said(self.message);
        input["session_id"] = self.session.into();
        input["transcript_path"] = self.conversation.to_str().into();
        given(command, &input.to_string())
    }

    /// The owner does, in the chat.
    fn writes(&self, board: &Served, url: SocketAddr) -> Child {
        let mut command = board.command("engineering", &["hook", "chat-went-on"]);
        command.env("KEELBOARD_URL", format!("http://{url}"));
        let mut input = prompt("Blue");
        input["session_id"] = self.session.into();
        given(command, &input.to_string())
    }

    fn open(&self, board: &Served) -> Option<String> {
        let is_own = |(_, ask): &(String, Value)| {
            ask["refs"]["session"] == self.session && ask["status"] == "open"
        };
        asks(board).into_iter().find(is_own).map(|(id, _)| id)
    }

    fn id(&self, board: &Served) -> String {
        until(|| self.open(board))
    }

    /// The same for one of several sessions. If it doesn't come, the failure says whose it is, and what its hook
    /// said (#282).
    fn id_from(&self, child: &mut Child, board: &Served) -> String {
        let started = Instant::now();
        loop {
            // Before the board, or it could have come and gone in between.
            let code = child.try_wait().unwrap();
            if let Some(id) = self.open(board) {
                return id;
            }
            if code.is_some() || started.elapsed() > SOON {
                let _ = child.kill();
                let mut said = String::new();
                let mut from_hook = child.stderr.take().unwrap();
                from_hook.read_to_string(&mut said).unwrap();
                let (session, took) = (self.session, started.elapsed());
                panic!(
                    "no question of {session} after {took:?}. Its hook: {code:?}, it said {said:?}"
                );
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The labels on the board, once there are some.
    fn shown(&self, board: &Served) -> Value {
        let id = self.id(board);
        let options = || ask_of(board, &id)["options"].clone();
        let options = until(|| Some(options()).filter(|all| *all != json!([])));
        let labels = options.as_array().unwrap().iter();
        labels.map(|option| option["label"].clone()).collect()
    }
}

/// For what a test waits for in vain only if something is broken.
const SOON: Duration = Duration::from_secs(20);
const APP: &str = "claude-desktop";
const BUTTONS: [&str; 2] = ["Yes, <b>go</b>", "Change something"];

#[test]
fn the_apps_buttons_come_to_its_question_and_a_press_wakes_claude() {
    let board = Served::new();
    let app = App::new(&board, "5e55", REPORT);
    let older = in_text(&board, "Which font?");
    let before = up(&board, 1);
    let child = app.ends_turn(&board, APP, None);
    let id = new_one(&board, &before);
    assert_eq!(left(older).0, Some(0));
    let mut asked = ask_of(&board, &id);
    assert_eq!(asked["options"], json!([]), "up before the app has any");
    app.makes(&BUTTONS);
    assert_eq!(app.shown(&board), json!(BUTTONS));
    let ask = ask_of(&board, &id);
    asked["options"] = ask["options"].clone();
    asked["refs"]["hookVersion"] = "2".into();
    assert_eq!(ask, asked, "nothing else has changed");
    // Another hook for the same message, as with the plugin in two places.
    let (code, err) = left(app.ends_turn(&board, APP, None));
    assert!(
        code == Some(0) && err.contains("on the board already"),
        "{err}"
    );
    assert_eq!(ask_of(&board, &id)["status"], "open");
    says(&board, &id, Some("b"), "The second line");
    let (code, told) = left(child);
    let words = r#"owner's board: "Change something (note: The second line)"."#;
    assert!(code == Some(2) && told.contains(words), "{told}");
    assert_eq!(ask_of(&board, &id)["status"], "settled");
    assert!(!format!("{ask}{told}").contains(PRIVATE));
}

/// What isn't there yet, isn't whole or is another one's is looked for again, until the right one comes.
#[test]
fn buttons_of_another_message_never_come_to_a_question() {
    let board = Served::new();
    let yes = json!([{ "label": "Wrong" }]);
    let go_on = "Shall I go on?";
    let wrong: [(&'static str, Does); 8] = [
        ("m1ss1ng", &|_| ()),
        ("0ther", &|app| app.keeps("an0ther", "a1", &yes)),
        ("0lder", &|app| app.keeps(app.session, "a0", &yes)),
        ("same", &|app| {
            let twice = [
                ("user", "u0", "Hello"),
                ("assistant", "a0", go_on),
                ("user", "u1", "Yes"),
                ("assistant", "a1", go_on),
            ];
            app.converses(&twice);
            app.keeps(app.session, "a0", &yes);
        }),
        ("turn", &|app| {
            app.converses(&[("user", "u2", "Yes"), ("assistant", "a1", go_on)]);
            app.keeps(app.session, "a1", &yes);
        }),
        ("words", &|app| {
            app.converses(&[
                ("user", "u1", "Hello"),
                ("assistant", "a1", "Shall I stop?"),
            ]);
            app.keeps(app.session, "a1", &yes);
        }),
        ("half", &|app| {
            app.keeps(app.session, "a1", &yes);
            let whole = std::fs::read(&app.file).unwrap();
            std::fs::write(&app.file, &whole[..whole.len() - 9]).unwrap();
        }),
        ("shape", &|app| {
            std::fs::write(&app.file, r#"{"cliSessionId":7,"answerBox":[]}"#).unwrap()
        }),
    ];
    let open = wrong.map(|(session, before)| {
        let app = App::new(&board, session, go_on);
        before(&app);
        let mut child = app.ends_turn(&board, APP, None);
        app.id_from(&mut child, &board);
        (app, child)
    });
    // Several looks of each.
    std::thread::sleep(Duration::from_millis(1500));
    for (app, _) in &open {
        let ask = ask_of(&board, &app.id(&board));
        assert_eq!(ask["options"], json!([]), "{}", app.session);
    }
    for (app, child) in open {
        // In this order, or the wrong one would be right for a moment.
        app.makes(&["Go on", "Stop"]);
        app.converses(&[("user", "u1", "Hello"), ("assistant", "a1", go_on)]);
        assert_eq!(
            app.shown(&board),
            json!(["Go on", "Stop"]),
            "{}",
            app.session
        );
        says(&board, &app.id(&board), Some("a"), "");
        assert_eq!(left(child).0, Some(2), "{}", app.session);
    }
}

#[test]
fn a_box_that_is_no_choice_of_answers_leaves_the_question_as_it_is() {
    let board = Served::new();
    let long = "x".repeat(801);
    let many = (0..10).map(|n| json!({ "label": n.to_string() }));
    let bad: [(&'static str, Value); 12] = [
        ("n0ne", json!([])),
        ("null", Value::Null),
        ("text", json!(["Yes", "No"])),
        ("ne1ther", json!([{ "label": "Yes" }, { "line": "x" }])),
        ("act10n", json!([{ "action": "commit", "href": "x" }])),
        ("blank", json!([{ "action": "_", "label": "Yes" }])),
        (
            "equal",
            json!([{ "label": "Commit" }, { "action": "commit" }]),
        ),
        ("new", json!([{ "label": "Yes", "href": "x" }])),
        ("empty", json!([{ "label": "Yes" }, { "label": " " }])),
        ("tw1ce", json!([{ "label": "Yes" }, { "label": "Yes" }])),
        ("l0ng", json!([{ "label": "Yes" }, { "label": long }])),
        ("many", many.collect()),
    ];
    let mut open: Vec<_> = Vec::new();
    for (session, actions) in bad {
        let app = App::new(&board, session, REPORT);
        app.keeps(session, "a1", &actions);
        open.push((app.ends_turn(&board, APP, None), app));
    }
    let good = json!([{ "label": "Yes", "line": "It is ready" }, { "label": "No" }]);
    let quiet: [(&'static str, &str, Does); 4] = [
        ("terminal", "cli", &|_| ()),
        // Nothing of this turn can be in it.
        ("st1ll", APP, &|app| {
            let file = std::fs::File::options().write(true).open(&app.file);
            let hour = Duration::from_secs(3600);
            file.unwrap()
                .set_modified(SystemTime::now() - hour)
                .unwrap();
        }),
        ("huge", APP, &|app| {
            let file = std::fs::File::options().append(true).open(&app.file);
            file.unwrap().write_all(&vec![b' '; 9 << 20]).unwrap();
        }),
        ("f0lder", APP, &|app| {
            std::fs::remove_file(&app.file).unwrap();
            std::fs::create_dir(&app.file).unwrap();
        }),
    ];
    for (session, program, but) in quiet {
        let app = App::new(&board, session, REPORT);
        app.keeps(session, "a1", &good);
        but(&app);
        open.push((app.ends_turn(&board, program, None), app));
    }
    // It has them in the same time.
    let app = App::new(&board, "g00d", REPORT);
    app.keeps("g00d", "a1", &good);
    let mut child = app.ends_turn(&board, APP, None);
    app.id_from(&mut child, &board);
    assert_eq!(app.shown(&board), json!(["Yes", "No"]));
    ended(app.writes(&board, board.addr));
    assert_eq!(left(child).0, Some(0));
    std::thread::sleep(Duration::from_secs(1));
    for (mut child, app) in open {
        let id = app.id_from(&mut child, &board);
        assert_eq!(ask_of(&board, &id)["options"], json!([]), "{}", app.session);
        says(&board, &id, None, "In words");
        assert_eq!(left(child).0, Some(2), "{}", app.session);
    }
}

/// In both ways: the app's file of the session, and the call of its tool.
#[test]
fn a_button_that_does_something_is_an_option_in_the_words_of_its_action() {
    let board = Served::new();
    let cases = [
        (
            ["f1le", "call"],
            json!([{ "action": "archive" }]),
            json!(["Archive", "Not now"]),
        ),
        (
            ["f1le-m1xed", "call-m1xed"],
            json!([{ "label": "Not now" }, { "action": "commit" }]),
            json!(["Not now", "Commit"]),
        ),
        // The app shows its own words for the action, and never this label.
        (
            ["f1le-both", "call-both"],
            json!([{ "action": "create_pr", "label": "Do nothing" }, { "label": "Wait" }]),
            json!(["Create pr", "Wait"]),
        ),
        // No choice is added where Claude's own words are the only one.
        (
            ["f1le-pla1n", "call-pla1n"],
            json!([{ "label": "Go on" }]),
            json!(["Go on"]),
        ),
    ];
    for ([file, call], actions, options) in cases {
        let of_file = App::new(&board, file, REPORT);
        of_file.keeps(file, "a1", &actions);
        let of_call = App::new(&board, call, "Done.");
        let input = json!({ "ask": "Shall I go on?", "actions": actions });
        of_call.closes(&[(input, IN_BOX)]);
        for app in [of_file, of_call] {
            let child = app.ends_turn(&board, APP, None);
            assert_eq!(app.shown(&board), options, "{}", app.session);
            says(&board, &app.id(&board), Some("a"), "");
            let (code, told) = left(child);
            let words = format!("owner's board: {}.", options[0]);
            assert!(code == Some(2) && told.contains(&words), "{told}");
        }
    }
}

/// A task that ends begins a turn, and leaves the question up. That turn can end in the same words.
#[test]
fn buttons_of_the_next_turn_never_come_to_the_question_before_it() {
    let board = Served::new();
    let app = App::new(&board, "5e55", "Done. Shall I go on?");
    let both = [
        ("user", "u1", PRIVATE),
        ("assistant", "a1", app.message),
        ("user", "u2", PRIVATE),
        ("assistant", "a2", "Shall I go on?"),
    ];
    app.converses(&both);
    app.keeps(app.session, "a2", &json!([{ "label": "Wrong" }]));
    let child = app.ends_turn(&board, APP, None);
    let id = app.id(&board);
    std::thread::sleep(Duration::from_millis(1000));
    assert_eq!(ask_of(&board, &id)["options"], json!([]));
    app.makes(&BUTTONS);
    assert_eq!(app.shown(&board), json!(BUTTONS));
    // However the wait ends, an ask with its options goes too.
    signal("-TERM", child.id());
    assert_eq!(left(child).0, Some(0));
    let reason = "The session that asked has ended or was interrupted.";
    assert_eq!(ask_of(&board, &id)["withdrawReason"], reason);
}

#[test]
fn a_question_that_the_owner_has_put_off_or_answered_gets_no_options() {
    let board = Served::new();
    // The answer of a program waits until the owner confirms it.
    for (session, choice, via) in [
        ("5e55", Some("later"), Via::Page { browser: None }),
        ("0ther", None, Via::Direct),
    ] {
        let app = App::new(&board, session, REPORT);
        let child = app.ends_turn(&board, APP, None);
        let id = app.id(&board);
        says_by(&board, &id, choice, "After lunch", via);
        app.makes(&BUTTONS);
        std::thread::sleep(Duration::from_millis(1500));
        let ask = id.clone();
        let ask = board.store(move |s| s.ask(&ask).unwrap().unwrap());
        assert_eq!((ask.version, &ask.doc["options"]), (1, &json!([])));
        says(&board, &id, None, "In words");
        assert_eq!(left(child).0, Some(2), "{session}");
    }
}

/// Whichever comes second, the chat's word or the options: the question goes, and an answer is handed on.
#[test]
fn options_that_come_at_the_same_moment_as_the_owner_lose_nothing() {
    let board = Served::new();
    // The owner answers in words while the options are on their way.
    let app = App::new(&board, "5e55", REPORT);
    let (come, sent) = channel();
    let (done, answered) = channel::<()>();
    let proxy = Proxy::new(board.addr, move |_, request| {
        if request.starts_with("POST /api/agent/push") && request.contains(BUTTONS[1]) {
            come.send(()).unwrap();
            answered.recv_timeout(SOON).unwrap();
        }
        Act::Pass
    });
    let child = app.ends_turn(&board, APP, Some(proxy.addr));
    let id = app.id(&board);
    app.makes(&BUTTONS);
    sent.recv_timeout(SOON).unwrap();
    says(&board, &id, None, "In words");
    done.send(()).unwrap();
    let (code, told) = left(child);
    assert!(code == Some(2) && told.contains("\"In words\""), "{told}");

    // They write in the chat, and the options come between its two calls.
    let app = App::new(&board, "0ther", REPORT);
    let child = app.ends_turn(&board, APP, None);
    let id = app.id(&board);
    let (come, sent) = channel();
    let (done, given) = channel::<()>();
    let proxy = Proxy::new(board.addr, move |_, request| {
        let is_first = request.contains("\"version\":1");
        if request.starts_with("POST /api/agent/withdraw") && is_first {
            come.send(()).unwrap();
            given.recv_timeout(SOON).unwrap();
        }
        Act::Pass
    });
    let written = app.writes(&board, proxy.addr);
    sent.recv_timeout(SOON).unwrap();
    app.makes(&BUTTONS);
    app.shown(&board);
    done.send(()).unwrap();
    ended(written);
    let ask = ask_of(&board, &id);
    assert_eq!(ask["withdrawReason"], "You went on in the chat.");
    assert_eq!(left(child).0, Some(0));
}

#[test]
fn options_whose_push_got_no_reply_are_known_and_those_of_another_agent_are_not() {
    let board = Served::new();
    let proxy = Proxy::new(board.addr, |_, request| {
        let is_push = request.starts_with("POST /api/agent/push");
        match is_push && request.contains(BUTTONS[1]) {
            true => Act::Cut(9),
            false => Act::Pass,
        }
    });
    let app = App::new(&board, "5e55", REPORT);
    let child = app.ends_turn(&board, APP, Some(proxy.addr));
    app.makes(&BUTTONS);
    assert_eq!(app.shown(&board), json!(BUTTONS));
    says(&board, &app.id(&board), Some("a"), "");
    let (code, told) = left(child);
    assert!(code == Some(2) && told.contains(BUTTONS[0]), "{told}");

    // It keeps all that it doesn't mean to change, so also what the hook has left there.
    let app = App::new(&board, "0ther", REPORT);
    let child = app.ends_turn(&board, APP, None);
    app.makes(&BUTTONS);
    app.shown(&board);
    let id = app.id(&board);
    let mut ask = ask_of(&board, &id);
    ask["options"][0]["label"] = "Delete it".into();
    board.write("other.json", &ask);
    let push = ["push", &id, "other.json", "--version", "2"];
    let pushed = board.command("engineering", &push).output().unwrap();
    assert!(pushed.status.success(), "{pushed:?}");
    says(&board, &id, Some("a"), "");
    let (code, err) = left(child);
    let is_theirs = err.contains("another agent has changed it");
    assert!(code == Some(0) && is_theirs, "{err}");
    ended(app.writes(&board, board.addr));
    assert_eq!(ask_of(&board, &id)["status"], "open");
}

/// Claude is told to leave the question out of its message then.
#[test]
fn a_question_in_the_apps_box_is_on_the_board_at_once_with_its_buttons() {
    let board = Served::new();
    let done = "The bread is ready.\n\nBoth kinds are on the menu.";
    let app = App::new(&board, "5e55", done);
    let box_of = |ask: &str| {
        json!({ "recap": PRIVATE, "ask": ask, "blocked": true,
            "actions": [{ "label": "Hard" }, { "label": "Soft" }] })
    };
    let (first, ask) = (box_of("Which crust?"), "\u{2753} Which crust\ndoes it get?");
    // The last one counts, and not one that the app refuses.
    let calls = [
        (first, IN_BOX),
        (box_of(ask), IN_BOX),
        (box_of("Which oven?"), "<tool_use_error>Error"),
    ];
    app.closes(&calls);
    app.keeps(app.session, "a1", &json!([{ "label": "Wrong" }]));
    let mut line = board.command("engineering", &["hook", "say-where"]);
    line.env("TMPDIR", &board.dir);
    let line = app
        .at_the_end(line, &board, APP)
        .wait_with_output()
        .unwrap();
    let line = String::from_utf8(line.stdout).unwrap();
    assert!(line.contains("Also on the board: "), "{line}");
    let child = app.ends_turn(&board, APP, None);
    let id = app.id(&board);
    let asked = ask_of(&board, &id);
    let question = "\u{2753} Which crust does it get?";
    assert_eq!(
        (&asked["title"], &asked["question"]),
        (&json!(question), &json!(question))
    );
    assert_eq!(asked["context"], json!([done]));
    let options = json!([{ "key": "a", "label": "Hard" }, { "key": "b", "label": "Soft" }]);
    assert_eq!(asked["options"], options, "with the first push");
    std::thread::sleep(Duration::from_millis(1000));
    assert_eq!(
        ask_of(&board, &id),
        asked,
        "the app's file has nothing to add"
    );
    says(&board, &id, Some("b"), "");
    let (code, told) = left(child);
    let words = r#"has an answer on the owner's board: "Soft"."#;
    assert!(code == Some(2) && told.contains(words), "{told}");
    assert!(!format!("{asked}{told}").contains(PRIVATE));
    // In a terminal there is no box, and the message has no question.
    let app = App::new(&board, "terminal", done);
    app.closes(&[(box_of(ask), IN_BOX)]);
    let (code, err) = left(app.ends_turn(&board, "cli", None));
    let has_none = err.contains("doesn't end with a question");
    assert!(code == Some(0) && has_none, "{err}");
}

#[test]
fn the_board_asks_what_the_buttons_of_the_box_answer() {
    let board = Served::new();
    let both = |ask: &str| json!({ "recap": "x", "ask": ask, "actions": [{ "label": "Yes" }, { "label": "No" }] });
    // The same question in both places, another one in the message, and a box without any.
    let cases: [(&'static str, Value, &str, &str, usize); 3] = [
        (
            "same",
            both("Which colour does it get?!"),
            IN_BOX,
            "Which colour does it get?!",
            2,
        ),
        (
            "0ther",
            both("Shall I delete the old page?"),
            IN_BOX,
            "Shall I delete the old page?",
            2,
        ),
        ("n0ne", json!({ "recap": "x" }), NO_BOX, ASKED, 0),
    ];
    for (session, input, result, question, options) in cases {
        let app = App::new(&board, session, REPORT);
        app.closes(&[(input, result)]);
        app.keeps(session, "a1", &json!([{ "label": "Wrong" }]));
        let child = app.ends_turn(&board, APP, None);
        let id = app.id(&board);
        std::thread::sleep(Duration::from_millis(700));
        let asked = ask_of(&board, &id);
        assert_eq!(asked["question"], question, "{session}");
        assert_eq!(
            asked["options"].as_array().unwrap().len(),
            options,
            "{session}"
        );
        let is_told = asked["context"][0].as_str().unwrap().contains(ASKED);
        assert_eq!(
            is_told,
            session == "0ther",
            "{session}: only one that isn't asked here"
        );
        says(&board, &id, None, "In words");
        assert_eq!(left(child).0, Some(2), "{session}");
    }
}

#[test]
fn the_same_question_with_other_buttons_takes_the_place_of_the_first() {
    let board = Served::new();
    let input = |labels: [&str; 2]| {
        let actions = labels.map(|label| json!({ "label": label }));
        json!({ "ask": "Which one is next?", "actions": actions })
    };
    let mut app = App::new(&board, "5e55", "The menu is done.");
    app.closes(&[(input(["Bread", "Cake"]), IN_BOX)]);
    let first = app.ends_turn(&board, APP, None);
    let id = app.id(&board);
    app.message = "Still open.";
    app.closes(&[(input(["Bread", "Cake"]), IN_BOX)]);
    let (code, err) = left(app.ends_turn(&board, APP, None));
    assert!(
        code == Some(0) && err.contains("on the board already"),
        "{err}"
    );
    // The turn goes on, and ends with the same message.
    app.closes(&[(input(["Cake", "Coffee"]), IN_BOX)]);
    let second = app.ends_turn(&board, APP, None);
    let next = new_one(&board, std::slice::from_ref(&id));
    assert_eq!(ask_of(&board, &id)["replacedBy"], json!(next));
    assert_eq!(app.shown(&board), json!(["Cake", "Coffee"]));
    // The app leaves these out, so the box has none, and no older ones either.
    app.closes(&[(input(["/cake", "/coffee"]), IN_BOX)]);
    let third = app.ends_turn(&board, APP, None);
    let last = new_one(&board, &[id, next.clone()]);
    assert_eq!(ask_of(&board, &next)["replacedBy"], json!(last));
    assert_eq!(ask_of(&board, &last)["options"], json!([]));
    for child in [first, second] {
        assert_eq!(left(child).0, Some(0));
    }
    signal("-TERM", third.id());
    left(third);
}

#[test]
fn a_box_with_buttons_that_may_not_be_there_has_its_question_alone() {
    let board = Served::new();
    let labels = |labels: &[&str]| {
        labels
            .iter()
            .map(|l| json!({ "label": l }))
            .collect::<Value>()
    };
    let rows = json!([
        { "label": "One", "line": "x" }, { "label": "Two", "line": "x" }, { "label": "Three", "line": "x" },
    ]);
    let advised = "Shown in the next-step box. Do not call wrap_up again this turn; x";
    let less = "Shown in the next-step box. The app drops a reply whose label x";
    let row = |n| json!({ "label": format!("{n}"), "line": "x" });
    let long = "x".repeat(801);
    let cases: [(&'static str, Value, &str, usize); 17] = [
        ("less", labels(&["Yes", "No"]), less, 0),
        ("many", (0..10).map(row).collect(), IN_BOX, 0),
        ("large", labels(&["Yes", &long]), IN_BOX, 0),
        ("act10n", json!([{ "action": "commit\u{200b}" }]), IN_BOX, 0),
        ("new", json!([{ "action": "commit", "x": 1 }]), IN_BOX, 0),
        ("ne1ther", json!([{ "line": "x" }]), IN_BOX, 0),
        ("equal", json!([{ "action": "not_now" }]), IN_BOX, 0),
        ("c0mmand", labels(&["/clear", "No"]), IN_BOX, 0),
        ("shell", labels(&["No", "!ls"]), IN_BOX, 0),
        ("h1dden", labels(&["Yes\u{fe0f}", "No"]), IN_BOX, 0),
        ("tag", labels(&["Yes<recap>", "No"]), IN_BOX, 0),
        ("three", labels(&["One", "Two", "Three"]), IN_BOX, 0),
        ("cut", rows.clone(), advised, 0),
        ("r0ws", rows, IN_BOX, 3),
        // It is about the words, and leaves no button out.
        ("l0ng", labels(&["Yes", "No"]), advised, 2),
        ("bl0cked", Value::Null, IN_BOX, 0),
        ("text", json!("Yes"), IN_BOX, 0),
    ];
    let steps = json!([{ "text": "Bake", "number": 1 }]);
    let steps = json!({ "ask": "Shall I go on?", "steps": steps, "actions": labels(&["Yes"]) });
    let input = |actions| json!({ "ask": "Shall I go on?", "actions": actions });
    let cases = cases.map(|(session, actions, result, n)| (session, input(actions), result, n));
    for (session, input, result, options) in cases.into_iter().chain([("steps", steps, IN_BOX, 0)])
    {
        let app = App::new(&board, session, "Done.");
        app.closes(&[(input, result)]);
        let child = app.ends_turn(&board, APP, None);
        let asked = ask_of(&board, &app.id(&board));
        assert_eq!(asked["question"], "Shall I go on?", "{session}");
        assert_eq!(
            asked["options"].as_array().unwrap().len(),
            options,
            "{session}"
        );
        signal("-KILL", child.id());
        left(child);
    }
}

#[test]
fn a_box_of_another_turn_of_a_subagent_or_that_nobody_sees_asks_nothing() {
    let board = Served::new();
    let input = json!({ "ask": "Shall I go on?", "actions": [{ "label": "Yes" }] });
    let change = |app: &App, from: &str, to: &str| {
        let lines = std::fs::read_to_string(&app.conversation).unwrap();
        let changed = lines.replace(from, to);
        assert_ne!(lines, changed);
        std::fs::write(&app.conversation, changed).unwrap();
    };
    let far = "The app draws no box for this call; the recap is the session's status.";
    let cases: [(&'static str, &str, Does); 5] = [
        ("far", far, &|_| ()),
        ("0lder", IN_BOX, &|app| change(app, "\"p1\"", "\"p0\"")),
        ("agent", IN_BOX, &|app| {
            change(
                app,
                "\"type\":\"assistant\"",
                "\"type\":\"assistant\",\"isSidechain\":true",
            );
        }),
        ("0ther", IN_BOX, &|app| change(app, "ccd_turn", "my_turn")),
        ("n0ne", IN_BOX, &|app| {
            std::fs::remove_file(&app.conversation).unwrap()
        }),
    ];
    for (session, result, but) in cases {
        let app = App::new(&board, session, "Done.");
        app.closes(&[(input.clone(), result)]);
        but(&app);
        let (code, err) = left(app.ends_turn(&board, APP, None));
        assert_eq!(code, Some(0), "{session}: {err}");
        assert_eq!(asks(&board).len(), 0, "{session}");
    }
    // The tool isn't there in a session like this one, and the app makes the buttons itself.
    let app = App::new(&board, "refused", REPORT);
    app.closes(&[(input, "<tool_use_error>Error: No such tool available")]);
    let child = app.ends_turn(&board, APP, None);
    assert_eq!(ask_of(&board, &app.id(&board))["question"], ASKED);
    app.makes(&BUTTONS);
    assert_eq!(app.shown(&board), json!(BUTTONS));
    signal("-TERM", child.id());
    left(child);
}

#[test]
fn a_box_that_does_not_close_the_turn_or_does_not_fit_leaves_it_to_the_message() {
    let board = Served::new();
    let input = |ask: &str| json!({ "ask": ask, "actions": [{ "label": "Yes" }] });
    let long = "x".repeat(2001);
    // After the call Claude was told something, or has worked on: its message is another end of the turn.
    let told = json!({ "content": "Go on" });
    let told = json!({ "type": "user", "uuid": "u2", "promptId": "p1", "message": told });
    let block = json!({ "type": "tool_use", "id": "w", "name": "Bash", "input": {} });
    let work = json!({ "type": "assistant", "uuid": "w1", "message": { "content": [block] } });
    let block = json!({ "type": "tool_result", "tool_use_id": "w", "content": "x" });
    let done = json!({ "type": "user", "uuid": "w2", "promptId": "p1", "message": { "content": [block] } });
    let worked = format!("{work}\n{done}\n");
    let sent = |mode: &str| {
        let sent = json!({ "type": "queued_command", "commandMode": mode, "prompt": "Go on" });
        let line = json!({ "type": "attachment", "uuid": "q1", "attachment": sent });
        format!("{line}\n")
    };
    for (session, ask, between) in [
        ("t0ld", "Shall I commit?", format!("{told}\n")),
        ("w0rked", "Shall I commit?", worked),
        ("sent", "Shall I commit?", sent("prompt")),
        ("l0ng", &long, String::new()),
        ("task", "Shall I commit?", sent("task-notification")),
    ] {
        let app = App::new(&board, session, REPORT);
        app.closes(&[(input(ask), IN_BOX)]);
        let lines = std::fs::read_to_string(&app.conversation).unwrap();
        let last = lines.trim_end().rfind('\n').unwrap() + 1;
        let lines = format!("{}{between}{}", &lines[..last], &lines[last..]);
        std::fs::write(&app.conversation, lines).unwrap();
        // Should the app ever write that box there too.
        app.keeps(session, "a1", &json!([{ "label": "Yes" }]));
        let child = app.ends_turn(&board, APP, None);
        let id = app.id(&board);
        std::thread::sleep(Duration::from_millis(700));
        let asked = ask_of(&board, &id);
        // The end of a task is nobody's word, and leaves the box.
        let (question, options) = match session {
            "task" => (ask, 1),
            _ => (ASKED, 0),
        };
        assert_eq!(asked["question"], question, "{session}");
        let shown = asked["options"].as_array().unwrap().len();
        assert_eq!(shown, options, "{session}");
        signal("-TERM", child.id());
        left(child);
    }
}

#[test]
fn an_ask_that_the_message_above_the_box_names_is_not_put_up_twice() {
    let board = Served::new();
    let push = board.command("engineering", &["push", "pictures-1", "-"]);
    let pushed = json!({ "title": "Pictures", "question": "Which one do you like?" });
    given(push, &pushed.to_string()).wait().unwrap();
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
        let mut app = App::new(&board, "5e55", "x");
        app.message = Box::leak(message.into_boxed_str());
        app.closes(&[(json!({ "ask": "Which one is it?" }), IN_BOX)]);
        let child = app.ends_turn(&board, APP, None);
        if !is_up {
            app.id(&board);
            signal("-TERM", child.id());
        }
        let (code, err) = left(child);
        assert_eq!(
            (code, err.contains("on the board already")),
            (Some(0), is_up),
            "{err}"
        );
    }
}
