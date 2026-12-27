//! The computer of one user, with the plugin and the program in a home folder of its own.

#![allow(dead_code)] // compiled into each test file that names it, and none of them needs all of it

use std::fs;
use std::io::Write;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU16, Ordering};

use serde_json::{json, Value};

use super::temp::temp_dir;

pub const PLUGIN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/plugin");

/// The computer of one user, with the program where `get.sh` puts it.
pub struct Home(pub PathBuf);

impl Home {
    pub fn new() -> Self {
        let home = Home(fs::canonicalize(temp_dir()).unwrap());
        fs::create_dir_all(home.0.join(".local/bin")).unwrap();
        let program = home.0.join(".local/bin/keelboard");
        symlink(env!("CARGO_BIN_EXE_keelboard"), program).unwrap();
        home
    }

    pub fn folder(&self, name: &str) -> PathBuf {
        let folder = self.0.join("work").join(name);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    pub fn command(&self, folder: &Path, program: &str, args: &[&str]) -> Command {
        // What runs here replaces programs, moves data and starts boards: never in the home of whoever runs the tests.
        let theirs = std::env::var_os("HOME").map(fs::canonicalize);
        let ours = fs::canonicalize(&self.0).unwrap();
        let temporary = fs::canonicalize(std::env::temp_dir()).unwrap();
        assert!(ours.starts_with(temporary), "{ours:?}");
        assert!(!theirs.is_some_and(|home| home.is_ok_and(|home| home.starts_with(&ours))));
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

    pub fn keelboard(&self, folder: &Path, args: &[&str]) -> Output {
        let program = env!("CARGO_BIN_EXE_keelboard");
        self.command(folder, program, args).output().unwrap()
    }

    /// The one board, at a port that was free a moment ago. By itself it would take one that another test may want.
    pub fn board(&self) -> u16 {
        let port = free_port();
        self.well(&self.0, &["board", &format!("KEELBOARD_PORT={port}")]);
        port
    }

    /// Connects `folder` with a board on a port that was free a moment ago.
    pub fn connect(&self, folder: &Path) -> u16 {
        let port = free_port();
        self.well(folder, &["connect", &format!("KEELBOARD_PORT={port}")]);
        port
    }

    pub fn well(&self, folder: &Path, args: &[&str]) -> String {
        let output = self.keelboard(folder, args);
        assert!(output.status.success(), "{args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    pub fn refused(&self, folder: &Path, args: &[&str]) -> String {
        let output = self.keelboard(folder, args);
        assert!(!output.status.success(), "{args:?}: {output:?}");
        String::from_utf8(output.stderr).unwrap()
    }

    /// The line of the plugin's hook on `event`, as Claude Code runs it for a session in `folder`.
    pub fn hook(&self, folder: &Path, event: &str) -> Command {
        let hooks = fs::read_to_string(format!("{PLUGIN}/hooks/hooks.json")).unwrap();
        let hooks: Value = serde_json::from_str(&hooks).unwrap();
        let line = hooks["hooks"][event][0]["hooks"][0]["command"].as_str();
        let mut shell = self.command(folder, "/bin/sh", &["-c", line.unwrap()]);
        shell
            .env("CLAUDE_PROJECT_DIR", folder)
            .env("CLAUDE_PLUGIN_ROOT", PLUGIN);
        shell
    }

    pub fn start(&self, folder: &Path) -> (Value, String) {
        given(self.hook(folder, "SessionStart"), "{}")
    }

    /// Where all about the project in `folder` is, if anything is written down.
    pub fn place(&self, folder: &Path) -> Option<PathBuf> {
        let known = fs::read_dir(self.0.join(".keelboard")).ok()?;
        let mut known = known.map(|entry| entry.unwrap().path());
        known.find(|dir| {
            let of = |record: &str| {
                let record = fs::read(dir.join(record)).unwrap_or_default();
                let record: Value = serde_json::from_slice(&record).unwrap_or_default();
                record["project"] == *folder.to_str().unwrap()
            };
            of("board.json") || of("project.json")
        })
    }

    /// The address of the board that `folder` has for itself.
    pub fn url(&self, folder: &Path) -> String {
        let record = fs::read(self.place(folder).unwrap().join("board.json")).unwrap();
        let record: Value = serde_json::from_slice(&record).unwrap();
        let port = record["settings"]["KEELBOARD_PORT"].as_str();
        format!("http://127.0.0.1:{}", port.unwrap())
    }

    pub fn pid(&self, folder: &Path) -> String {
        let place = self.place(folder).unwrap();
        let said = fs::read_to_string(place.join("data/board.pid")).unwrap();
        said.split(' ').next().unwrap().to_owned()
    }

    pub fn log(&self, folder: &Path) -> String {
        fs::read_to_string(self.place(folder).unwrap().join("board.log")).unwrap()
    }

    pub fn asks(&self, folder: &Path) -> Vec<Value> {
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

/// Writes a program that a test starts. Another process does it: were the file open for writing in this one, a
/// process that another thread is just starting would hold it too, and Linux runs no program that is being written.
pub fn write_program(path: &Path, text: &str) {
    let mut shell = Command::new("/bin/sh")
        .args(["-c", r#"cat >"$1" && chmod 755 "$1""#, "sh"])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = shell.stdin.take().unwrap();
    input.write_all(text.as_bytes()).unwrap();
    drop(input);
    assert!(shell.wait().unwrap().success(), "{path:?}");
}

/// Below those that the system gives out by itself, and each one only once: the tests run beside each other.
/// It isn't bound to try it: a program that another test starts just then would hold a copy for a moment.
pub fn free_port() -> u16 {
    static NEXT: AtomicU16 = AtomicU16::new(0);
    let first = 20_000 + u16::try_from(std::process::id() % 8_000).unwrap();
    let mut ports = std::iter::repeat_with(|| first + NEXT.fetch_add(1, Ordering::SeqCst));
    let free = ports.find(|port| !is_there(*port));
    free.unwrap()
}

pub fn send(mut command: Command, input: &str) -> Child {
    let mut child = command.stdin(Stdio::piped()).spawn().unwrap();
    // One that needs no input may have ended.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    child
}

/// What a hook tells Claude Code, null for nothing, and what it writes into the debug log.
pub fn given(command: Command, input: &str) -> (Value, String) {
    let output = send(command, input).wait_with_output().unwrap();
    let err = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(0), "{err}");
    let said = match &*output.stdout {
        [] => Value::Null,
        said => serde_json::from_slice(said).unwrap(),
    };
    (said, err)
}

pub fn question(event: &str) -> String {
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

pub fn is_there(port: u16) -> bool {
    std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()
}
