//! What `/keelboard:settings` changes about a project: the owner's rule on what to ask them (ADR-0028), and which
//! folders are one project (ADR-0025). The real binary, through the lines of the plugin.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::fs;
use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

#[path = "common/client.rs"]
mod client;
#[path = "common/computer.rs"]
mod computer;
#[path = "common/temp.rs"]
mod temp;
use client::{open, reply, Reply};
use computer::{given, write_program, Home, PLUGIN};

const ASK: &str = r#"{"title": "T", "question": "Q?", "options": [{"key": "a", "label": "A"}]}"#;

fn at(port: u16) -> SocketAddr {
    ([127, 0, 0, 1], port).into()
}

fn board(port: u16) -> Value {
    reply(open(at(port), "GET /api/board", &[])).2
}

/// The owner presses `choice` on the page and sends it.
fn answer(port: u16, id: &str, choice: &str) {
    let shown = board(port);
    let mut asks = shown["asks"].as_array().unwrap().iter();
    let ask = asks.find(|ask| ask["id"] == id).unwrap();
    let answer = json!({ "choice": choice, "for": ask["createdAt"], "askVersion": ask["version"] });
    let answer = answer.to_string();
    let length = format!("Content-Length: {}", answer.len());
    let line = format!("POST /api/asks/{}/answer", id.replace(':', "%3A"));
    let page = [
        "Content-Type: application/json",
        &length,
        "Keelboard-Page: 1",
    ];
    let mut stream = open(at(port), &line, &page);
    stream.write_all(answer.as_bytes()).unwrap();
    let (status, ..): Reply = reply(stream);
    assert_eq!(status, 200);
}

/// What Claude reads at `event`, null for nothing.
fn told(home: &Home, folder: &Path, event: &str, source: &str) -> Value {
    let input =
        json!({ "session_id": "5e55", "cwd": folder, "hook_event_name": event, "source": source });
    let (said, _) = given(home.hook(folder, event), &input.to_string());
    if said.is_null() {
        return said;
    }
    assert_eq!(said["hookSpecificOutput"]["hookEventName"], event);
    assert_eq!(said["systemMessage"], Value::Null, "the owner sees nothing");
    said["hookSpecificOutput"]["additionalContext"].clone()
}

fn json_of(home: &Home, folder: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&home.well(folder, args)).unwrap()
}

fn push(home: &Home, folder: &Path, id: &str) {
    fs::write(folder.join("ask.json"), ASK).unwrap();
    home.well(folder, &["create-or-update-ask", id, "ask.json"]);
}

fn ids(home: &Home, folder: &Path) -> Vec<String> {
    let mine = json_of(home, folder, &["list-asks"]);
    let asks = mine["asks"].as_array().unwrap().iter();
    asks.map(|ask| ask["id"].as_str().unwrap().into()).collect()
}

#[test]
fn the_rule_of_a_project_reaches_its_sessions_and_subagents_and_no_other_projects() {
    let home = Home::new();
    let port = home.board();
    let (shop, cafe) = (home.folder("shop"), home.folder("cafe"));
    for folder in [&shop, &cafe] {
        assert_eq!(told(&home, folder, "SessionStart", "startup"), Value::Null);
    }
    let words = "Лише гроші та випуски; не питай \"дрібниць\"";
    let asked = json_of(&home, &shop, &["rule", "set", words]);
    assert_eq!(asked["state"], "proposed");
    assert_eq!(
        asked["page"],
        format!("http://127.0.0.1:{port}/#shop:rule-1")
    );
    for source in ["startup", "resume"] {
        let said = told(&home, &shop, "SessionStart", source).to_string();
        assert!(!said.contains("гроші"), "before the yes: {said}");
    }
    answer(port, "shop:rule-1", "a");
    assert_eq!(json_of(&home, &shop, &["rule"])["rule"], words);
    let deep = home.folder("shop/src");
    for (folder, event, source) in [
        (&shop, "SessionStart", "startup"),
        (&deep, "SessionStart", "startup"),
        (&shop, "SessionStart", "resume"),
        (&shop, "SessionStart", "compact"),
        (&shop, "SubagentStart", ""),
    ] {
        let said = told(&home, folder, event, source);
        let said = said.as_str().unwrap();
        assert!(said.ends_with(&format!("«{words}»")), "{event}: {said}");
        // Each session and each subagent pays for it.
        assert!(said.len() - words.len() < 400, "{} bytes", said.len());
    }
    let said = home.well(&shop, &["doctor"]);
    assert!(
        said.contains("ok    rule: ") && said.contains(words),
        "{said}"
    );
    for event in ["SessionStart", "SubagentStart"] {
        assert_eq!(told(&home, &cafe, event, "startup"), Value::Null);
    }
}

#[test]
fn only_a_session_that_may_have_read_a_rule_hears_that_it_is_out() {
    let home = Home::new();
    let (port, shop) = (home.board(), home.folder("shop"));
    home.start(&shop);
    json_of(&home, &shop, &["rule", "set", "Money"]);
    answer(port, "shop:rule-1", "a");
    json_of(&home, &shop, &["rule", "clear"]);
    answer(port, "shop:rule-2", "a");
    assert_eq!(told(&home, &shop, "SessionStart", "startup"), Value::Null);
    assert_eq!(told(&home, &shop, "SessionStart", "clear"), Value::Null);
    for source in ["resume", "fork", "compact"] {
        let said = told(&home, &shop, "SessionStart", source);
        let said = said.as_str().unwrap();
        assert!(said.contains("no longer count"), "{source}");
        // The owner may have said something in this very session.
        assert!(
            said.contains("What the owner has said to you themselves"),
            "{said}"
        );
    }
    // Without a board a session begins as always.
    home.well(&shop, &["stop"]);
    assert_eq!(told(&home, &shop, "SubagentStart", ""), Value::Null);
}

#[test]
fn a_board_of_its_own_and_a_left_out_project_have_no_rule_of_another() {
    let home = Home::new();
    let port = home.board();
    let (shop, own) = (home.folder("shop"), home.folder("own"));
    home.well(&shop, &["join"]);
    json_of(&home, &shop, &["rule", "set", "Money"]);
    answer(port, "shop:rule-1", "a");
    let own_port = home.connect(&own);
    assert_eq!(told(&home, &own, "SessionStart", "startup"), Value::Null);
    json_of(&home, &own, &["rule", "set", "Colours"]);
    answer(own_port, "rule-1", "a");
    let said = told(&home, &own, "SessionStart", "startup");
    assert!(said.as_str().unwrap().contains("«Colours»"), "{said}");
    home.well(&shop, &["disconnect"]);
    for event in ["SessionStart", "SubagentStart"] {
        assert_eq!(told(&home, &shop, event, "startup"), Value::Null);
    }
}

/// `shop` with its rule and `shop-api`, each with an ask, before they are one.
fn two_folders(home: &Home) -> (u16, PathBuf, PathBuf) {
    let port = home.board();
    let (shop, api) = (home.folder("shop"), home.folder("shop-api"));
    for (folder, id) in [(&shop, "one"), (&api, "old")] {
        home.start(folder);
        push(home, folder, id);
    }
    json_of(home, &shop, &["rule", "set", "Money"]);
    answer(port, "shop:rule-1", "a");
    (port, shop, api)
}

#[test]
fn two_folders_are_one_project_and_nothing_of_the_old_one_is_lost() {
    let home = Home::new();
    let (port, shop, api) = two_folders(&home);
    let said = home.well(&api, &["join", "--with", "../shop"]);
    let part = format!("with:    {}", api.display());
    assert!(
        said.contains("name:    shop\n") && said.contains(&part),
        "{said}"
    );
    let left = "What shop-api has asked until now stays on the board";
    assert!(said.contains(left), "{said}");
    push(&home, &api, "two");
    assert_eq!(ids(&home, &api), ["one", "rule-1", "two"]);
    assert_eq!(ids(&home, &shop), ids(&home, &api));
    let said = told(&home, &api, "SessionStart", "startup");
    assert!(said.as_str().unwrap().contains("«Money»"), "{said}");
    let asks = board(port)["asks"].to_string();
    assert!(asks.contains("shop-api:old"), "{asks}");
    let doctor = home.well(&shop, &["doctor"]);
    assert!(doctor.contains("one project with"), "{doctor}");

    let said = home.well(&api, &["join", "--apart"]);
    assert!(said.contains("name:    shop-api\n"), "{said}");
    assert_eq!(ids(&home, &api), ["old"]);
    assert_eq!(told(&home, &api, "SessionStart", "startup"), Value::Null);
    let refused = home.refused(&api, &["join", "--apart"]);
    assert!(refused.contains("of its own already"), "{refused}");
}

#[test]
fn one_project_in_two_folders_is_left_out_and_comes_back_as_one() {
    let home = Home::new();
    let (_, shop, api) = two_folders(&home);
    home.well(&api, &["join", "--with", "../shop"]);
    home.well(&api, &["disconnect"]);
    assert_eq!(home.start(&shop).0, Value::Null);
    home.refused(&shop, &["list-asks"]);
    home.well(&api, &["join"]);
    assert_eq!(ids(&home, &shop).len(), 2);
    // Its folder may be gone.
    let moved = home.folder("").join("moved");
    fs::rename(&shop, &moved).unwrap();
    assert_eq!(ids(&home, &api).len(), 2);
}

#[test]
fn a_board_that_the_folder_had_for_itself_is_said_to_be_stopped_and_comes_back() {
    let home = Home::new();
    home.board();
    let api = home.folder("shop-api");
    home.connect(&api);
    push(&home, &api, "open");
    home.start(&home.folder("shop"));
    let said = home.well(&api, &["join", "--with", "../shop"]);
    assert!(said.contains("had for itself isn't used"), "{said}");
    assert!(ids(&home, &api).is_empty());
    home.well(&api, &["join", "--apart"]);
    home.well(&api, &["connect"]);
    assert_eq!(ids(&home, &api), ["open"]);
}

/// Neither was ever opened, and nothing has a key yet.
#[test]
fn two_new_folders_of_one_name_can_be_one_project() {
    let home = Home::new();
    home.board();
    let (one, two) = (home.folder("a/shop"), home.folder("b/shop"));
    home.well(&two, &["join", "--with", one.to_str().unwrap()]);
    push(&home, &two, "q");
    assert_eq!(ids(&home, &one), ["q"]);
}

#[test]
fn folders_never_belong_to_each_other_in_a_ring_and_a_part_goes_along() {
    let home = Home::new();
    home.board();
    let [a, b, c] = ["a", "b", "c"].map(|name| home.folder(name));
    let with = |folder: &Path, other: &Path| {
        home.well(folder, &["join", "--with", other.to_str().unwrap()])
    };
    with(&a, &b);
    for (folder, other) in [(&b, &a), (&a, &b), (&a, &a)] {
        let refused = home.refused(folder, &["join", "--with", other.to_str().unwrap()]);
        assert!(refused.contains("one project already"), "{refused}");
    }
    with(&b, &c);
    push(&home, &a, "q");
    assert_eq!(ids(&home, &c), ["q"]);
    let said = with(&a, &home.folder("e"));
    assert!(
        said.contains("one project with c. What it has asked as that stays there"),
        "{said}"
    );
    with(&a, &c);
    with(&c, &home.folder("d"));
    push(&home, &c, "r");
    assert_eq!(ids(&home, &a), ["r"]);

    // Nothing in a folder can bring this about, and a folder that is on no board takes nobody in.
    home.well(&home.folder("out"), &["disconnect"]);
    for nowhere in ["out", "/tmp", "missing"] {
        let other = home.folder("").join(nowhere);
        home.refused(&a, &["join", "--with", other.to_str().unwrap()]);
    }
    let both = home.refused(&a, &["join", "--with", "../e", "KEELBOARD_PROJECT_NAME=E"]);
    assert!(both.contains("one of these alone"), "{both}");
    assert_eq!(ids(&home, &a), ["r"]);
}

/// Claude Code shows no skill whose command fails, and `doctor` fails if something is to mend.
#[test]
fn the_skill_gets_what_there_is_whatever_is_wrong() {
    let home = Home::new();
    let shop = home.folder("shop");
    let look = |path: &str| {
        let run = format!("{PLUGIN}/run.sh");
        let mut look = home.command(&shop, "/bin/sh", &[&run, "doctor"]);
        let output = look.env("PATH", path).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    assert!(look("/usr/bin:/bin").contains("MEND  board"));
    home.board();
    home.start(&shop);
    let said = look("/usr/bin:/bin");
    for about in [
        "program",
        "project",
        "board",
        "rule",
        "templates",
        "language",
        "wake",
        "door",
    ] {
        assert!(
            said.contains(&format!("ok    {about}: ")),
            "{about}: {said}"
        );
    }
    assert!(said.contains("of a terminal or the desktop app"), "{said}");
    let program = home.0.join(".local/bin/keelboard");
    fs::rename(&program, home.0.join("kept")).unwrap();
    assert!(look("/usr/bin:/bin").starts_with("no program"));
    write_program(&program, "#!/bin/sh\nexit 2\n");
    let said = look("/usr/bin:/bin");
    assert!(
        said.contains("older") && said.contains(".local/bin/keelboard"),
        "{said}"
    );
    fs::rename(home.0.join("kept"), &program).unwrap();
}
