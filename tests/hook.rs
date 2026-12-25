//! Claude Code's hook (ADR-0018): the real binary with the hook's JSON on standard input, against a real
//! board. Whatever is in the way, it ends with exit 0 and makes no decision, and then the chat's answer counts.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::io::Write;
use std::net::TcpListener;
use std::process::{Child, Command, Output, Stdio};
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

/// It refuses the field that it doesn't know, and nothing of the call goes up.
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
            assert_eq!(reply, Value::Null);
            assert!(err.contains("in the chat only"), "{err}");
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
        with("type", "number".into()),
        with("options", json!([{ "label": "A", "preview": "<b>" }])),
        // These two break a limit of the board.
        with("options", ten.into()),
        with("header", "x".repeat(901).into()),
    ] {
        let (reply, err) = ended(given(hook(&board, "30s"), &input));
        assert_eq!(reply, Value::Null, "{input}");
        let marked = board.command("engineering", &["hook", "say-where"]);
        let (marked, _) = ended(given(marked, &input));
        assert_eq!(marked, Value::Null, "{input}");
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
        assert_eq!(ended(child).0, Value::Null, "{event}");
        assert_eq!(statuses(&board), vec!["withdrawn"; n + 1], "{event}");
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
