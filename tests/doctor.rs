//! `keelboard doctor` (ADR-0022): the real binary, looking at a real board on this computer and from its
//! network. A door that is open to the network by mistake must be found.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::fs;
use std::io::{BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, UdpSocket};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::thread;

use keelboard::{Access, Role};

#[path = "common/doors.rs"]
mod doors;
use doors::{address, binary};
#[path = "common/temp.rs"]
mod temp;
use temp::temp_dir;

/// A project's folder, and a folder of programs with ours in it.
struct Computer {
    dir: PathBuf,
    boards: Vec<Child>,
}

impl Computer {
    fn new() -> Self {
        let dir = temp_dir();
        for folder in ["Garden Shop", "bin", "older"] {
            fs::create_dir_all(dir.join(folder)).unwrap();
        }
        symlink(
            env!("CARGO_BIN_EXE_keelboard"),
            dir.join("bin").join("keelboard"),
        )
        .unwrap();
        let older = dir.join("older").join("keelboard");
        fs::write(&older, "another").unwrap();
        fs::set_permissions(&older, fs::Permissions::from_mode(0o755)).unwrap();
        // Neither is a program, so a shell passes over them.
        fs::write(dir.join("Garden Shop").join("keelboard"), "notes").unwrap();
        fs::create_dir(dir.join("keelboard")).unwrap();
        let boards = Vec::new();
        Computer { dir, boards }
    }

    /// Its doors, as the log names them.
    fn board<const N: usize>(&mut self, settings: &[(&str, &str)]) -> [SocketAddr; N] {
        let mut command = binary(&self.dir.join("board"));
        let mut child = command.envs(settings.iter().copied()).spawn().unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let doors = [(); N].map(|()| address(&mut out));
        self.boards.push(child);
        doors
    }

    /// Whether all is well, and what it says.
    fn doctor(&self, settings: &[(&str, &str)]) -> (bool, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_keelboard"))
            .arg("doctor")
            .env_clear()
            .env("PATH", self.dir.join("bin"))
            .env("HOME", &self.dir)
            .envs(settings.iter().copied())
            .current_dir(self.dir.join("Garden Shop"))
            .output()
            .unwrap();
        assert!(output.stderr.is_empty(), "{output:?}");
        (
            output.status.success(),
            String::from_utf8(output.stdout).unwrap(),
        )
    }

    fn at(&self, port: u16) -> (bool, String) {
        self.doctor(&[("KEELBOARD_URL", &format!("http://127.0.0.1:{port}"))])
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        for board in &mut self.boards {
            let _ = board.kill();
            let _ = board.wait();
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Of this computer in its network. A runner without one can't show anything here.
fn network_address() -> String {
    let socket = UdpSocket::bind("0.0.0.0:0").unwrap();
    socket.connect("192.0.2.1:9").expect("a network");
    socket.local_addr().unwrap().ip().to_string()
}

fn line<'a>(said: &'a str, about: &str) -> &'a str {
    let mut lines = said.lines();
    let found = lines.find(|line| line[6..].starts_with(&format!("{about}: ")));
    found.unwrap_or_else(|| panic!("nothing about {about} in {said}"))
}

#[test]
fn a_good_set_up_is_said_to_be_one_and_nothing_is_changed() {
    let mut computer = Computer::new();
    let [home] = computer.board(&[]);
    let (is_well, said) = computer.at(home.port());
    assert!(is_well, "{said}");
    assert!(line(&said, "program").starts_with("ok "), "{said}");
    assert!(
        line(&said, "board").ends_with("ask as garden-shop, in the project garden-shop"),
        "{said}"
    );
    let door = line(&said, "door");
    assert!(door.starts_with("ok    door: closed"), "{said}");
    assert!(
        door.contains(&network_address()),
        "it doesn't say where it looked: {said}"
    );
    let named = [
        ("KEELBOARD_URL", &*format!("http://{home}")),
        ("KEELBOARD_ROLE_NAME", "engineering"),
    ];
    let (is_well, said) = computer.doctor(&named);
    assert!(is_well && said.contains("ask as engineering"), "{said}");
}

/// What `-p 8080:8080` does in Docker.
#[test]
fn a_home_door_that_is_open_to_the_network_is_found_and_it_says_how_to_close_it() {
    let mut computer = Computer::new();
    let [home] = computer.board(&[("KEELBOARD_HOME_BIND", "0.0.0.0")]);
    let (is_well, said) = computer.at(home.port());
    assert!(!is_well, "{said}");
    let door = line(&said, "door");
    assert!(
        door.starts_with("MEND  door: OPEN TO YOUR NETWORK"),
        "{said}"
    );
    assert!(door.contains(&network_address()), "{said}");
    let mend = format!("`-p 127.0.0.1:{}:8080`", home.port());
    assert!(said.contains(&mend), "{said}");
}

#[test]
fn an_outside_door_is_no_alarm_and_does_not_pass_for_the_home_door() {
    let mut computer = Computer::new();
    let settings = [
        ("KEELBOARD_OUTSIDE_PORT", "0"),
        ("KEELBOARD_BIND", "0.0.0.0"),
    ];
    let [home, outside] = computer.board(&settings);
    let mut access = Access::open(&computer.dir.join("board")).unwrap();
    let token = access
        .new_role_token(&Role::new("engineering").unwrap())
        .unwrap();
    let url = format!("http://127.0.0.1:{}", outside.port());
    let with_token = [
        ("KEELBOARD_URL", &*url),
        ("KEELBOARD_TOKEN", token.reveal()),
    ];
    let (is_well, said) = computer.doctor(&with_token);
    assert!(line(&said, "board").ends_with("come with a token"));
    assert!(!is_well && !said.contains("OPEN"), "{said}");
    assert!(line(&said, "door").contains("wasn't looked at"), "{said}");
    assert!(!said.contains("kbr_"), "{said}");
    // A name is no proof there.
    let (is_well, said) = computer.at(outside.port());
    assert!(
        !is_well && line(&said, "board").starts_with("MEND"),
        "{said}"
    );
    assert!(line(&said, "door").contains("wasn't looked at"), "{said}");
    // At home a token does no harm.
    let url = format!("http://127.0.0.1:{}", home.port());
    let at_home = [
        ("KEELBOARD_URL", &*url),
        ("KEELBOARD_TOKEN", token.reveal()),
    ];
    let (is_well, said) = computer.doctor(&at_home);
    assert!(is_well && said.contains("door: closed"), "{said}");
}

#[test]
fn what_is_missing_is_named_with_what_to_do() {
    let mut computer = Computer::new();
    // Answers everything, as many a web server does.
    let other = TcpListener::bind("0.0.0.0:0").unwrap();
    let port = other.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in other.incoming() {
            let mut stream = stream.unwrap();
            let _ = stream.read(&mut [0; 4096]);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\n\r\n{\"ok\":true}");
        }
    });
    let (is_well, said) = computer.at(port);
    assert!(!is_well && said.contains("is no keelboard"), "{said}");
    assert!(!said.contains("door: "), "{said}");
    assert!(!said.contains("docker start"), "{said}");

    let free = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = free.local_addr().unwrap().port();
    drop(free);
    let (is_well, said) = computer.at(port);
    assert!(
        !is_well && said.contains("docker start keelboard"),
        "{said}"
    );

    let [home] = computer.board(&[]);
    let url = format!("http://{home}");
    let on = |folder: Option<&Path>| {
        let path = folder.map_or(String::new(), |folder| folder.display().to_string());
        computer.doctor(&[("KEELBOARD_URL", &url), ("PATH", &path)])
    };
    let (is_well, said) = on(None);
    assert!(!is_well && said.contains("isn't on the PATH"), "{said}");
    assert!(
        said.contains("into ~/.local/bin, where the plugin looks too"),
        "{said}"
    );
    // The folders with a text and with a folder of that name.
    for folder in ["Garden Shop", ""] {
        let (_, said) = on(Some(&computer.dir.join(folder)));
        assert!(said.contains("isn't on the PATH"), "{said}");
    }
    let (is_well, said) = on(Some(&computer.dir.join("older")));
    assert!(!is_well && said.contains("`keelboard` starts"), "{said}");

    let (is_well, said) =
        computer.doctor(&[("KEELBOARD_URL", &url), ("KEELBOARD_ROLE_NAME", "Owner!")]);
    assert!(!is_well && said.contains("no name of a role"), "{said}");
    // In the container every door is open to all: that says nothing about the computer.
    let (is_well, said) = computer.doctor(&[("KEELBOARD_HOME_BIND", "0.0.0.0")]);
    assert!(
        !is_well && said.contains("the inside of a container"),
        "{said}"
    );
}

/// A board goes on with the program that it was started with.
#[test]
fn a_board_of_another_version_is_named() {
    let computer = Computer::new();
    let board = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = board.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in board.incoming() {
            let mut stream = stream.unwrap();
            let mut request = [0; 4096];
            let length = stream.read(&mut request).unwrap_or_default();
            let (status, body) = match request[..length].starts_with(b"GET /api/agent/mine ") {
                true => ("200 OK", r#"{"asks":[]}"#),
                false => (
                    "404 Not Found",
                    r#"{"code":"unknown_call","message":"this board, keelboard 0.0.9, has no such call"}"#,
                ),
            };
            let length = body.len();
            let head = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {length}\r\n\r\n");
            let _ = stream.write_all((head + body).as_bytes());
        }
    });
    let (is_well, said) = computer.at(port);
    assert!(!is_well, "{said}");
    assert!(
        line(&said, "board").contains("it runs keelboard 0.0.9, and this program is"),
        "{said}"
    );
}
