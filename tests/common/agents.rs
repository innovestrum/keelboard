//! A board served at a fixed address, and agents with token files that run the binary against it.

#![allow(dead_code)] // compiled into each test file that names it, and none of them needs all of it

use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use keelboard::http::{router, Board, HostPolicy};
use keelboard::{Access, AnswerIn, Api, Config, Door, Limits, Role, Store};
use serde_json::{json, Value};

use super::serving::{start_at, stop, Running};
use super::temp::temp_dir;

/// A board that can be stopped and started again at its address, and the agents `engineering` and `product`
/// with their token files. The commands run in `dir`.
pub struct Served {
    pub dir: PathBuf,
    pub addr: SocketAddr,
    running: Option<(Running, Board)>,
    pub max_push: u64,
    pub poll_wait: Duration,
}

impl Served {
    pub fn new() -> Self {
        Self::taking(Config::default().max_push)
    }

    pub fn taking(max_push: u64) -> Self {
        let dir = temp_dir();
        fs::create_dir_all(dir.join("board")).unwrap();
        let mut access = Access::open(&dir.join("board")).unwrap();
        for role in ["engineering", "product"] {
            let token = access.new_role_token(&Role::new(role).unwrap()).unwrap();
            keep(&dir.join(role), token.reveal());
        }
        let mut served = Served {
            dir,
            addr: "127.0.0.1:0".parse().unwrap(),
            running: None,
            max_push,
            poll_wait: Duration::from_millis(1200),
        };
        served.start();
        served
    }

    pub fn start(&mut self) {
        let data = self.dir.join("board");
        let board = Board::new(Store::open(data.join("board.db")).unwrap());
        let config = Config::default();
        let api = Api {
            door: Door::new(&data),
            poll_wait: self.poll_wait,
            max_push: self.max_push,
            ..Api::from(&config)
        };
        let app = router(board.clone(), HostPolicy::new(&[]), api);
        let server = start_at(self.addr, app, board.clone(), Limits::from(&config));
        self.addr = server.addr;
        self.running = Some((server, board));
    }

    pub fn stop(&mut self) {
        let (server, board) = self.running.take().unwrap();
        stop(server);
        board.take().unwrap().shutdown().unwrap();
    }

    pub fn command(&self, role: &str, args: &[&str]) -> Command {
        let mut command = keelboard(&self.dir, args);
        command
            .env("KEELBOARD_URL", format!("http://{}", self.addr))
            .env("KEELBOARD_TOKEN_FILE", self.dir.join(role));
        command
    }

    pub fn write(&self, name: &str, ask: &Value) {
        fs::write(self.dir.join(name), ask.to_string()).unwrap();
    }

    pub fn store<T: Send + 'static>(&self, f: impl FnOnce(&mut Store) -> T + Send + 'static) -> T {
        let rt = tokio::runtime::Builder::new_current_thread().build();
        let (_, board) = self.running.as_ref().unwrap();
        rt.unwrap().block_on(board.call_once(f)).unwrap()
    }

    pub fn answer(&self, id: &'static str, choice: &'static str, note: &'static str) {
        self.store(move |s| {
            let asked = s.ask(id).unwrap().unwrap();
            let given = AnswerIn {
                choice: Some(choice.into()),
                note: note.into(),
                for_created_at: asked.doc["createdAt"].as_str().unwrap().into(),
                ask_version: asked.version,
                ..AnswerIn::default()
            };
            s.answer_ask(id, given).unwrap();
        });
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        if let Some((server, _)) = self.running.take() {
            stop(server);
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// The binary with nothing but `args`, in `dir`.
pub fn keelboard(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_keelboard"));
    command
        .args(args)
        .env_clear()
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

/// Writes a token as `(umask 077 && … > file)` does.
pub fn keep(path: &Path, token: &str) {
    fs::write(path, format!("{token}\n")).unwrap();
    mode(path, 0o600);
}

pub fn mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

pub fn ask() -> Value {
    json!({
        "title": "Guest orders", "question": "Do we keep them?",
        "options": [{ "key": "a", "label": "Keep" }, { "key": "b", "label": "Remove" }],
    })
}

pub fn showing(files: Value) -> Value {
    let mut ask = ask();
    ask["files"] = files;
    ask
}
