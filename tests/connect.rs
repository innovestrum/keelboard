//! A project and its board on this computer (ADR-0022): the real binary, mostly through the lines of the
//! plugin, in a home folder of its own. A project that isn't connected must notice nothing, and a board must
//! outlive the session that started it.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

#[path = "common/computer.rs"]
mod computer;
#[path = "common/temp.rs"]
mod temp;
use computer::{free_port, given, is_there, question, send, Home, PLUGIN};

#[test]
fn a_project_that_was_left_out_gets_no_board_and_sends_nothing() {
    let home = Home::new();
    let (shop, other) = (home.folder("Garden Shop"), home.folder("Garden Shop 2"));
    home.connect(&shop);
    let before = home.well(&shop, &["list-asks"]);
    home.well(&other, &["disconnect"]);
    for event in [
        "SessionStart",
        "PreToolUse",
        "PermissionRequest",
        "PostToolUse",
        "Stop",
        "Interrupt",
    ] {
        let mut hook = home.hook(&other, event);
        // From the user's profile, and so there in every project.
        hook.env("KEELBOARD_ROLE_NAME", "engineering");
        let (said, _) = given(hook, &question(event));
        assert_eq!(said, Value::Null, "{event}");
        // A board that the session names counts no more than the owner's word.
        let mut hook = home.hook(&other, event);
        hook.env("KEELBOARD_URL", home.url(&shop));
        assert_eq!(given(hook, &question(event)).0, Value::Null, "{event}");
    }
    // Neither do its tools reach a board: there are none.
    let hello = json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {} } });
    let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
    let server = |folder: &Path| {
        let run = format!("{PLUGIN}/run.sh");
        let mut server = home.command(folder, "/bin/sh", &[&run, "mcp"]);
        server.env("CLAUDE_PROJECT_DIR", folder);
        let output = send(server, &format!("{hello}\n{list}\n")).wait_with_output();
        let said = String::from_utf8(output.unwrap().stdout).unwrap();
        let said: Vec<Value> = said
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        (
            said[0]["result"].clone(),
            said[1]["result"]["tools"].as_array().unwrap().len(),
        )
    };
    let (about, tools) = server(&other);
    assert_eq!((&about["capabilities"], tools), (&json!({}), 0));
    assert!(about["instructions"].is_null(), "{about}");
    let (about, tools) = server(&shop);
    assert!(about["instructions"].is_string() && tools > 5, "{about}");

    assert!(!home.0.join(".keelboard/_board").exists());
    assert_eq!(home.well(&shop, &["list-asks"]), before);
    let said = home.refused(&other, &["start"]);
    assert!(said.contains("left out of"), "{said}");
    // Without the program it is as quiet.
    fs::remove_file(home.0.join(".local/bin/keelboard")).unwrap();
    assert_eq!(home.start(&other).0, Value::Null);
    let (about, tools) = server(&other);
    assert_eq!(
        (&about["capabilities"], &about["protocolVersion"], tools),
        (&json!({}), &json!("2025-06-18"), 0)
    );
}

/// "Later" alone would have it try for ever: nothing else starts the board.
#[test]
fn a_tool_whose_board_is_off_says_how_to_start_it() {
    let home = Home::new();
    let shop = home.folder("Garden Shop");
    home.connect(&shop);
    home.well(&shop, &["stop"]);
    let run = format!("{PLUGIN}/run.sh");
    let mut server = home.command(&shop, "/bin/sh", &[&run, "mcp"]);
    server.env("CLAUDE_PROJECT_DIR", &shop);
    let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "list_asks", "arguments": {} } });
    let output = send(server, &format!("{call}\n")).wait_with_output();
    let said: Value = serde_json::from_slice(&output.unwrap().stdout).unwrap();
    let told = said["result"]["content"][0]["text"].as_str().unwrap();
    let told: Value = serde_json::from_str(told).unwrap();
    assert_eq!(told["code"], "not_running");
    let next = told["next"].as_str().unwrap();
    assert!(next.contains("run `keelboard start`") && next.contains("the same call again"));
    home.well(&shop, &["start"]);
    assert!(home.asks(&shop).is_empty());
}

#[test]
fn a_board_outlives_the_session_that_started_it_and_two_at_once_give_one() {
    let home = Home::new();
    let shop = home.folder("Garden Shop");
    let port = home.connect(&shop);
    home.well(&shop, &["stop"]);
    assert!(!is_there(port));

    let begun = home.log(&shop).matches("listening").count();
    let sessions = [(); 4].map(|()| {
        let mut session = home.hook(&shop, "SessionStart");
        session.env("ANTHROPIC_API_KEY", "a-secret-of-the-session");
        session.process_group(0);
        send(session, "{}")
    });
    let groups = sessions.map(|session| {
        let group = session.id();
        let output = session.wait_with_output().unwrap();
        assert!(
            output.status.success() && output.stdout.is_empty(),
            "{output:?}"
        );
        group
    });
    assert_eq!(home.log(&shop).matches("listening").count(), begun + 1);
    let pid = home.pid(&shop);
    // All that is left of the sessions ends hard.
    for signal in ["-HUP", "-KILL"] {
        for group in groups {
            let mut kill = Command::new("/bin/kill");
            let kill = kill
                .args([signal, "--", &format!("-{group}")])
                .stderr(Stdio::null());
            let _ = kill.status().unwrap();
        }
    }
    assert!(is_there(port));
    let process = Command::new("ps")
        .args(["eww", "-o", "command=", "-p", &pid])
        .output();
    let process = String::from_utf8_lossy(&process.unwrap().stdout).into_owned();
    assert!(
        process.contains("keelboard") && !process.contains("a-secret"),
        "{process}"
    );
    // The next session finds it.
    assert_eq!(home.start(&shop).0, Value::Null);
    assert_eq!(home.pid(&shop), pid);
}

#[test]
fn a_start_that_fails_is_said_and_holds_nothing_up() {
    let home = Home::new();
    let shop = home.folder("Garden Shop");
    let port = home.connect(&shop);
    home.well(&shop, &["stop"]);
    // Another program, or the board of another project, has the port by now.
    let other = TcpListener::bind(("127.0.0.1", port)).unwrap();
    other.set_nonblocking(true).unwrap();
    let started = Instant::now();
    let (said, _) = home.start(&shop);
    assert!(started.elapsed() < Duration::from_secs(5));
    let said = said["systemMessage"].as_str().unwrap();
    assert!(
        said.contains("didn't start") && said.contains("in use"),
        "{said}"
    );
    assert!(said.contains(&port.to_string()), "{said}");

    let (said, _) = given(home.hook(&shop, "PreToolUse"), &question("PreToolUse"));
    let said = said.to_string();
    assert!(
        said.contains("(Not on the board: it doesn't answer"),
        "{said}"
    );
    for event in ["PermissionRequest", "Stop"] {
        let (said, err) = given(home.hook(&shop, event), &question(event));
        assert!(
            said.is_null() && err.contains("isn't running"),
            "{event}: {err}"
        );
    }
    let said = home.refused(&shop, &["list-asks"]);
    assert!(
        said.contains("not_running") || said.contains("isn't running"),
        "{said}"
    );
    // As a board leaves it that was killed.
    let left_over = home.place(&shop).unwrap().join("data/board.pid");
    fs::write(left_over, format!("1 {port}")).unwrap();
    // Many at once, who don't get in each other's way.
    let looks = [(); 12].map(|()| {
        let mut look = home.command(&shop, env!("CARGO_BIN_EXE_keelboard"), &["list-asks"]);
        look.spawn().unwrap()
    });
    for look in looks {
        let said = look.wait_with_output().unwrap();
        assert!(
            String::from_utf8_lossy(&said.stdout).contains("not_running"),
            "{said:?}"
        );
    }
    assert!(
        other.accept().is_err(),
        "something was sent to another program"
    );
}

/// As after a restart of the computer: there is no address yet.
#[test]
fn a_dialog_waits_for_a_board_that_is_just_starting() {
    let home = Home::new();
    let shop = home.folder("Garden Shop");
    home.connect(&shop);
    home.well(&shop, &["stop"]);
    let mut asked: Value = serde_json::from_str(&question("PreToolUse")).unwrap();
    let (said, _) = given(home.hook(&shop, "PreToolUse"), &asked.to_string());
    assert!(said.to_string().contains("(Not on the board"), "{said}");
    asked["hook_event_name"] = "PermissionRequest".into();
    asked["tool_input"] = said["hookSpecificOutput"]["updatedInput"].clone();
    let waits = send(home.hook(&shop, "PermissionRequest"), &asked.to_string());
    sleep(Duration::from_secs(2));
    home.well(&shop, &["start"]);
    let started = Instant::now();
    while home.asks(&shop).is_empty() {
        assert!(started.elapsed() < Duration::from_secs(10), "it never came");
        sleep(Duration::from_millis(100));
    }
    given(home.hook(&shop, "Stop"), &question("Stop"));
    assert!(waits.wait_with_output().unwrap().stdout.is_empty());
    assert_eq!(home.asks(&shop)[0]["state"], "withdrawn");
}

#[test]
fn a_question_goes_to_the_board_of_its_project_from_a_subfolder_and_a_worktree_too() {
    let home = Home::new();
    let (shop, twin) = (home.folder("Shop"), home.folder("old/Shop"));
    let (port, other) = (home.connect(&shop), home.connect(&twin));
    let name = |folder: &Path| home.place(folder).unwrap().file_name().unwrap().to_owned();
    assert_eq!((name(&shop), name(&twin)), ("shop".into(), "shop-2".into()));
    let mode = fs::metadata(home.0.join(".keelboard"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o077, 0, "others can look in");

    fs::write(
        home.0.join("ask.json"),
        r#"{"title": "T", "question": "Q?"}"#,
    )
    .unwrap();
    let ask = home.0.join("ask.json").display().to_string();
    let inside = ["Shop/src/deep", "Shop/.claude/worktrees/calm-owl"];
    for (n, folder) in inside.into_iter().enumerate() {
        let said = home.well(
            &home.folder(folder),
            &["create-or-update-ask", &format!("ask-{n}"), &ask],
        );
        assert!(said.contains(&format!("127.0.0.1:{port}/")), "{said}");
        let event = "PreToolUse";
        let (said, err) = given(home.hook(&home.folder(folder), event), &question(event));
        let text = said["hookSpecificOutput"]["updatedInput"]["questions"][0]["question"].as_str();
        assert!(
            text.unwrap_or_default().contains(&format!(":{port})")),
            "{said} {err}"
        );
    }
    // Connecting again in one of them changes nothing.
    let pid = home.pid(&shop);
    let said = home.well(&home.folder(inside[1]), &["connect"]);
    assert!(
        said.contains(&format!("127.0.0.1:{port}")) && said.contains("role:    shop"),
        "{said}"
    );
    assert_eq!(home.pid(&shop), pid);
    assert_eq!((home.asks(&shop).len(), home.asks(&twin).len()), (2, 0));

    // A variable goes before the connection, and then nothing is started for it.
    let mut elsewhere = home.hook(&shop, "PreToolUse");
    elsewhere.env("KEELBOARD_URL", format!("http://127.0.0.1:{other}"));
    let (said, _) = given(elsewhere, &question("PreToolUse"));
    assert!(said.to_string().contains(&format!(":{other})")), "{said}");
}

#[test]
fn a_setting_that_the_board_does_not_start_with_leaves_it_as_it_was() {
    let home = Home::new();
    let shop = home.folder("Garden Shop");
    let port = home.connect(&shop);
    let (taken, free) = (TcpListener::bind("127.0.0.1:0").unwrap(), free_port());
    let outside = |port: u16| format!("KEELBOARD_OUTSIDE_PORT={port}");
    let said = home.refused(
        &shop,
        &["connect", &outside(taken.local_addr().unwrap().port())],
    );
    assert!(
        said.contains("in use") && said.contains("as it was before"),
        "{said}"
    );
    assert!(is_there(port) && home.asks(&shop).is_empty());

    home.well(&shop, &["connect", &outside(free), "KEELBOARD_LANGUAGE=uk"]);
    assert!(is_there(port) && is_there(free));
    home.well(&shop, &["connect", "KEELBOARD_OUTSIDE_PORT="]);
    assert!(is_there(port) && !is_there(free));

    for bad in [
        &["KEELBOARD_HOME_BIND=0.0.0.0"][..],
        &["KEELBOARD_LANGUAGE=xx"],
        &["LANGUAGE=uk"],
        &["shop"],
        &["--import"],
    ] {
        home.refused(&shop, &[&["connect"], bad].concat());
    }
    assert!(is_there(port));
    // Everything would be connected.
    let said = home.refused(&home.0, &["connect", &format!("KEELBOARD_PORT={free}")]);
    assert!(said.contains("can't be a project"), "{said}");
    // One that never started leaves nothing behind.
    let other = home.folder("Other");
    let port = format!("KEELBOARD_PORT={}", taken.local_addr().unwrap().port());
    home.refused(&other, &["connect", &port]);
    assert!(home.place(&other).is_none());
}

#[test]
fn doctor_looks_at_both_doors_of_a_connected_board() {
    let home = Home::new();
    let shop = home.folder("Garden Shop");
    let said = |output: Output| String::from_utf8(output.stdout).unwrap();
    let none = home.keelboard(&shop, &["doctor"]);
    assert!(!none.status.success());
    let none = said(none);
    assert!(
        none.contains("MEND  board: this project isn't on the board yet"),
        "{none}"
    );
    assert!(!none.contains("door"), "{none}");

    let (port, outside) = (home.connect(&shop), free_port());
    let well = home.well(&shop, &["doctor"]);
    // The PATH has no program, and the plugin finds it all the same.
    assert!(
        well.contains("ok    program: ") && well.contains("The plugin finds it"),
        "{well}"
    );
    assert!(
        well.contains("ok    door: closed") && !well.contains("outside"),
        "{well}"
    );
    home.well(
        &shop,
        &["connect", &format!("KEELBOARD_OUTSIDE_PORT={outside}")],
    );
    let well = home.well(&shop, &["doctor"]);
    assert!(
        well.contains(&format!(
            "ok    outside door: http://127.0.0.1:{outside} asks for a key"
        )),
        "{well}"
    );

    // Somebody has pointed the tunnel's port at the door without a key.
    let mut wrong = home.command(&shop, env!("CARGO_BIN_EXE_keelboard"), &["doctor"]);
    let wrong = wrong
        .env("KEELBOARD_OUTSIDE_PORT", port.to_string())
        .output()
        .unwrap();
    assert!(!wrong.status.success());
    assert!(said(wrong).contains("ASKS FOR NO KEY"));
    home.well(&shop, &["stop"]);
    let off = said(home.keelboard(&shop, &["doctor"]));
    assert!(
        off.contains("isn't running") && off.contains("keelboard start"),
        "{off}"
    );
}

#[test]
fn a_disconnected_project_keeps_its_asks_and_stop_ends_no_other_program() {
    let home = Home::new();
    let shop = home.folder("Garden Shop");
    let port = home.connect(&shop);
    fs::write(shop.join("ask.json"), r#"{"title": "T", "question": "Q?"}"#).unwrap();
    home.well(&shop, &["create-or-update-ask", "kept", "ask.json"]);
    let said = home.well(&shop, &["disconnect"]);
    assert!(said.contains("`keelboard connect` gives it"), "{said}");
    assert!(!is_there(port));
    assert_eq!(home.start(&shop).0, Value::Null);
    assert!(!is_there(port));

    home.well(&shop, &["connect"]);
    assert_eq!(home.asks(&shop)[0]["id"], "kept");
    home.well(&shop, &["stop"]);
    // The number of a board that was killed can be anybody's later.
    let mut other = Command::new("/bin/sleep").arg("60").spawn().unwrap();
    let left_over = home.place(&shop).unwrap().join("data/board.pid");
    fs::write(left_over, format!("{} {port}", other.id())).unwrap();
    let said = home.well(&shop, &["stop"]);
    assert!(said.contains("wasn't running"), "{said}");
    assert!(other.try_wait().unwrap().is_none(), "it was ended");
    other.kill().unwrap();
    other.wait().unwrap();
}

#[test]
fn a_board_counts_only_once_its_door_is_open() {
    let home = Home::new();
    let shop = home.folder("Garden Shop");
    let port = home.connect(&shop);
    home.well(&shop, &["stop"]);
    let file = home.place(&shop).unwrap().join("data/board.pid");
    // One that is at its backup, say.
    let starting = fs::File::create(&file).unwrap();
    starting.lock().unwrap();
    assert!(home
        .refused(&shop, &["list-asks"])
        .contains("isn't running"));
    let said = home.refused(&shop, &["stop"]);
    assert!(said.contains("still starting"), "{said}");
    // Nothing is wrong, so a session that opens now is told nothing, and starts no other one.
    assert_eq!(home.start(&shop).0, Value::Null);
    assert!(home.well(&shop, &["start"]).contains("still starting"));
    assert!(!is_there(port));
    // A board in a container on the same data is process 1 there.
    let mut container = &starting;
    write!(container, "1 {port}").unwrap();
    assert!(home.refused(&shop, &["stop"]).contains("runs elsewhere"));
    drop(starting);

    // Somebody looks just when the board takes it.
    let looking = fs::File::open(&file).unwrap();
    looking.lock_shared().unwrap();
    let program = env!("CARGO_BIN_EXE_keelboard");
    let start = home.command(&shop, program, &["start"]).spawn().unwrap();
    sleep(Duration::from_millis(60));
    drop(looking);
    assert!(start.wait_with_output().unwrap().status.success());
    home.well(&shop, &["list-asks"]);
    home.well(&shop, &["stop"]);

    // Without it nobody would find the board, so it says so and ends.
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    let said = home.refused(&shop, &["start"]);
    assert!(said.contains("board.pid") && !is_there(port), "{said}");
    fs::remove_dir(&file).unwrap();
}

/// Such as one that somebody starts by hand on the data of a project.
#[test]
fn there_is_one_board_on_the_same_data_and_no_other_port_passes_for_the_projects() {
    let home = Home::new();
    let shop = home.folder("Garden Shop");
    let port = home.connect(&shop);
    let other = free_port();
    let by_hand = || {
        let mut board = home.command(&shop, env!("CARGO_BIN_EXE_keelboard"), &[]);
        board.env(
            "KEELBOARD_DATA_DIR",
            home.place(&shop).unwrap().join("data"),
        );
        board
            .env("KEELBOARD_PORT", other.to_string())
            .spawn()
            .unwrap()
    };
    let refused = by_hand().wait_with_output().unwrap();
    let said = String::from_utf8(refused.stderr).unwrap();
    assert!(
        !refused.status.success() && said.contains("another board has the data"),
        "{said}"
    );
    assert!(is_there(port) && !is_there(other));
    home.well(&shop, &["list-asks"]);

    // One that was killed keeps nobody out.
    let killed = Command::new("/bin/kill")
        .args(["-KILL", &home.pid(&shop)])
        .status();
    assert!(killed.unwrap().success());
    while is_there(port) {
        sleep(Duration::from_millis(10));
    }
    assert!(home
        .refused(&shop, &["list-asks"])
        .contains("isn't running"));
    let mut hand = by_hand();
    let mut said = String::new();
    BufReader::new(hand.stdout.as_mut().unwrap())
        .read_line(&mut said)
        .unwrap();
    assert!(said.contains("listening"), "{said}");
    assert!(home
        .refused(&shop, &["list-asks"])
        .contains("isn't running"));
    let said = home.refused(&shop, &["start"]);
    assert!(said.contains(&format!("on port {other}")), "{said}");
    home.well(&shop, &["stop"]);
    assert!(hand.wait().unwrap().success());
    home.well(&shop, &["start"]);
    home.well(&shop, &["list-asks"]);
}

#[test]
fn a_disconnect_that_waits_for_a_change_keeps_it() {
    let home = Home::new();
    let shop = home.folder("Garden Shop");
    home.connect(&shop);
    let record = home.place(&shop).unwrap().join("board.json");
    let changing = fs::File::open(home.place(&shop).unwrap()).unwrap();
    changing.lock().unwrap();
    let disconnect = home
        .command(&shop, env!("CARGO_BIN_EXE_keelboard"), &["disconnect"])
        .spawn();
    sleep(Duration::from_millis(300));
    let mut new: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    assert!(new["off"].is_null(), "it didn't wait");
    new["settings"]["KEELBOARD_LANGUAGE"] = "uk".into();
    fs::write(&record, new.to_string()).unwrap();
    drop(changing);
    let done = disconnect.unwrap().wait_with_output().unwrap();
    assert!(done.status.success(), "{done:?}");
    let left: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    assert_eq!(
        (&left["off"], &left["settings"]["KEELBOARD_LANGUAGE"]),
        (&json!(true), &json!("uk"))
    );
}

#[test]
fn a_disconnected_folder_inside_a_connected_one_is_left_alone() {
    let home = Home::new();
    let (shop, api) = (home.folder("Shop"), home.folder("Shop/api"));
    // The inner one first: later it would belong to the outer one.
    home.connect(&api);
    home.connect(&shop);
    home.well(&api, &["disconnect"]);
    let (said, err) = given(home.hook(&api, "PreToolUse"), &question("PreToolUse"));
    assert!(
        said.is_null() && err.contains("has left it out"),
        "{said} {err}"
    );
    home.well(&shop, &["list-asks"]);
}

/// The way from Docker: `keelboard export` there, and this here.
#[test]
fn a_board_moves_in_with_its_asks_from_an_export_and_one_elsewhere_can_stay_there() {
    let home = Home::new();
    let (docker, shop, new) = (
        home.folder("Docker"),
        home.folder("Shop"),
        home.folder("New"),
    );
    let old = home.connect(&docker);
    fs::write(
        docker.join("ask.json"),
        r#"{"title": "T", "question": "Q?"}"#,
    )
    .unwrap();
    // The new role is named after the new folder.
    let mut push = home.command(
        &docker,
        env!("CARGO_BIN_EXE_keelboard"),
        &["create-or-update-ask", "moved", "ask.json"],
    );
    assert!(push
        .env("KEELBOARD_ROLE_NAME", "new")
        .status()
        .unwrap()
        .success());

    let url = format!("KEELBOARD_URL=http://127.0.0.1:{old}");
    let said = home.well(&shop, &["connect", &url]);
    assert!(
        said.contains(&format!(":{old}")) && !said.contains("data:"),
        "{said}"
    );
    assert_eq!(home.start(&shop).0, Value::Null);
    assert!(home.well(&shop, &["start"]).contains("runs elsewhere"));
    assert!(home.refused(&shop, &["stop"]).contains("runs elsewhere"));
    home.well(&shop, &["disconnect"]);
    assert!(home.refused(&shop, &["start"]).contains("left out of"));
    assert!(is_there(old), "somebody else's board was stopped");
    home.well(&shop, &["connect"]);
    home.well(&shop, &["list-asks"]);

    let export = home.0.join("board.keelboard").display().to_string();
    // The board that the folder is connected with, without a variable.
    home.well(&docker, &["export", &export]);
    // This one had the old board until now.
    home.well(&new, &["connect", &url]);
    let port = format!("KEELBOARD_PORT={}", free_port());
    let missing = home.refused(&new, &["connect", &port, "--import", "/no/such/file"]);
    assert!(missing.contains("import"), "{missing}");
    assert!(
        home.well(&new, &["list-asks"]).contains("moved"),
        "it lost its board"
    );
    home.refused(&new, &["connect", &url, "--import", &export]);
    let said = home.well(&new, &["connect", &port, "--import", &export]);
    assert!(said.contains(&port["KEELBOARD_PORT=".len()..]), "{said}");
    assert_eq!(home.asks(&new)[0]["id"], "moved");
    let said = home.refused(&new, &["connect", "--import", &export]);
    assert!(said.contains("a board already"), "{said}");
    assert_eq!(home.asks(&new).len(), 1);
}
