//! The binary serving a data dir, at both doors.

#![allow(dead_code)] // compiled into each test file that names it, and none of them needs all of it

use std::io::{BufRead, BufReader, Read};
use std::net::SocketAddr;
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};

pub struct Process {
    pub child: Child,
    pub home: SocketAddr,
    pub outside: SocketAddr,
    out: BufReader<ChildStdout>,
}

impl Process {
    pub fn start(data_dir: &Path) -> Self {
        let mut child = binary(data_dir)
            .env("KEELBOARD_OUTSIDE_PORT", "0")
            .spawn()
            .unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let [home, outside] = [(); 2].map(|()| address(&mut out));
        Process {
            child,
            home,
            outside,
            out,
        }
    }

    /// Kills it and returns everything it wrote.
    pub fn kill(mut self) -> String {
        self.child.kill().unwrap();
        self.rest()
    }

    /// What it writes until it ends.
    pub fn rest(&mut self) -> String {
        let mut log = String::new();
        self.out.read_to_string(&mut log).unwrap();
        let mut errors = self.child.stderr.take().unwrap();
        errors.read_to_string(&mut log).unwrap();
        self.child.wait().unwrap();
        log
    }
}

/// The one that the next line of the log names.
pub fn address(out: &mut impl BufRead) -> SocketAddr {
    let mut line = String::new();
    out.read_line(&mut line).unwrap();
    let after = line.split(" on ").nth(1);
    let addr = after.and_then(|a| a.split_whitespace().next());
    let addr = addr.unwrap_or_else(|| panic!("no address in {line:?}"));
    addr.parse().unwrap()
}

pub fn binary(data_dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_keelboard"));
    cmd.env_clear()
        .env("KEELBOARD_DATA_DIR", data_dir)
        .env("KEELBOARD_PORT", "0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}
