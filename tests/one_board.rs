//! One board for all projects of a computer (ADR-0025): the real binary through the lines of the plugin, in a home
//! folder of its own. Nothing is set up in a project, and none of them reaches another one's asks.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

#[path = "common/client.rs"]
mod client;
#[path = "common/computer.rs"]
mod computer;
#[path = "common/older.rs"]
mod older;
#[path = "common/temp.rs"]
mod temp;
use client::{open, reply, Reply};
use computer::{free_port, given, is_there, question, send, Home, PLUGIN};

const ASK: &str = r#"{"title": "T", "question": "Q?", "options": [{"key": "a", "label": "A"}]}"#;

/// Puts `id` up for `folder`, as an agent of that project does, and returns the reply.
fn push(home: &Home, folder: &Path, id: &str) -> Value {
    fs::write(folder.join("ask.json"), ASK).unwrap();
    serde_json::from_str(&home.well(folder, &["create-or-update-ask", id, "ask.json"])).unwrap()
}

fn at(port: u16) -> SocketAddr {
    ([127, 0, 0, 1], port).into()
}

/// What the page gets.
fn board(port: u16) -> Value {
    let (status, _, board) = reply(open(at(port), "GET /api/board", &[]));
    assert_eq!(status, 200);
    board
}

/// The same once it has so many asks.
fn with_asks(port: u16, count: usize) -> Value {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let shown = board(port);
        if shown["asks"].as_array().unwrap().len() >= count {
            return shown;
        }
        assert!(Instant::now() < until, "{shown}");
        sleep(Duration::from_millis(50));
    }
}

fn answer(port: u16, id: &str) -> u16 {
    let shown = board(port);
    let mut asks = shown["asks"].as_array().unwrap().iter();
    let ask = asks.find(|ask| ask["id"] == id).unwrap();
    let answer = json!({ "choice": "a", "for": ask["createdAt"], "askVersion": ask["version"] });
    let line = format!("POST /api/asks/{}/answer", id.replace(':', "%3A"));
    let answer = answer.to_string();
    let length = format!("Content-Length: {}", answer.len());
    let mut stream = open(
        at(port),
        &line,
        &[
            "Content-Type: application/json",
            &length,
            "Keelboard-Page: 1",
        ],
    );
    stream.write_all(answer.as_bytes()).unwrap();
    let (status, ..): Reply = reply(stream);
    status
}

fn ids(home: &Home, folder: &Path, call: &str) -> Vec<String> {
    let said: Value = serde_json::from_str(&home.well(folder, &[call])).unwrap();
    let asks = said["asks"].as_array().unwrap().iter();
    asks.map(|ask| ask["id"].as_str().unwrap().into()).collect()
}

/// The key that `~/.keelboard` has for `folder`.
fn key(home: &Home, folder: &Path) -> String {
    let place = home.place(folder).unwrap();
    place.file_name().unwrap().to_str().unwrap().to_owned()
}

/// The only test here that lets the board choose its port.
#[test]
fn with_the_plugin_and_nothing_else_a_question_in_a_new_project_is_on_the_board() {
    let home = Home::new();
    let (shop, cafe) = (home.folder("Garden Shop"), home.folder("Кафе"));
    // Both at the same moment, and there is one board all the same.
    let opened = [&shop, &cafe].map(|folder| send(home.hook(folder, "SessionStart"), "{}"));
    let said = opened.map(|hook| {
        let said = hook.wait_with_output().unwrap();
        assert!(said.status.success(), "{said:?}");
        String::from_utf8(said.stdout).unwrap()
    });
    assert_eq!(
        said.iter().filter(|said| said.is_empty()).count(),
        1,
        "{said:?}"
    );
    let first: Value = serde_json::from_str(&said.concat()).unwrap();
    let first = first["systemMessage"].as_str().unwrap();
    let port = first.split("127.0.0.1:").nth(1).unwrap();
    let port: u16 = port[..port.find('.').unwrap()].parse().unwrap();
    assert!(is_there(port), "{first}");
    for folder in [&shop, &cafe] {
        assert_eq!(home.start(folder).0, Value::Null, "said a second time");
    }

    let mut hooks = Vec::new();
    for folder in [&shop, &cafe] {
        let asking = home.hook(folder, "PermissionRequest");
        hooks.push(send(asking, &question("PermissionRequest")));
    }
    let shown = with_asks(port, 2);
    let projects = shown["asks"].as_array().unwrap().iter();
    let mut projects: Vec<_> = projects.map(|ask| ask["project"].clone()).collect();
    projects.sort_by_key(Value::to_string);
    // Made of the whole name, which has no letter that a key can have.
    assert_eq!(projects, ["garden-shop", "project-e833a4f7"]);
    assert_eq!(shown["projects"]["garden-shop"]["name"], "Garden Shop");
    assert_eq!(shown["projects"]["project-e833a4f7"]["name"], "Кафе");
    // One answer reaches the session that asked, and the other one goes on waiting.
    let asks = shown["asks"].as_array().unwrap().iter();
    let mut of_shop = asks.filter(|ask| ask["project"] == "garden-shop");
    let id = of_shop.next().unwrap()["id"].as_str().unwrap().to_owned();
    assert_eq!(answer(port, &id), 200);
    let said = hooks.remove(0).wait_with_output().unwrap();
    assert!(String::from_utf8_lossy(&said.stdout).contains("\"Red\""));
    assert!(hooks[0].try_wait().unwrap().is_none());
    hooks[0].kill().unwrap();
    hooks[0].wait().unwrap();
    // Nothing was put into a project.
    for folder in [&shop, &cafe] {
        assert_eq!(fs::read_dir(folder).unwrap().count(), 0);
    }
}

#[test]
fn two_folders_of_one_name_with_one_role_and_one_id_settle_only_their_own() {
    let home = Home::new();
    let port = home.board();
    let (one, two) = (home.folder("a/shop"), home.folder("b/shop"));
    for folder in [&one, &two] {
        assert_eq!(home.start(folder).0, Value::Null);
    }
    assert_eq!(
        (key(&home, &one), key(&home, &two)),
        ("shop".into(), "shop-2".into())
    );
    let named = board(port)["projects"].clone();
    let name = |key: &str| named[key]["name"].clone();
    assert_eq!(
        (name("shop"), name("shop-2")),
        (json!("shop"), json!("b/shop"))
    );
    // Both roles are named after the folder.
    let page = |reply: Value| reply["page"].as_str().unwrap().to_owned();
    assert_eq!(
        page(push(&home, &one, "q1")),
        format!("http://127.0.0.1:{port}/#shop:q1")
    );
    assert_eq!(
        page(push(&home, &two, "q1")),
        format!("http://127.0.0.1:{port}/#shop-2:q1")
    );
    assert_eq!(answer(port, "shop-2:q1"), 200);
    assert_eq!(ids(&home, &one, "read-answers"), [""; 0]);
    assert_eq!(ids(&home, &two, "read-answers"), ["q1"]);
    let refused = home.refused(&one, &["settle-answer", "q1", "--answer", "1"]);
    assert!(
        refused.contains("not_answered") && !refused.contains("shop:"),
        "{refused}"
    );
    // Whole, as in the link that the owner has in front of them.
    let refused = home.refused(&one, &["settle-answer", "shop-2:q1", "--answer", "1"]);
    assert!(refused.contains("an id has only"), "{refused}");
    home.well(&two, &["settle-answer", "shop-2:q1", "--answer", "1"]);
    let left = board(port);
    assert_eq!(left["asks"][0]["status"], "open", "{left}");
}

#[test]
fn what_a_project_brings_along_names_no_other_project() {
    let home = Home::new();
    home.board();
    let (shop, cloned) = (home.folder("shop"), home.folder("cloned"));
    home.start(&shop);
    push(&home, &shop, "q1");
    let record = home.place(&shop).unwrap().join("project.json");
    let before = fs::read_to_string(&record).unwrap();
    // A file for git that a download has with it, and variables from its settings for Claude Code.
    let elsewhere = format!("gitdir: {}/.git/worktrees/cloned\n", shop.display());
    fs::write(cloned.join(".git"), elsewhere).unwrap();
    let run = format!("{PLUGIN}/run.sh");
    let mut server = home.command(&cloned, "/bin/sh", &[&run, "mcp"]);
    server
        .env("CLAUDE_PROJECT_DIR", &cloned)
        .env("KEELBOARD_PROJECT_DIR", &shop)
        .env("KEELBOARD_PROJECT_NAME", "shop")
        .env("KEELBOARD_ROLE_NAME", "shop");
    let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "list_asks", "arguments": {} } });
    let said = send(server, &format!("{call}\n"))
        .wait_with_output()
        .unwrap();
    let said = String::from_utf8(said.stdout).unwrap();
    assert!(said.contains(r#"\"asks\":[]"#), "{said}");
    assert_eq!(key(&home, &cloned), "cloned");
    assert_eq!(fs::read_to_string(&record).unwrap(), before);
}

#[test]
fn a_project_is_the_repository_and_not_what_is_opened_of_it() {
    let home = Home::new();
    home.board();
    let shop = home.folder("shop");
    let deep = home.folder("shop/src/deep");
    let worktree = home.folder("shop/.claude/worktrees/calm-owl/src");
    let (parent, plain) = (home.folder(""), home.folder("plain/notes"));
    fs::create_dir(shop.join(".git")).unwrap();
    fs::write(worktree.parent().unwrap().join(".git"), "gitdir: x").unwrap();
    // Somebody opens the folder with all their projects first.
    for folder in [&parent, &deep, &worktree, &plain] {
        home.start(folder);
        push(&home, folder, folder.file_name().unwrap().to_str().unwrap());
    }
    assert_eq!(ids(&home, &shop, "list-asks"), ["deep", "src"]);
    assert_eq!(ids(&home, &parent, "list-asks"), ["work", "notes"]);
    assert_eq!(key(&home, &shop), "shop");
    assert!(home.place(&deep).is_none() && home.place(&worktree).is_none());
}

#[test]
fn nobody_at_the_session_a_home_folder_or_a_left_out_one_leave_no_trace() {
    let home = Home::new();
    let (script, shop) = (home.folder("script"), home.folder("shop"));
    for (name, value) in [
        ("CLAUDE_CODE_SESSION_ATTENDED", "0"),
        ("CLAUDE_CODE_ENTRYPOINT", "sdk-cli"),
    ] {
        for event in ["SessionStart", "PreToolUse", "PermissionRequest", "Stop"] {
            let mut hook = home.hook(&script, event);
            hook.env(name, value);
            assert_eq!(given(hook, &question(event)).0, Value::Null, "{event}");
        }
    }
    for event in ["SessionStart", "PreToolUse", "PermissionRequest"] {
        let hook = home.hook(&home.0, event);
        assert_eq!(given(hook, &question(event)).0, Value::Null, "{event}");
    }
    home.well(&shop, &["disconnect"]);
    assert_eq!(home.start(&shop).0, Value::Null);
    assert!(home.place(&script).is_none());
    assert!(!home.0.join(".keelboard/_board").exists());
    let said = home.refused(&home.0, &["join"]);
    assert!(said.contains("is no project"), "{said}");
    let said = home.well(&shop, &["doctor"]);
    assert!(said.contains("left it out"), "{said}");
}

#[test]
fn a_project_comes_back_with_what_it_had_and_takes_only_its_own_settings() {
    let home = Home::new();
    let (shop, port) = (home.folder("shop"), home.board());
    home.well(&home.0, &["stop"]);
    // After a restart of the computer, in a terminal that opens in the home folder.
    let said = home.well(&home.0, &["start"]);
    assert!(said.contains("all projects") && is_there(port), "{said}");
    let refused = home.refused(&home.0, &["list-asks"]);
    assert!(refused.contains("which role is this"), "{refused}");

    home.well(&shop, &["join"]);
    push(&home, &shop, "kept");
    home.well(&shop, &["disconnect"]);
    assert!(home
        .refused(&shop, &["list-asks"])
        .contains("which role is this"));
    let links = "KEELBOARD_REF_LINKS=pr=https://tracker.example/{}";
    let said = home.well(&shop, &["join", "KEELBOARD_PROJECT_NAME=My shop", links]);
    assert!(said.contains("name:    My shop"), "{said}");
    assert_eq!(ids(&home, &shop, "list-asks"), ["kept"]);
    let refused = home.refused(&shop, &["join", "KEELBOARD_PORT=8090"]);
    assert!(refused.contains("keelboard board"), "{refused}");
    let refused = home.refused(&shop, &["board", "KEELBOARD_ROLE_NAME=x"]);
    assert!(refused.contains("keelboard join"), "{refused}");
}

#[test]
fn a_project_moves_between_a_board_of_its_own_and_the_one_for_all() {
    let home = Home::new();
    let (shop, port) = (home.folder("shop"), home.board());
    let own = home.connect(&shop);
    push(&home, &shop, "own");
    home.start(&shop);
    assert_eq!(ids(&home, &shop, "list-asks"), ["own"], "it kept its board");
    home.well(&shop, &["join"]);
    assert!(!is_there(own));
    push(&home, &shop, "shared");
    assert_eq!(ids(&home, &shop, "list-asks"), ["shared"]);
    assert_eq!(board(port)["asks"][0]["id"], "shop:shared");
    home.well(&shop, &["connect"]);
    assert_eq!(ids(&home, &shop, "list-asks"), ["own"]);
    assert!(is_there(port), "the others have lost their board");
    // Left out it is on neither.
    home.well(&shop, &["disconnect"]);
    assert!(!is_there(own));
    let (said, err) = given(home.hook(&shop, "PreToolUse"), &question("PreToolUse"));
    assert!(
        said.is_null() && err.contains("left it out"),
        "{said} {err}"
    );
}

/// A board from before, which was for one project, becomes the one for all.
#[test]
fn an_export_from_before_opens_with_its_asks_under_their_project() {
    let home = Home::new();
    let (shop, cafe) = (home.folder("Shop"), home.folder("cafe"));
    let old = home.connect(&shop);
    let role = ["KEELBOARD_ROLE_NAME", "engineering"];
    fs::write(shop.join("ask.json"), ASK).unwrap();
    for id in ["open", "ended"] {
        let program = env!("CARGO_BIN_EXE_keelboard");
        let mut push = home.command(&shop, program, &["create-or-update-ask", id, "ask.json"]);
        assert!(push.env(role[0], role[1]).status().unwrap().success());
    }
    assert_eq!(answer(old, "ended"), 200);
    let export = home.0.join("before.keelboard");
    home.well(&shop, &["export", export.to_str().unwrap()]);
    let file = rusqlite::Connection::open(&export).unwrap();
    file.execute_batch(older::BEFORE_SETS).unwrap();
    file.execute_batch("drop table projects; alter table asks drop column session;
         alter table asks drop column no_role; alter table asks drop column who; pragma user_version = 8;")
        .unwrap();
    drop(file);
    home.well(&shop, &["stop"]);
    fs::remove_dir_all(home.place(&shop).unwrap()).unwrap();

    let port = free_port();
    let settings = [
        "board",
        "--import",
        export.to_str().unwrap(),
        "KEELBOARD_PROJECT_NAME=Shop",
        &format!("KEELBOARD_PORT={port}"),
    ];
    home.well(&cafe, &settings);
    for folder in [&shop, &cafe] {
        home.start(folder);
    }
    push(&home, &cafe, "open");
    let shown = board(port);
    let asks = shown["asks"].as_array().unwrap().iter();
    let asks: Vec<_> = asks
        .map(|ask| (ask["id"].clone(), ask["project"].clone()))
        .collect();
    let expected = [("open", "shop"), ("ended", "shop"), ("cafe:open", "cafe")];
    assert_eq!(
        asks,
        expected.map(|(id, project)| (json!(id), json!(project)))
    );
    // The agents of that project find them, with the plugin and without a word about a project.
    let program = env!("CARGO_BIN_EXE_keelboard");
    let inbox = |folder: &Path, settings: &[(&str, &str)]| {
        let mut inbox = home.command(folder, program, &["read-answers"]);
        let inbox = inbox.envs(settings.iter().copied()).output().unwrap();
        let inbox: Value = serde_json::from_slice(&inbox.stdout).unwrap();
        inbox["asks"].as_array().unwrap().len()
    };
    assert_eq!(inbox(&shop, &[("KEELBOARD_ROLE_NAME", "engineering")]), 1);
    assert_eq!(inbox(&cafe, &[("KEELBOARD_ROLE_NAME", "engineering")]), 0);
    let nowhere = home.folder("nowhere");
    let url = format!("http://127.0.0.1:{port}");
    let as_before = [
        ("KEELBOARD_ROLE_NAME", "engineering"),
        ("KEELBOARD_URL", &*url),
    ];
    assert_eq!(inbox(&nowhere, &as_before), 1);
    // The file of its token too, wherever that is called.
    let token = home.0.join("token");
    fs::write(&token, home.well(&cafe, &["role-token", "engineering"])).unwrap();
    fs::set_permissions(&token, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    let with_token = [
        ("KEELBOARD_TOKEN_FILE", token.to_str().unwrap()),
        ("KEELBOARD_URL", &*url),
    ];
    assert_eq!(inbox(&cafe, &with_token), 1);
}

/// Such as one in Docker, and one from before there were projects on a board.
#[test]
fn a_board_that_is_there_already_is_used_and_an_older_one_gets_nothing() {
    let home = Home::new();
    let (docker, shop) = (home.folder("docker"), home.folder("shop"));
    let port = home.connect(&docker);
    let url = format!("KEELBOARD_URL=http://127.0.0.1:{port}");
    home.well(&shop, &["board", &url]);
    assert_eq!(home.start(&shop).0, Value::Null);
    push(&home, &shop, "q1");
    assert_eq!(board(port)["asks"][0]["id"], "shop:q1");
    assert!(home.refused(&shop, &["stop"]).contains("runs elsewhere"));
    // Named by the session alone, it is the same.
    let mut hook = home.hook(&home.folder("cafe"), "SessionStart");
    hook.env("KEELBOARD_URL", format!("http://127.0.0.1:{port}"));
    assert_eq!(given(hook, "{}").0, Value::Null);
    assert_eq!(board(port)["projects"]["cafe"]["name"], "cafe");

    let older = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = older.local_addr().unwrap().port();
    let asked = std::thread::spawn(move || {
        let (mut stream, _) = older.accept().unwrap();
        let mut asked = Vec::new();
        while !asked.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            stream.read_exact(&mut byte).unwrap();
            asked.push(byte[0]);
        }
        let refusal = r#"{"code":"no_role","message":"say which role this is"}"#;
        let reply = format!("HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{refusal}", refusal.len());
        stream.write_all(reply.as_bytes()).unwrap();
        asked
    });
    let mut mine = home.command(&shop, env!("CARGO_BIN_EXE_keelboard"), &["list-asks"]);
    let mine = mine.env("KEELBOARD_URL", format!("http://127.0.0.1:{port}"));
    let said = String::from_utf8(mine.output().unwrap().stderr).unwrap();
    assert!(said.contains("bring it up to date"), "{said}");
    let asked = String::from_utf8(asked.join().unwrap())
        .unwrap()
        .to_lowercase();
    assert!(asked.contains("authorization: role shop:shop"), "{asked}");
}

/// With a letter that no key has, the board and the folder have to come to the same key by themselves.
#[test]
fn a_board_named_after_a_folder_has_that_folders_asks_whatever_the_name() {
    let home = Home::new();
    let (cafe, port) = (home.folder("Кафе"), free_port());
    let port_is = format!("KEELBOARD_PORT={port}");
    home.well(&home.0, &["board", &port_is, "KEELBOARD_PROJECT_NAME=кафе"]);
    home.start(&cafe);
    push(&home, &cafe, "q1");
    let shown = board(port);
    assert_eq!(shown["asks"][0]["id"], "q1");
    assert_eq!(shown["projects"].as_object().unwrap().len(), 1, "{shown}");
}

#[test]
fn a_board_takes_no_name_that_would_put_open_asks_out_of_reach() {
    let home = Home::new();
    let (shop, port) = (home.folder("shop"), home.board());
    home.start(&shop);
    push(&home, &shop, "q1");
    let refused = home.refused(&shop, &["board", "KEELBOARD_PROJECT_NAME=shop"]);
    assert!(refused.contains("asks of that one"), "{refused}");
    assert!(is_there(port), "the board wasn't started again");
    assert_eq!(ids(&home, &shop, "list-asks"), ["q1"]);
    let withdraw = ["withdraw-ask", "q1", "--version", "1", "--reason", "moot"];
    home.well(&shop, &withdraw);
    // It has ended, and its agents can still read what became of it.
    home.refused(&shop, &["board", "KEELBOARD_PROJECT_NAME=shop"]);
    assert_eq!(ids(&home, &shop, "list-asks"), ["q1"]);
}

/// The owner is invited to change the path in there after a move, and a slip mustn't bring back what they left out.
#[test]
fn a_record_that_cannot_be_read_is_nobodys_project_and_nothing_goes_up() {
    let home = Home::new();
    let shop = home.folder("shop");
    home.board();
    home.well(&shop, &["disconnect"]);
    let place = home.place(&shop).unwrap();
    fs::write(place.join("project.json"), "{ \"project\": ").unwrap();
    let (said, _) = home.start(&shop);
    let said = said["systemMessage"].as_str().unwrap();
    assert!(said.contains("project.json can't be read"), "{said}");
    let asking = home.hook(&shop, "PreToolUse");
    let (_, err) = given(asking, &question("PreToolUse"));
    assert!(err.is_empty() || err.contains("can't be read"), "{err}");
    let refused = home.refused(&shop, &["join"]);
    assert!(refused.contains("can't be read"), "{refused}");
    let known = fs::read_dir(home.0.join(".keelboard")).unwrap();
    let mut known: Vec<_> = known.map(|entry| entry.unwrap().file_name()).collect();
    known.sort();
    assert_eq!(known, ["_board", "shop"]);
}

/// The server of the plugin, for a session that says itself which board it is for.
#[test]
fn a_session_that_names_a_board_reaches_it_from_any_folder_and_a_token_as_the_role_it_was_made_for()
{
    let home = Home::new();
    let port = free_port();
    let settings = [
        "board",
        &format!("KEELBOARD_PORT={port}"),
        "KEELBOARD_PROJECT_NAME=shop",
    ];
    home.well(&home.0, &settings);
    let (shop, cafe, fresh) = (
        home.folder("shop"),
        home.folder("cafe"),
        home.folder("fresh"),
    );
    for folder in [&shop, &cafe] {
        home.start(folder);
        push(&home, folder, "q1");
    }
    let token = home.0.join("token");
    fs::write(&token, home.well(&shop, &["role-token", "shop"])).unwrap();
    fs::set_permissions(&token, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    let url = format!("http://127.0.0.1:{port}");
    let mine = |folder: &Path, settings: &[(&str, &str)]| {
        let run = format!("{PLUGIN}/run.sh");
        let mut server = home.command(folder, "/bin/sh", &[&run, "mcp"]);
        server.env("CLAUDE_PROJECT_DIR", folder);
        server.env("CLAUDE_CODE_SESSION_ATTENDED", "0");
        server.envs(settings.iter().copied());
        let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "list_asks", "arguments": {} } });
        let said = send(server, &format!("{call}\n")).wait_with_output();
        String::from_utf8(said.unwrap().stdout).unwrap()
    };
    let has_q1 = |said: &str| said.contains(r#"\"id\":\"q1\""#);
    let with_token = [
        ("KEELBOARD_URL", &*url),
        ("KEELBOARD_TOKEN_FILE", token.to_str().unwrap()),
    ];
    for folder in [&cafe, &fresh, &home.0] {
        let said = mine(folder, &with_token);
        assert!(has_q1(&said), "{}: {said}", folder.display());
    }
    // It is in the board's own project, so there is nothing to write down: a job's home folder may be read-only.
    assert!(home.place(&fresh).is_none());
    // By its name alone a session is in the project of its folder, also if nobody is at it. Two of one name are two.
    let with_name = [("KEELBOARD_URL", &*url), ("KEELBOARD_ROLE_NAME", "shop")];
    let twin = home.folder("other/fresh");
    for folder in [&fresh, &twin] {
        let said = mine(folder, &with_name);
        assert!(said.contains(r#"\"asks\":[]"#), "{said}");
    }
    assert_eq!(
        (key(&home, &fresh), key(&home, &twin)),
        ("fresh".into(), "fresh-2".into())
    );
    // The home folder is no project that the name could be in.
    let said = mine(&home.0, &with_name);
    assert!(!said.contains(r#"\"asks\""#), "{said}");
}
