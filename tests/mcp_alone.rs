//! `keelboard mcp` in a client that nothing prepares a board for (#367, ADR-0016): the first call does it, and
//! nothing before that. The real binary, each time in a home folder of its own.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

use serde_json::{json, Value};

#[path = "common/client.rs"]
mod client;
#[path = "common/computer.rs"]
mod computer;
#[path = "common/temp.rs"]
mod temp;
use client::{open, reply};
use computer::{free_port, is_there, Home, PLUGIN};

/// The server, as any client starts it.
struct Server {
    child: Child,
    output: BufReader<ChildStdout>,
}

impl Server {
    fn in_folder(home: &Home, folder: &Path) -> Self {
        Self::with(home, folder, &[])
    }

    fn with(home: &Home, folder: &Path, settings: &[(&str, &str)]) -> Self {
        let mut command = home.command(folder, env!("CARGO_BIN_EXE_keelboard"), &["mcp"]);
        command.envs(settings.iter().copied());
        Self::start(command)
    }

    fn start(mut command: Command) -> Self {
        let mut child = command.stdin(Stdio::piped()).spawn().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Server { child, output }
    }

    fn send(&mut self, method: &str, params: &Value) {
        let message = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        writeln!(self.child.stdin.as_mut().unwrap(), "{message}").unwrap();
    }

    /// The next line of standard output, which has to be a message.
    fn result(&mut self) -> Value {
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        let message: Value = serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}"));
        message["result"].clone()
    }

    fn begin(&mut self, tool: &str, arguments: Value) {
        self.send(
            "tools/call",
            &json!({ "name": tool, "arguments": arguments }),
        );
    }

    fn told(&mut self) -> Value {
        let result = self.result();
        serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap()
    }

    fn call(&mut self, tool: &str, arguments: Value) -> Value {
        self.begin(tool, arguments);
        self.told()
    }

    fn push(&mut self, id: &str) -> Value {
        self.call("create_or_update_ask", ask(id))
    }

    fn list(&mut self) -> Value {
        self.call("list_asks", json!({}))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}

fn ask(id: &str) -> Value {
    let options = json!([{ "key": "a", "label": "A" }]);
    json!({ "id": id, "ask": { "title": "T", "question": "Q?", "options": options } })
}

/// The port in the link to an ask, and what the page there shows.
fn page(told: &Value) -> (u16, Value) {
    let link = told["page"].as_str().unwrap_or_else(|| panic!("{told}"));
    let port = link.strip_prefix("http://127.0.0.1:").unwrap();
    let port: u16 = port.split('/').next().unwrap().parse().unwrap();
    let (status, _, shown) = reply(open(([127, 0, 0, 1], port).into(), "GET /api/board", &[]));
    assert_eq!(status, 200);
    (port, shown)
}

fn has_nothing(home: &Home) -> bool {
    !home.0.join(".keelboard").exists()
}

fn starts(home: &Home) -> usize {
    let log = fs::read_to_string(home.0.join(".keelboard/_board/board.log"));
    log.unwrap_or_default().matches("listening").count()
}

fn chmod(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// The only test here that lets the board choose its port.
#[test]
fn the_first_call_starts_one_board_for_all_and_nothing_before_it_does() {
    let home = Home::new();
    let shop = home.folder("Garden Shop");
    // A temporary folder counts as one only for a home that isn't in it too, and here every home is in another one.
    let temporary = format!("/var/tmp/keelboard-test-{}", std::process::id());
    let temporary = Path::new(&temporary);
    fs::create_dir_all(temporary).unwrap();
    let folders = [&shop, Path::new("/"), &home.0, Path::new("/"), temporary];
    let mut servers = folders.map(|at| Server::in_folder(&home, at));
    for server in &mut servers {
        let hello = json!({ "protocolVersion": "2025-11-25", "capabilities": {} });
        server.send("initialize", &hello);
        assert!(server.result()["instructions"].is_string());
        server.send("tools/list", &json!({}));
        assert_eq!(server.result()["tools"].as_array().unwrap().len(), 8);
        // No call either: one with a mistake in it, and one that needs no board.
        assert_eq!(server.call("settle_answer", json!({}))["code"], "usage");
        server.begin("manage_templates", json!({ "action": "guide" }));
        assert_ne!(server.result()["isError"], true);
    }
    assert!(has_nothing(&home));

    // All at the same moment.
    for (n, server) in servers.iter_mut().enumerate() {
        server.begin("create_or_update_ask", ask(&format!("q{n}")));
    }
    let told = servers.each_mut().map(Server::told);
    let (port, shown) = page(&told[0]);
    for told in &told {
        assert_eq!(page(told).0, port);
    }
    assert_eq!(starts(&home), 1);
    let asks = shown["asks"].as_array().unwrap().iter();
    let mut ids: Vec<_> = asks.map(|ask| ask["id"].as_str().unwrap()).collect();
    ids.sort_unstable();
    let expected = [
        "garden-shop:q0",
        "other-apps:q1",
        "other-apps:q2",
        "other-apps:q3",
        "other-apps:q4",
    ];
    assert_eq!(ids, expected);
    assert_eq!(shown["projects"]["garden-shop"]["name"], "Garden Shop");
    assert_eq!(shown["projects"]["other-apps"]["name"], "Other apps");
    assert_eq!(fs::read_dir(&shop).unwrap().count(), 0);
    fs::remove_dir(temporary).unwrap();

    // It outlives them, and one that comes later finds its asks and starts nothing.
    drop(servers);
    let mine = Server::in_folder(&home, Path::new("/")).list();
    assert_eq!(mine["asks"].as_array().unwrap().len(), 4, "{mine}");
    assert_eq!(starts(&home), 1);
}

#[test]
fn a_board_that_is_off_is_started_once_and_one_that_somebody_else_starts_is_waited_for() {
    let home = Home::new();
    let shop = home.folder("shop");
    home.board();
    home.well(&shop, &["join"]);
    home.well(&shop, &["stop"]);
    let before = starts(&home);
    let mut servers = [(); 4].map(|()| Server::in_folder(&home, &shop));
    for server in &mut servers {
        server.begin("list_asks", json!({}));
    }
    for told in servers.each_mut().map(Server::told) {
        assert_eq!(told, json!({ "asks": [] }));
    }
    assert_eq!(starts(&home), before + 1);

    // Somebody else has their hand on it, as at a start, a change of the settings or an upgrade.
    home.well(&shop, &["stop"]);
    let place = home.0.join(".keelboard/_board");
    let held = fs::File::open(&place).unwrap();
    held.lock().unwrap();
    servers[0].begin("list_asks", json!({}));
    sleep(Duration::from_secs(1));
    drop(held);
    assert_eq!(servers[0].told(), json!({ "asks": [] }));

    // One that is long at its backup, say.
    home.well(&shop, &["stop"]);
    let starting = fs::File::create(place.join("data/board.pid")).unwrap();
    starting.lock().unwrap();
    let told = servers[0].list();
    assert_eq!(told["code"], "not_running");
    assert_eq!(told["next"], "the same call again, later", "{told}");
    drop(starting);
    assert_eq!(servers[0].list(), json!({ "asks": [] }));

    // The same for a project with a board of its own.
    let own = home.folder("own");
    let port = home.connect(&own);
    home.well(&own, &["stop"]);
    assert_eq!(page(&Server::in_folder(&home, &own).push("q")).0, port);
}

#[test]
fn a_board_that_does_not_start_is_said_and_the_next_call_tries_again() {
    let home = Home::new();
    let port = home.board();
    home.well(&home.0, &["stop"]);
    let other = TcpListener::bind(("127.0.0.1", port)).unwrap();
    other.set_nonblocking(true).unwrap();
    let mut server = Server::in_folder(&home, &home.folder("shop"));
    let told = server.push("q");
    assert_eq!(told["code"], "not_running");
    let message = told["message"].as_str().unwrap();
    assert!(message.contains("didn't start"), "{message}");
    assert!(message.contains(&port.to_string()), "{message}");
    assert!(told["next"].as_str().unwrap().contains("a person"));
    assert!(other.accept().is_err(), "something was sent there");
    drop(other);
    assert_eq!(page(&server.push("q")).0, port);
}

#[test]
fn a_home_that_cannot_be_written_is_said_and_is_no_obstacle_once_all_is_there() {
    let home = Home::new();
    let shop = home.folder("shop");
    for folder in [&shop, Path::new("/")] {
        let mut server = Server::in_folder(&home, folder);
        chmod(&home.0, 0o500);
        let told = server.push("q");
        chmod(&home.0, 0o700);
        assert_eq!(told["code"], "bad_setting", "{told}");
        let message = told["message"].as_str().unwrap();
        assert!(message.contains("can't be written down"), "{message}");
        assert!(message.contains(".keelboard"), "{message}");
    }
    assert!(has_nothing(&home));
    home.board();
    Server::in_folder(&home, &shop).push("q");
    let places = [".keelboard", ".keelboard/_board", ".keelboard/shop"];
    let places = places.map(|place| home.0.join(place));
    places.iter().for_each(|place| chmod(place, 0o500));
    let mine = Server::in_folder(&home, &shop).list();
    places.iter().for_each(|place| chmod(place, 0o700));
    assert_eq!(mine["asks"][0]["id"], "q", "{mine}");
}

#[test]
fn a_project_that_was_left_out_stays_out() {
    let home = Home::new();
    let (shop, port) = (home.folder("shop"), home.board());
    Server::in_folder(&home, Path::new("/")).push("q");
    let shared = home.0.join(".keelboard/Other apps");
    home.well(&shop, &["disconnect"]);
    home.well(&shared, &["disconnect"]);
    home.well(&home.0, &["stop"]);
    // The name can be from the user's profile, and so there in every project.
    let name = ("KEELBOARD_ROLE_NAME", "engineering");
    let of_shop = Server::with(&home, &shop, &[name]);
    let others = [&shop, Path::new("/"), &home.0].map(|at| Server::in_folder(&home, at));
    for mut server in others.into_iter().chain([of_shop]) {
        // It has another role than the name: without the owner's word it would end here, and never at a board.
        let mut asked = ask("q");
        asked["role"] = "product".into();
        let told = server.call("create_or_update_ask", asked);
        assert_eq!(told["code"], "not_connected", "{told}");
        assert!(told["message"].as_str().unwrap().contains("left it out"));
        assert!(told["next"].as_str().unwrap().contains("a person"));
    }
    assert!(!is_there(port));
    // Until the owner brings it back, with what it had.
    home.well(&shared, &["join"]);
    let mine = Server::in_folder(&home, Path::new("/")).list();
    assert_eq!(mine["asks"][0]["id"], "q", "{mine}");
}

/// Nobody may listen where a name or a token alone leads, so those calls are ones that end before they are sent.
#[test]
fn an_address_a_token_and_a_name_count_as_before() {
    let (there, home) = (Home::new(), Home::new());
    let shop = home.folder("shop");
    let url = format!("http://127.0.0.1:{}", there.board());
    let nowhere = format!("http://127.0.0.1:{}", free_port());
    let told = |settings: &[(&str, &str)], arguments: Value| {
        let told = Server::with(&home, &shop, settings).call("read_answers", arguments);
        assert!(has_nothing(&home), "{settings:?}: {told}");
        told
    };
    let (address, name) = ("KEELBOARD_URL", ("KEELBOARD_ROLE_NAME", "engineering"));
    let reached = told(&[(address, &url), name], json!({}));
    assert_eq!(reached["asks"], json!([]), "{reached}");
    let away = told(&[(address, &nowhere), name], json!({}));
    assert_eq!(away["code"], "unreachable");
    assert_eq!(told(&[(address, &url)], json!({}))["code"], "bad_token");
    let bad = told(&[("KEELBOARD_TOKEN", "kbr_short")], json!({}));
    assert_eq!(bad["code"], "bad_token");
    let other = told(&[name], json!({ "role": "product" }));
    assert_eq!(other["code"], "bad_ask");

    // In a project that is on the board, it is there under this name.
    let port = home.board();
    home.well(&shop, &["join"]);
    home.well(&shop, &["stop"]);
    let (at, shown) = page(&Server::with(&home, &shop, &[name]).push("q"));
    assert_eq!((at, &shown["asks"][0]["role"]), (port, &json!(name.1)));
}

/// There the hook has done it, or had a reason not to.
#[test]
fn the_plugins_server_starts_and_writes_nothing_by_itself() {
    let home = Home::new();
    let (shop, port) = (home.folder("shop"), home.board());
    home.well(&home.0, &["stop"]);
    let server = |project: &str| {
        let run = format!("{PLUGIN}/run.sh");
        let mut server = home.command(&shop, "/bin/sh", &[&run, "mcp"]);
        server.env("CLAUDE_PROJECT_DIR", project);
        Server::start(server)
    };
    // A client in which that variable is empty.
    assert_eq!(server("").push("q")["code"], "bad_token");
    assert!(home.place(&shop).is_none());
    let told = server(shop.to_str().unwrap()).push("q");
    assert_eq!(told["code"], "not_running");
    assert!(told["next"].as_str().unwrap().contains("keelboard start"));
    assert!(!is_there(port));
}
