//! What the plugin's pane relies on (ADR-0030): the route that says what waits and nothing more, held until that
//! changes, and the hook that finds the board for it. The drawing itself is tested in `plugin/tests/`.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::thread::{sleep, spawn, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

#[path = "common/client.rs"]
mod client;
#[path = "common/computer.rs"]
mod computer;
#[path = "common/temp.rs"]
mod temp;
use client::{assert_refused, open, reply, Reply};
use computer::{given, send, write_program, Home, PLUGIN};

/// Far below the wait of a poll, far above what a reply that doesn't wait takes.
const SOON: Duration = Duration::from_secs(3);
const DESIGN: &str = "Authorization: Role garden-shop:design";
const OTHER: &str = "Authorization: Role cafe:cafe";

fn at(port: u16) -> SocketAddr {
    ([127, 0, 0, 1], port).into()
}

fn from(session: &str) -> String {
    format!("Keelboard-From: {}", json!({ "session": session }))
}

fn post(port: u16, path: &str, headers: &[&str], body: &Value) -> Value {
    let body = body.to_string();
    let length = format!("Content-Length: {}", body.len());
    let headers = [headers, &["Content-Type: application/json", &length]].concat();
    let mut stream = open(at(port), &format!("POST {path}"), &headers);
    stream.write_all(body.as_bytes()).unwrap();
    let (status, _, said) = reply(stream);
    assert!(matches!(status, 200 | 204), "{path}: {status} {said}");
    said
}

fn push(port: u16, headers: &[&str], id: &str) {
    let ask = json!({
        "title": format!("Title {id}"), "question": format!("Question {id}?"), "why": "A secret reason.",
        "options": [{ "key": "a", "label": "Yes" }],
    });
    let body = json!({ "id": id, "ask": ask });
    post(port, "/api/agent/push", headers, &body);
}

fn name(port: u16, role: &str, name: &str) {
    let body = json!({ "name": name });
    post(port, "/api/agent/project", &[role], &body);
}

fn waiting(port: u16, query: &str, headers: &[&str]) -> Reply {
    reply(open(at(port), &format!("GET /api/waiting{query}"), headers))
}

fn answer(port: u16, id: &str, choice: &str) {
    let board = reply(open(at(port), "GET /api/board", &[])).2;
    let mut asks = board["asks"].as_array().unwrap().iter();
    let ask = asks.find(|ask| ask["id"] == id).unwrap();
    let body = json!({ "choice": choice, "for": ask["createdAt"], "askVersion": ask["version"] });
    let path = format!("/api/asks/{}/answer", id.replace(':', "%3A"));
    post(port, &path, &["Keelboard-Page: 1"], &body);
}

#[test]
fn the_route_says_what_waits_and_nothing_more_and_a_question_only_to_its_own_session() {
    let home = Home::new();
    let port = home.board();
    home.well(&home.0, &["board", "KEELBOARD_LANGUAGE=uk"]);
    let (_, _, none) = waiting(port, "", &[]);
    assert_eq!(
        (&none["language"], &none["projects"]),
        (&json!("uk"), &json!([]))
    );

    push(port, &[DESIGN, &from("s1")], "logo");
    push(port, &[OTHER], "menu");
    push(port, &[DESIGN, &from("s2")], "colour");
    for id in ["later", "said"] {
        push(port, &[DESIGN, &from("s1")], id);
        answer(
            port,
            &format!("garden-shop:{id}"),
            if id == "later" { id } else { "a" },
        );
    }
    let draft = json!({ "title": "T", "question": "Q?", "status": "draft" });
    let draft = json!({ "id": "draft", "ask": draft });
    post(port, "/api/agent/push", &[DESIGN, &from("s1")], &draft);
    name(port, DESIGN, "Garden Shop");

    let logo = json!({ "id": "garden-shop:logo", "title": "Title logo", "who": "design" });
    let colour = json!({ "id": "garden-shop:colour", "title": "Title colour", "who": "design" });
    let menu = json!({ "id": "cafe:menu", "title": "Title menu" });
    let shown = |logo: &Value, colour: &Value| json!([{ "name": "Garden Shop", "asks": [logo, colour] }, { "name": "cafe", "asks": [menu] }]);
    let (status, head, all) = waiting(port, "", &[]);
    assert_eq!((status, &all["projects"]), (200, &shown(&logo, &colour)));
    let fields: Vec<_> = all.as_object().unwrap().keys().collect();
    assert_eq!(fields, ["inChat", "language", "projects", "version"]);
    assert_eq!(all["inChat"], json!([]));
    assert!(
        head.to_ascii_lowercase()
            .contains("cache-control: no-store"),
        "{head}"
    );

    let (_, _, own) = waiting(port, "", &[&from("s1")]);
    let mut asked = logo.clone();
    asked["question"] = "Question logo?".into();
    assert_eq!(own["projects"], shown(&asked, &colour));
    assert_ne!(own["version"], all["version"]);
    // One that the owner has reopened waits again, whatever its old answer.
    let settled = json!({ "id": "said", "answerVersion": 1 });
    post(port, "/api/agent/settle", &[DESIGN, &from("s1")], &settled);
    let board = reply(open(at(port), "GET /api/board", &[])).2;
    let mut asks = board["asks"].as_array().unwrap().iter();
    let said = asks.find(|ask| ask["id"] == "garden-shop:said").unwrap();
    let reopen = json!({ "endedAt": said["settledAt"] });
    let path = "/api/asks/garden-shop%3Asaid/reopen";
    post(port, path, &["Keelboard-Page: 1"], &reopen);
    let again = waiting(port, "", &[]).2;
    assert_eq!(again["projects"][0]["asks"][2]["id"], "garden-shop:said");
    // So does one that its agent has changed since the answer, but not one that was put off.
    push(port, &[DESIGN, &from("s1")], "changed");
    answer(port, "garden-shop:changed", "a");
    let ids = || {
        let all = waiting(port, "", &[]).2;
        let asks = all["projects"][0]["asks"].as_array().unwrap().clone();
        asks.into_iter().map(|ask| ask["id"].clone()).collect()
    };
    let before: Vec<Value> = ids();
    assert!(!before.contains(&json!("garden-shop:changed")));
    for id in ["changed", "later"] {
        let ask = json!({ "title": "T", "question": "Another one?", "options": [{ "key": "a", "label": "A" }] });
        let body = json!({ "id": id, "ask": ask, "version": 1 });
        post(port, "/api/agent/push", &[DESIGN, &from("s1")], &body);
    }
    let now: Vec<Value> = ids();
    assert_eq!(now[..3], before);
    assert_eq!(now[3..], ["garden-shop:changed"]);
    // As on the page, two projects of one name are told apart.
    name(port, OTHER, "Garden Shop");
    let names = waiting(port, "", &[]).2;
    assert_eq!(names["projects"][0]["name"], "Garden Shop (garden-shop)");
    assert_eq!(names["projects"][1]["name"], "Garden Shop (cafe)");
}

#[test]
fn a_question_of_a_dialog_says_where_it_stands_and_a_session_that_waits_in_its_chat_is_no_ask() {
    let home = Home::new();
    let port = home.board();
    let own = [DESIGN, &*from("s1")];
    let in_chat = json!({ "session": "s1", "folder": "shop" });
    for (id, refs) in [
        ("claude-0123456789abcdea-1", in_chat.clone()),
        ("claude-0123456789abcdeb-1", json!({ "call": "0c" })),
        ("logo", json!({ "call": "0c" })),
    ] {
        let ask = json!({ "title": id, "question": "Which?", "refs": refs });
        let push = json!({ "id": id, "ask": ask });
        post(port, "/api/agent/push", &own, &push);
    }
    // The role that nobody has said is only called after the project.
    let plain = ["Authorization: Role cafe:cafe", &*from("s3")];
    let ask = json!({ "title": "x", "question": "Which cup?", "refs": in_chat });
    let push = json!({ "id": "claude-0123456789abcdec-1", "ask": ask });
    post(port, "/api/agent/push", &plain, &push);

    let board = reply(open(at(port), "GET /api/board", &[])).2;
    // On the page too, also if nobody has said more than the role, as where that is set.
    let who = [0, 1].map(|n| board["inChat"][n]["who"].clone());
    assert_eq!(who, [json!("design"), Value::Null], "{board}");
    let mine = waiting(port, "", &own[1..]).2;
    let asks = &mine["projects"][0]["asks"];
    assert_eq!(asks.as_array().unwrap().len(), 2, "{mine}");
    let since = json!({ "in": "dialog", "at": board["asks"][0]["createdAt"] });
    assert_eq!(
        (&asks[0]["asked"], &asks[1]["asked"]),
        (&since, &Value::Null)
    );
    let cup =
        json!({ "kind": "question", "question": "Which cup?", "who": "shop", "project": "cafe" });
    assert_eq!(mine["inChat"], json!([cup]), "its own the owner sees there");
    let others = waiting(port, "", &[&from("s2")]).2;
    assert!(!others.to_string().contains("asked"), "{others}");
    let logo = json!({ "kind": "question", "question": "Which?", "who": "design", "project": "garden-shop" });
    assert_eq!(others["inChat"], json!([logo, cup]));
}

/// The board says it, and not the hook that has put it up: that one doesn't know the owner's language.
#[test]
fn a_session_that_waits_for_a_permission_or_a_step_says_so_in_the_boards_language_and_in_front_of_its_question(
) {
    let home = Home::new();
    let port = home.board();
    home.well(&home.0, &["board", "KEELBOARD_LANGUAGE=uk"]);
    let put_up = |id: &str, session: &str, about: &[(&str, &str)]| {
        let mut refs = json!({ "session": session, "folder": "shop" });
        for (name, value) in about {
            refs[name] = (*value).into();
        }
        let ask = json!({ "title": "x", "question": "Which cup?", "refs": refs });
        let push = json!({ "id": format!("claude-0123456789abcde{id}-1"), "ask": ask });
        post(port, "/api/agent/push", &[OTHER, &from(session)], &push);
    };
    let permission = ("waits", "permission");
    put_up("1", "s1", &[]);
    put_up("2", "s1", &[permission, ("tool", "Bash")]);
    put_up("3", "s2", &[permission, ("tool", "ExitPlanMode")]);
    put_up("4", "s3", &[permission]);
    put_up("5", "s4", &[("waits", "step")]);
    let said = |of: &Value| -> Vec<(String, String)> {
        let text = |line: &Value, name: &str| line[name].as_str().unwrap().to_owned();
        let lines = of["inChat"].as_array().unwrap().iter();
        lines
            .map(|line| (text(line, "kind"), text(line, "question")))
            .collect()
    };
    let line = |kind: &str, text: &str| (kind.to_owned(), text.to_owned());
    let run = line("permission", "Потрібен ваш дозвіл: виконати команду");
    let rest = [
        line("question", "План чекає на ваше схвалення"),
        line("permission", "Потрібен ваш дозвіл"),
        line("step", "Which cup?"),
    ];
    let board = || reply(open(at(port), "GET /api/board", &[])).2;
    let every = [vec![run], rest.to_vec()].concat();
    for all in [board(), waiting(port, "", &[]).2] {
        assert_eq!(said(&all), every, "one line for each session: {all}");
    }
    let own = waiting(port, "", &[&from("s1")]).2;
    assert_eq!(said(&own), rest, "its own the owner sees there");
    // It is answered, and the question still waits.
    let withdraw = json!({ "id": "claude-0123456789abcde2-1", "version": 1, "reason": "over" });
    post(
        port,
        "/api/agent/withdraw",
        &[OTHER, &from("s1")],
        &withdraw,
    );
    assert_eq!(said(&board())[0], line("question", "Which cup?"));
}

/// With a set role the board isn't told which session it is, but the line says it.
#[test]
fn a_session_with_a_set_role_is_not_told_of_its_own_line_either() {
    let home = Home::new();
    let port = home.board();
    let ask = json!({ "title": "x", "question": "Which cup?", "refs": { "session": "s1" } });
    let push = json!({ "id": "claude-0123456789abcdea-1", "ask": ask });
    post(port, "/api/agent/push", &[DESIGN], &push);
    assert_eq!(waiting(port, "", &[&from("s1")]).2["inChat"], json!([]));
    let line = json!([{ "kind": "question", "question": "Which cup?", "who": "design", "project": "garden-shop" }]);
    assert_eq!(waiting(port, "", &[&from("s2")]).2["inChat"], line);
    assert_eq!(waiting(port, "", &[]).2["inChat"], line);
}

fn poll(port: u16, version: &Value) -> JoinHandle<Reply> {
    let query = format!("?since={}", version.as_str().unwrap());
    spawn(move || waiting(port, &query, &[&from("s1")]))
}

#[test]
fn it_is_held_until_there_is_something_else_to_show() {
    let home = Home::new();
    let port = home.board();
    push(port, &[DESIGN, &from("s1")], "logo");
    let version = |port| waiting(port, "", &[&from("s1")]).2["version"].clone();
    let before = version(port);
    let held = poll(port, &before);
    sleep(Duration::from_millis(300));
    // The page has this, and wakes. Nothing here shows it.
    let cursor = || reply(open(at(port), "GET /api/board", &[])).2["cursor"].clone();
    let seen = cursor();
    name(port, "Authorization: Role quiet:quiet", "Quiet");
    assert_ne!(cursor(), seen);
    sleep(Duration::from_millis(300));
    assert!(!held.is_finished(), "woken by what it doesn't show");
    let t0 = Instant::now();
    answer(port, "garden-shop:logo", "later");
    let woken = held.join().unwrap().2;
    assert!(t0.elapsed() < SOON, "slept through the change");
    assert_eq!(woken["projects"], json!([]));

    // A board that has started again still knows what the caller has, and a stop holds nobody.
    let held = poll(port, &woken["version"]);
    sleep(Duration::from_millis(300));
    let t0 = Instant::now();
    home.well(&home.0, &["stop"]);
    assert!(t0.elapsed() < SOON, "the poll held the stop");
    assert_eq!(held.join().unwrap().2["version"], woken["version"]);
    home.well(&home.0, &["start"]);
    assert_eq!(version(port), woken["version"]);

    // Any other version is an old one.
    let t0 = Instant::now();
    assert_eq!(waiting(port, "?since=0123456789abcdef", &[]).0, 200);
    assert!(t0.elapsed() < SOON);
    for bad in [
        "?since=",
        "?since=1",
        "?sinse=0123456789abcdef",
        "?since=0123456789abcdeg",
        "?since=0123456789abcdef&x=1",
    ] {
        assert_refused(&waiting(port, bad, &[]), 400, "bad_cursor", bad);
    }
    let bad = waiting(port, "", &["Keelboard-From: s1"]);
    assert_refused(&bad, 400, "malformed", "a session that isn't said as JSON");
    let agent = waiting(port, "", &[DESIGN]);
    assert_refused(&agent, 403, "not_owner", "an agent that says so");
}

/// As the module in the plugin starts it, with what Claude Code gives it for a session in `folder`.
fn pane(home: &Home, folder: &Path) -> Command {
    let run = format!("{PLUGIN}/run.sh");
    let mut command = home.command(folder, "/bin/sh", &[&run, "hook", "pane"]);
    command.env("CLAUDE_PROJECT_DIR", folder);
    command
}

fn told(command: Command) -> Value {
    given(command, "").0
}

#[test]
fn the_program_says_where_the_board_of_a_project_is_and_in_which_words() {
    let home = Home::new();
    let port = home.board();
    home.well(&home.0, &["board", "KEELBOARD_LANGUAGE=uk"]);
    let (shop, cafe) = (home.folder("shop"), home.folder("cafe"));
    home.start(&shop);
    let said = told(pane(&home, &shop));
    assert_eq!(said["board"], format!("http://127.0.0.1:{port}"));
    assert_eq!(said["language"], "uk");

    // The module asks for no word that isn't there, in any language, and there is none too many.
    let module = fs::read_to_string(format!("{PLUGIN}/hooks/register.js")).unwrap();
    let used = module.split("say('").skip(1);
    let mut used: BTreeSet<_> = used.map(|part| part.split('\'').next().unwrap()).collect();
    // The plugin of 0.1.0 gives its pane this name, and opens none without it.
    used.insert("board.name");
    for language in ["en", "uk", "ru"] {
        let words = said["words"][language].as_object().unwrap();
        let words: BTreeSet<_> = words.keys().map(String::as_str).collect();
        assert_eq!(words, used, "{language}");
    }

    // A board of its own, and one that the session names, wherever that is.
    let own = home.connect(&cafe);
    let said = told(pane(&home, &cafe));
    assert_eq!(said["board"], format!("http://127.0.0.1:{own}"));
    assert_eq!(said["language"], "en");
    let mut named = pane(&home, &cafe);
    named.env("KEELBOARD_URL", format!("http://localhost:{port}"));
    assert_eq!(told(named)["board"], format!("http://localhost:{port}"));
    let mut elsewhere = pane(&home, &shop);
    elsewhere.env("KEELBOARD_URL", "http://192.168.1.5:8080");
    assert_eq!(told(elsewhere), Value::Null);
}

#[test]
fn the_first_session_of_all_waits_for_its_board_and_one_that_is_off_is_named_too() {
    let home = Home::new();
    let shop = home.folder("shop");
    let never = home.folder("never");
    let first: Child = send(pane(&home, &shop), "");
    // At the same moment the other hook writes the project down and starts the board.
    let port = home.board();
    home.start(&shop);
    let said = first.wait_with_output().unwrap();
    let said: Value = serde_json::from_slice(&said.stdout).unwrap();
    assert_eq!(said["board"], format!("http://127.0.0.1:{port}"));

    home.well(&home.0, &["stop"]);
    let t0 = Instant::now();
    let unknown = send(pane(&home, &never), "");
    assert_eq!(told(pane(&home, &shop))["board"], said["board"]);
    // Nobody has written this one down.
    assert!(unknown.wait_with_output().unwrap().stdout.is_empty());
    assert!(t0.elapsed() < Duration::from_secs(10), "it waits too long");
    assert!(home.place(&never).is_none());
}

/// `shop` and `cafe`, both on the one board.
fn two_projects(home: &Home) -> [PathBuf; 2] {
    home.board();
    ["shop", "cafe"].map(|name| {
        let folder = home.folder(name);
        home.start(&folder);
        assert!(told(pane(home, &folder)).is_object());
        folder
    })
}

#[test]
fn a_switch_takes_the_pane_away_for_all_projects_or_for_one() {
    let home = Home::new();
    let [shop, cafe] = two_projects(&home);
    let has_pane = |folder: &Path| told(pane(&home, folder)).is_object();
    home.well(&shop, &["join", "KEELBOARD_PANE=off"]);
    assert_eq!((has_pane(&shop), has_pane(&cafe)), (false, true));
    let mut session = pane(&home, &shop);
    session.env("KEELBOARD_PANE", "on");
    assert!(told(session).is_object());
    // What a project says goes first, and one with a board of its own goes by the switch for all too.
    home.well(&home.0, &["board", "KEELBOARD_PANE=off"]);
    home.well(&shop, &["join", "KEELBOARD_PANE=on"]);
    assert_eq!((has_pane(&shop), has_pane(&cafe)), (true, false));
    home.connect(&cafe);
    assert!(!has_pane(&cafe));
    let doctor = |folder| home.well(folder, &["doctor"]);
    assert!(doctor(&shop).contains("pane: Claude Code shows"));
    assert!(doctor(&cafe).contains("pane: off"));
    for command in ["join", "board"] {
        let refused = home.refused(&shop, &[command, "KEELBOARD_PANE=aus"]);
        assert!(refused.contains("neither on nor off"), "{refused}");
    }
}

#[test]
fn it_says_nothing_where_there_can_be_no_pane() {
    let home = Home::new();
    let [shop, cafe] = two_projects(&home);
    // `claude -p`, one from before it said who is there, and a session in the background.
    for nobody in [
        &[("CLAUDE_CODE_SESSION_ATTENDED", "0")][..],
        &[("CLAUDE_CODE_ENTRYPOINT", "sdk-cli")],
        &[
            ("CLAUDE_JOB_DIR", "/x"),
            ("CLAUDE_CODE_ENTRYPOINT", "cli"),
            ("CLAUDE_CODE_SESSION_ATTENDED", "0"),
        ],
    ] {
        let mut session = pane(&home, &shop);
        session.envs(nobody.iter().copied());
        assert_eq!(told(session), Value::Null, "{nobody:?}");
    }
    home.well(&shop, &["disconnect"]);
    for folder in [&shop, &home.0] {
        assert_eq!(told(pane(&home, folder)), Value::Null, "{folder:?}");
    }
    // Without the program, and with an older one, which takes the call for a mistake.
    let program = home.0.join(".local/bin/keelboard");
    fs::remove_file(&program).unwrap();
    assert_eq!(told(pane(&home, &cafe)), Value::Null);
    let older =
        "#!/bin/sh\n[ \"$2\" = --help ] && echo 'hook start-board' && exit\necho 'usage' >&2\n";
    write_program(&program, older);
    assert_eq!(told(pane(&home, &cafe)), Value::Null);
}
