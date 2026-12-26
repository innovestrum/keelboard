//! A project and its board on this computer (ADR-0022): the real binary, mostly through the lines of the
//! plugin, in a home folder of its own. A project that isn't connected must notice nothing, and a board must
//! outlive the session that started it.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU16, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

#[path = "common/temp.rs"]
mod temp;
use temp::temp_dir;

const PLUGIN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/plugin");

/// The computer of one user, with the program where `get.sh` puts it.
struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        let home = Home(fs::canonicalize(temp_dir()).unwrap());
        fs::create_dir_all(home.0.join(".local/bin")).unwrap();
        let program = home.0.join(".local/bin/keelboard");
        symlink(env!("CARGO_BIN_EXE_keelboard"), program).unwrap();
        home
    }

    fn folder(&self, name: &str) -> PathBuf {
        let folder = self.0.join("work").join(name);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn command(&self, folder: &Path, program: &str, args: &[&str]) -> Command {
        let mut command = Command::new(program);
        command
            .args(args)
            .env_clear()
            .env("HOME", &self.0)
            .env("PATH", "/usr/bin:/bin")
            .current_dir(folder)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    fn keelboard(&self, folder: &Path, args: &[&str]) -> Output {
        let program = env!("CARGO_BIN_EXE_keelboard");
        self.command(folder, program, args).output().unwrap()
    }

    /// Connects `folder` with a board on a port that was free a moment ago.
    fn connect(&self, folder: &Path) -> u16 {
        let port = free_port();
        self.well(folder, &["connect", &format!("KEELBOARD_PORT={port}")]);
        port
    }

    fn well(&self, folder: &Path, args: &[&str]) -> String {
        let output = self.keelboard(folder, args);
        assert!(output.status.success(), "{args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    fn refused(&self, folder: &Path, args: &[&str]) -> String {
        let output = self.keelboard(folder, args);
        assert!(!output.status.success(), "{args:?}: {output:?}");
        String::from_utf8(output.stderr).unwrap()
    }

    /// The line of the plugin's hook on `event`, as Claude Code runs it for a session in `folder`.
    fn hook(&self, folder: &Path, event: &str) -> Command {
        let hooks = fs::read_to_string(format!("{PLUGIN}/hooks/hooks.json")).unwrap();
        let hooks: Value = serde_json::from_str(&hooks).unwrap();
        let line = hooks["hooks"][event][0]["hooks"][0]["command"].as_str();
        let mut shell = self.command(folder, "/bin/sh", &["-c", line.unwrap()]);
        shell
            .env("CLAUDE_PROJECT_DIR", folder)
            .env("CLAUDE_PLUGIN_ROOT", PLUGIN);
        shell
    }

    fn start(&self, folder: &Path) -> (Value, String) {
        given(self.hook(folder, "SessionStart"), "{}")
    }

    /// Where all about the board of `folder` is, if there is one.
    fn place(&self, folder: &Path) -> Option<PathBuf> {
        let known = fs::read_dir(self.0.join(".keelboard")).ok()?;
        let mut known = known.map(|entry| entry.unwrap().path());
        known.find(|dir| {
            let record = fs::read_to_string(dir.join("board.json")).unwrap();
            let record: Value = serde_json::from_str(&record).unwrap();
            record["project"] == *folder.to_str().unwrap()
        })
    }

    fn pid(&self, folder: &Path) -> String {
        let place = self.place(folder).unwrap();
        fs::read_to_string(place.join("data/board.pid")).unwrap()
    }

    fn log(&self, folder: &Path) -> String {
        fs::read_to_string(self.place(folder).unwrap().join("board.log")).unwrap()
    }

    fn asks(&self, folder: &Path) -> Vec<Value> {
        let mine: Value = serde_json::from_str(&self.well(folder, &["mine"])).unwrap();
        mine["asks"].as_array().unwrap().clone()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        for entry in fs::read_dir(self.0.join(".keelboard"))
            .into_iter()
            .flatten()
        {
            let record = fs::read(entry.unwrap().path().join("board.json"));
            let record: Value =
                serde_json::from_slice(&record.unwrap_or_default()).unwrap_or_default();
            if let Some(folder) = record["project"].as_str().filter(|f| Path::new(f).exists()) {
                self.keelboard(Path::new(folder), &["stop"]);
            }
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Below those that the system gives out by itself, and each one only once: the tests run beside each other.
/// It isn't bound to try it: a program that another test starts just then would hold a copy for a moment.
fn free_port() -> u16 {
    static NEXT: AtomicU16 = AtomicU16::new(0);
    let first = 20_000 + u16::try_from(std::process::id() % 8_000).unwrap();
    let mut ports = std::iter::repeat_with(|| first + NEXT.fetch_add(1, Ordering::SeqCst));
    let free = ports.find(|port| !is_there(*port));
    free.unwrap()
}

fn send(mut command: Command, input: &str) -> Child {
    let mut child = command.stdin(Stdio::piped()).spawn().unwrap();
    // One that needs no input may have ended.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    child
}

/// What a hook tells Claude Code, null for nothing, and what it writes into the debug log.
fn given(command: Command, input: &str) -> (Value, String) {
    let output = send(command, input).wait_with_output().unwrap();
    let err = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(0), "{err}");
    let said = match &*output.stdout {
        [] => Value::Null,
        said => serde_json::from_slice(said).unwrap(),
    };
    (said, err)
}

fn question(event: &str) -> String {
    let option = |label: &str| json!({ "label": label, "description": "" });
    let question = json!({
        "question": "Which colour?", "header": "Button", "multiSelect": false,
        "options": [option("Red"), option("Blue")],
    });
    json!({
        "session_id": "5e55", "cwd": "/work", "hook_event_name": event,
        "tool_name": "AskUserQuestion", "tool_input": { "questions": [question] },
    })
    .to_string()
}

fn is_there(port: u16) -> bool {
    std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()
}

#[test]
fn a_project_that_is_not_connected_gets_no_board_and_sends_nothing() {
    let home = Home::new();
    let (shop, other) = (home.folder("Garden Shop"), home.folder("Garden Shop 2"));
    home.connect(&shop);
    let before = home.well(&shop, &["mine"]);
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

    assert!(home.place(&other).is_none());
    assert_eq!(home.well(&shop, &["mine"]), before);
    let said = home.refused(&other, &["start"]);
    assert!(said.contains("isn't connected"), "{said}");
    // Without the program it is as quiet.
    fs::remove_file(home.0.join(".local/bin/keelboard")).unwrap();
    assert_eq!(home.start(&other).0, Value::Null);
    let (about, tools) = server(&other);
    assert_eq!(
        (&about["capabilities"], &about["protocolVersion"], tools),
        (&json!({}), &json!("2025-06-18"), 0)
    );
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

    for event in ["PreToolUse", "PermissionRequest", "Stop"] {
        let (said, err) = given(home.hook(&shop, event), &question(event));
        assert!(
            said.is_null() && err.contains("isn't running"),
            "{event}: {err}"
        );
    }
    let said = home.refused(&shop, &["mine"]);
    assert!(
        said.contains("not_running") || said.contains("isn't running"),
        "{said}"
    );
    // As a board leaves it that was killed.
    let left_over = home.place(&shop).unwrap().join("data/board.pid");
    fs::write(left_over, "1").unwrap();
    // Many at once, who don't get in each other's way.
    let looks = [(); 12].map(|()| {
        let mut look = home.command(&shop, env!("CARGO_BIN_EXE_keelboard"), &["mine"]);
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
        let said = home.well(&home.folder(folder), &["push", &format!("ask-{n}"), &ask]);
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
        none.contains("MEND  board: this project isn't connected"),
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
    home.well(&shop, &["push", "kept", "ask.json"]);
    let said = home.well(&shop, &["disconnect"]);
    assert!(said.contains(".keelboard/garden-shop"), "{said}");
    assert!(!is_there(port));
    assert_eq!(home.start(&shop).0, Value::Null);
    assert!(!is_there(port));

    home.well(&shop, &["connect"]);
    assert_eq!(home.asks(&shop)[0]["id"], "kept");
    home.well(&shop, &["stop"]);
    // The number of a board that was killed can be anybody's later.
    let mut other = Command::new("/bin/sleep").arg("60").spawn().unwrap();
    let left_over = home.place(&shop).unwrap().join("data/board.pid");
    fs::write(left_over, other.id().to_string()).unwrap();
    let said = home.well(&shop, &["stop"]);
    assert!(said.contains("wasn't running"), "{said}");
    assert!(other.try_wait().unwrap().is_none(), "it was ended");
    other.kill().unwrap();
    other.wait().unwrap();
}

#[test]
fn a_board_counts_only_once_it_has_its_port_and_a_number_that_is_left_over_is_nobodys() {
    let home = Home::new();
    let shop = home.folder("Garden Shop");
    let port = home.connect(&shop);
    home.well(&shop, &["stop"]);
    let data = home.place(&shop).unwrap().join("data");
    let mut other = Command::new("/bin/sleep").arg("60").spawn().unwrap();
    fs::write(data.join("board.pid"), other.id().to_string()).unwrap();
    // One that is at its backup, say, holds the data already.
    let starting = fs::File::open(&data).unwrap();
    starting.lock_shared().unwrap();
    let said = home.refused(&shop, &["stop"]);
    assert!(said.contains("starting or stopping"), "{said}");
    assert!(home.refused(&shop, &["mine"]).contains("isn't running"));
    drop(starting);
    assert!(home.well(&shop, &["stop"]).contains("wasn't running"));
    assert!(
        other.try_wait().unwrap().is_none(),
        "another program was ended"
    );
    other.kill().unwrap();
    other.wait().unwrap();

    // Somebody looks just when the board writes its own.
    let looking = fs::File::open(data.join("board.pid")).unwrap();
    looking.lock_shared().unwrap();
    let program = env!("CARGO_BIN_EXE_keelboard");
    let start = home.command(&shop, program, &["start"]).spawn().unwrap();
    while !is_there(port) {
        sleep(Duration::from_millis(1));
    }
    drop(looking);
    assert!(start.wait_with_output().unwrap().status.success());
    home.well(&shop, &["mine"]);
    home.well(&shop, &["stop"]);

    // Without a number nobody would find the board, so it says so and ends.
    fs::remove_file(data.join("board.pid")).unwrap();
    fs::create_dir(data.join("board.pid")).unwrap();
    let said = home.refused(&shop, &["start"]);
    assert!(said.contains("board.pid") && !is_there(port), "{said}");
    fs::remove_dir(data.join("board.pid")).unwrap();
}

/// Somebody has started it by hand.
#[test]
fn a_second_board_on_the_same_data_does_not_pass_for_the_first() {
    let home = Home::new();
    let shop = home.folder("Garden Shop");
    let port = home.connect(&shop);
    home.well(&shop, &["connect", "KEELBOARD_DRAIN_SECS=0"]);
    let (pid, other) = (home.pid(&shop), free_port());
    let second = || {
        let mut second = home.command(&shop, env!("CARGO_BIN_EXE_keelboard"), &[]);
        second.env(
            "KEELBOARD_DATA_DIR",
            home.place(&shop).unwrap().join("data"),
        );
        let mut second = second
            .env("KEELBOARD_PORT", other.to_string())
            .spawn()
            .unwrap();
        // It says this once it has looked whose number is there.
        let mut said = String::new();
        BufReader::new(second.stdout.as_mut().unwrap())
            .read_line(&mut said)
            .unwrap();
        assert!(said.contains("listening"), "{said}");
        second
    };
    let kill = |signal: &str, pid: &str| {
        let kill = Command::new("/bin/kill").args([signal, pid]).status();
        assert!(kill.unwrap().success());
    };
    let mut hand = second();
    assert_eq!(home.pid(&shop), pid);
    kill("-TERM", &hand.id().to_string());
    assert!(hand.wait().unwrap().success());
    home.well(&shop, &["mine"]);

    let mut hand = second();
    kill("-KILL", &pid);
    while is_there(port) {
        sleep(Duration::from_millis(10));
    }
    // The dead one's number is still there, and by now it can be anybody's.
    assert_eq!(home.pid(&shop), pid);
    assert!(home.refused(&shop, &["mine"]).contains("isn't running"));
    let said = home.refused(&shop, &["stop"]);
    assert!(
        said.contains("started by hand beside another one"),
        "{said}"
    );
    let said = home.refused(&shop, &["start"]);
    assert!(said.contains("started it by hand"), "{said}");
    kill("-TERM", &hand.id().to_string());
    assert!(hand.wait().unwrap().success());
    home.well(&shop, &["start"]);
    assert!(is_there(port) && home.pid(&shop) != pid);

    // Both are there: the project's own ends, and nobody is told that all is well.
    let mut hand = second();
    let said = home.refused(&shop, &["connect", "KEELBOARD_LANGUAGE=uk"]);
    assert!(said.contains("End that one too"), "{said}");
    assert!(!is_there(port) && is_there(other));
    kill("-TERM", &hand.id().to_string());
    assert!(hand.wait().unwrap().success());
    home.well(&shop, &["start"]);
    assert!(is_there(port));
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
        said.is_null() && err.contains("isn't connected"),
        "{said} {err}"
    );
    home.well(&shop, &["mine"]);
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
        &["push", "moved", "ask.json"],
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
    assert!(home.refused(&shop, &["start"]).contains("isn't connected"));
    assert!(is_there(old), "somebody else's board was stopped");
    home.well(&shop, &["connect"]);
    home.well(&shop, &["mine"]);

    let export = home.0.join("board.keelboard").display().to_string();
    // The board that the folder is connected with, without a variable.
    home.well(&docker, &["export", &export]);
    // This one had the old board until now.
    home.well(&new, &["connect", &url]);
    let port = format!("KEELBOARD_PORT={}", free_port());
    let missing = home.refused(&new, &["connect", &port, "--import", "/no/such/file"]);
    assert!(missing.contains("import"), "{missing}");
    assert!(
        home.well(&new, &["mine"]).contains("moved"),
        "it lost its board"
    );
    home.refused(&new, &["connect", &url, "--import", &export]);
    let said = home.well(&new, &["connect", &port, "--import", &export]);
    assert!(said.contains(&port["KEELBOARD_PORT=".len()..]), "{said}");
    assert_eq!(home.asks(&new)[0]["id"], "moved");
    let said = home.refused(&new, &["connect", "--import", &export]);
    assert!(said.contains("has a board already"), "{said}");
    assert_eq!(home.asks(&new).len(), 1);
}
