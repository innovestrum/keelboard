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
#[path = "common/temp.rs"]
mod temp;
use client::{open, reply, Reply};
use computer::{free_port, given, is_there, question, send, Home, PLUGIN};

const ASK: &str = r#"{"title": "T", "question": "Q?", "options": [{"key": "a", "label": "A"}]}"#;

/// Puts `id` up for `folder`, as an agent of that project does, and returns the reply.
fn push(home: &Home, folder: &Path, id: &str) -> Value {
    fs::write(folder.join("ask.json"), ASK).unwrap();
    serde_json::from_str(&home.well(folder, &["push", id, "ask.json"])).unwrap()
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
    assert_eq!(projects, ["garden-shop", "project"]);
    assert_eq!(shown["projects"]["garden-shop"]["name"], "Garden Shop");
    assert_eq!(shown["projects"]["project"]["name"], "Кафе");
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
    assert_eq!(ids(&home, &one, "inbox"), [""; 0]);
    assert_eq!(ids(&home, &two, "inbox"), ["q1"]);
    let refused = home.refused(&one, &["settle", "q1", "--answer", "1"]);
    assert!(
        refused.contains("not_answered") && !refused.contains("shop:"),
        "{refused}"
    );
    // Whole, as in the link that the owner has in front of them.
    let refused = home.refused(&one, &["settle", "shop-2:q1", "--answer", "1"]);
    assert!(refused.contains("an id has only"), "{refused}");
    home.well(&two, &["settle", "shop-2:q1", "--answer", "1"]);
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
    let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "mine", "arguments": {} } });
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
    assert_eq!(ids(&home, &shop, "mine"), ["deep", "src"]);
    assert_eq!(ids(&home, &parent, "mine"), ["work", "notes"]);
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
    let refused = home.refused(&home.0, &["mine"]);
    assert!(refused.contains("which role is this"), "{refused}");

    home.well(&shop, &["join"]);
    push(&home, &shop, "kept");
    home.well(&shop, &["disconnect"]);
    assert!(home
        .refused(&shop, &["mine"])
        .contains("which role is this"));
    let links = "KEELBOARD_REF_LINKS=pr=https://tracker.example/{}";
    let said = home.well(&shop, &["join", "KEELBOARD_PROJECT_NAME=My shop", links]);
    assert!(said.contains("name:    My shop"), "{said}");
    assert_eq!(ids(&home, &shop, "mine"), ["kept"]);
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
    assert_eq!(ids(&home, &shop, "mine"), ["own"], "it kept its board");
    home.well(&shop, &["join"]);
    assert!(!is_there(own));
    push(&home, &shop, "shared");
    assert_eq!(ids(&home, &shop, "mine"), ["shared"]);
    assert_eq!(board(port)["asks"][0]["id"], "shop:shared");
    home.well(&shop, &["connect"]);
    assert_eq!(ids(&home, &shop, "mine"), ["own"]);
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
        let mut push = home.command(&shop, program, &["push", id, "ask.json"]);
        assert!(push.env(role[0], role[1]).status().unwrap().success());
    }
    assert_eq!(answer(old, "ended"), 200);
    let export = home.0.join("before.keelboard");
    home.well(&shop, &["export", export.to_str().unwrap()]);
    let file = rusqlite::Connection::open(&export).unwrap();
    file.execute_batch("drop table projects; pragma user_version = 8;")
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
        let mut inbox = home.command(folder, program, &["inbox"]);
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
    let mut mine = home.command(&shop, env!("CARGO_BIN_EXE_keelboard"), &["mine"]);
    let mine = mine.env("KEELBOARD_URL", format!("http://127.0.0.1:{port}"));
    let said = String::from_utf8(mine.output().unwrap().stderr).unwrap();
    assert!(said.contains("bring it up to date"), "{said}");
    let asked = String::from_utf8(asked.join().unwrap())
        .unwrap()
        .to_lowercase();
    assert!(asked.contains("authorization: role shop:shop"), "{asked}");
}
