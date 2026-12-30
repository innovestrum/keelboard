//! `keelboard upgrade` (ADR-0027) on a computer of its own: each step fails, and the run is killed at each. Whatever
//! happens, the board has all that was on it, and the program in its place opens it.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::fs;
use std::io::{Read, Write};
use std::net::SocketAddr;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output};
use std::thread::{scope, sleep};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

#[path = "common/client.rs"]
mod client;
#[allow(dead_code)] // the other old boards
#[path = "common/mod.rs"]
mod common;
#[path = "common/computer.rs"]
mod computer;
#[path = "common/temp.rs"]
mod temp;
use client::{open, reply};
use computer::{is_there, write_program, Home};

const WAIT: Duration = Duration::from_secs(20);
/// Of `user_version` in the header of a database.
const SCHEMA_AT: u64 = 60;
const PICTURE: &str = "the bytes of a file";

/// What a program does as the board, before it is keelboard. On the copy of the data it is keelboard at once.
const WELL: &str = "";
const FAILS: &str = "echo 'keelboard: this one never starts' >&2; exit 1";
/// As a newer one would that has migrated the data and then can't go on. The number is in the header of the file.
const MIGRATES_AND_FAILS: &str = r#"printf '\000\000\000\143' |
    dd of="$KEELBOARD_DATA_DIR/board.db" bs=1 seek=60 conv=notrunc 2>/dev/null
echo 'keelboard: it was migrated, and no more' >&2; exit 1"#;

/// The computer of somebody whose board is in use: an answered ask, an open one with a file, and an agent's key.
struct User {
    home: Home,
    shop: PathBuf,
    port: u16,
    token: String,
}

/// All that must never be lost.
#[derive(Debug, PartialEq)]
struct Board {
    asks: Value,
    file: String,
    roles: String,
    is_token_good: bool,
}

impl User {
    fn new() -> Self {
        let home = Home::new();
        let shop = home.folder("Garden Shop");
        fs::remove_file(home.0.join(".local/bin/keelboard")).unwrap();
        let mut user = User {
            port: home.board(),
            home,
            shop,
            token: String::new(),
        };
        user.program(".local/bin/keelboard", "old", WELL);
        user.keelboard(&["stop"]);
        user.start();
        user.home.start(&user.shop);
        user.push("answered", &json!({}));
        fs::write(user.shop.join("picture.txt"), PICTURE).unwrap();
        let files = json!({ "files": [{ "name": "Picture", "path": "picture.txt" }] });
        user.push("open", &files);
        assert_eq!(user.answer("answered"), 200);
        let token = user.home.well(&user.home.0, &["role-token", "engineering"]);
        user.token = token.trim().into();
        user
    }

    /// A program that writes down each call as `<name> <arguments>`, and does `first` as the board.
    fn program(&self, path: &str, name: &str, first: &str) -> PathBuf {
        let path = self.home.0.join(path);
        let real = env!("CARGO_BIN_EXE_keelboard");
        let text = format!(
            r#"#!/bin/sh
case "$#$KEELBOARD_DATA_DIR" in
0*/.trial/*) echo "{name} tries" >>"$HOME/ran"; echo $$ >"$HOME/tries" ;;
*) echo "{name} $*" >>"$HOME/ran" ;;
esac
case "$#$KEELBOARD_DATA_DIR" in
0*/.trial/*) ;;
0*) {first}
;;
esac
exec '{real}' "$@"
"#
        );
        write_program(&path, &text);
        path
    }

    fn installed(&self) -> PathBuf {
        self.home.0.join(".local/bin/keelboard")
    }

    /// With the program in its place, as the user does it.
    fn keelboard(&self, args: &[&str]) -> Output {
        let program = self.installed();
        let mut command = self
            .home
            .command(&self.home.0, program.to_str().unwrap(), args);
        command.output().unwrap()
    }

    fn start(&self) {
        let output = self.keelboard(&["start"]);
        assert!(output.status.success(), "{output:?}");
    }

    /// `step` as in `at` of src/project/upgrade.rs, or empty.
    fn upgrade(&self, new: &Path, step: &str) -> Command {
        let program = env!("CARGO_BIN_EXE_keelboard");
        let args = ["upgrade", new.to_str().unwrap()];
        let mut command = self.home.command(&self.home.0, program, &args);
        command.env("KEELBOARD_TEST_UPGRADE", step);
        command
    }

    fn ran(&self) -> String {
        fs::read_to_string(self.home.0.join("ran")).unwrap()
    }

    /// Which program was the last to be started as the board, or to start one.
    fn runs(&self) -> String {
        let ran = self.ran();
        let starts = |line: &&str| {
            let what = line.split_once(' ').unwrap().1;
            ["", "start", "hook start-board"].contains(&what)
        };
        let last = ran.lines().rfind(starts).unwrap();
        last.split(' ').next().unwrap().to_owned()
    }

    fn at(&self) -> SocketAddr {
        ([127, 0, 0, 1], self.port).into()
    }

    fn push(&self, id: &str, more: &Value) {
        let mut ask =
            json!({ "title": "T", "question": "Q?", "options": [{ "key": "a", "label": "A" }] });
        let more = more.as_object().unwrap().clone();
        ask.as_object_mut().unwrap().extend(more);
        let file = format!("{id}.json");
        fs::write(self.shop.join(&file), ask.to_string()).unwrap();
        self.home
            .well(&self.shop, &["create-or-update-ask", id, &file]);
    }

    fn shown(&self) -> Value {
        let (status, _, shown) = reply(open(self.at(), "GET /api/board", &[]));
        assert_eq!(status, 200);
        shown["asks"].clone()
    }

    fn answer(&self, id: &str) -> u16 {
        let id = format!("garden-shop:{id}");
        let shown = self.shown();
        let mut asks = shown.as_array().unwrap().iter();
        let ask = asks.find(|ask| ask["id"] == *id).unwrap();
        let answer =
            json!({ "choice": "a", "for": ask["createdAt"], "askVersion": ask["version"] });
        let answer = answer.to_string();
        let length = format!("Content-Length: {}", answer.len());
        let line = format!("POST /api/asks/{}/answer", id.replace(':', "%3A"));
        let kind = "Content-Type: application/json";
        let mut stream = open(self.at(), &line, &[kind, &length, "Keelboard-Page: 1"]);
        stream.write_all(answer.as_bytes()).unwrap();
        reply(stream).0
    }

    fn board(&self) -> Board {
        let asks = self.shown();
        let mut open_ones = asks.as_array().unwrap().iter();
        let with_file = open_ones.find(|ask| ask["id"] == "garden-shop:open");
        let url = with_file.unwrap()["files"][0]["url"].as_str().unwrap();
        let mut file = String::new();
        let mut stream = open(self.at(), &format!("GET {url}"), &[]);
        stream.read_to_string(&mut file).unwrap();
        let bearer = format!("Authorization: Bearer {}", self.token);
        Board {
            file: file.split_once("\r\n\r\n").unwrap().1.into(),
            roles: self.home.well(&self.home.0, &["roles"]),
            is_token_good: reply(open(self.at(), "GET /api/agent/mine", &[&bearer])).0 == 200,
            asks,
        }
    }

    fn pid(&self) -> String {
        self.home.pid(&self.home.0.join(".keelboard/_board"))
    }

    fn place(&self) -> PathBuf {
        self.home.0.join(".keelboard/_board")
    }

    /// The programs beside each other, sorted by name.
    fn programs(&self) -> Vec<String> {
        let folder = fs::read_dir(self.home.0.join(".local/bin")).unwrap();
        let mut names: Vec<String> = folder
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// Nothing is left of the copy, and it takes answers.
    fn is_well(&self, before: &Board, case: &str) {
        assert_eq!(&self.board(), before, "{case}");
        assert!(!self.place().join(".trial").exists(), "{case}");
        assert_eq!(self.answer("open"), 200, "{case}");
    }
}

fn said(output: &Output) -> String {
    let said = [&*output.stdout, &*output.stderr].concat();
    String::from_utf8(said).unwrap()
}

fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    let end = Instant::now() + WAIT;
    while !is_so() {
        assert!(Instant::now() < end, "{what}");
        sleep(Duration::from_millis(20));
    }
}

/// Each on a computer of its own, a few at once.
fn beside_each_other<T: Sync>(cases: &[T], check: impl Fn(&T) + Sync) {
    for some in cases.chunks(4) {
        scope(|scope| {
            for case in some {
                scope.spawn(|| check(case));
            }
        });
    }
}

#[test]
fn a_newer_program_gets_the_board_with_all_that_is_on_it_and_the_old_one_can_come_back() {
    let user = User::new();
    let before = user.board();
    let new = user.program("new", "new", WELL);
    fs::write(user.home.0.join("keelboard-LICENSES.txt"), "the texts").unwrap();
    let output = user.upgrade(&new, "").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(user.runs(), "new");
    assert!(
        said(&output).contains("goes back to it and keeps every answer"),
        "{output:?}"
    );
    let texts = user.home.0.join(".local/bin/keelboard-LICENSES.txt");
    assert_eq!(fs::read_to_string(texts).unwrap(), "the texts");
    user.is_well(&before, "new");
    let kept = ["keelboard", "keelboard-LICENSES.txt", "keelboard.before"];
    assert_eq!(user.programs(), kept);

    // With the answer that was given on the new one.
    let before = user.board();
    let old = user.home.0.join(".local/bin/keelboard.before");
    let output = user.upgrade(&old, "").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(user.runs(), "old");
    assert_eq!(user.board(), before);
    // The same again starts it again, and keeps the other one for the way back.
    let pid = user.pid();
    let output = user.upgrade(&user.installed(), "").output().unwrap();
    assert!(said(&output).contains("was there already"), "{output:?}");
    assert_ne!(user.pid(), pid);
    assert_eq!(user.board(), before);
    assert_eq!(user.programs(), kept);
    let kept = fs::read_to_string(old).unwrap();
    assert!(kept.contains("new tries"), "{kept}");
}

#[test]
fn an_ask_that_a_session_has_taken_is_still_that_ones_after_an_upgrade() {
    let user = User::new();
    let as_taker = |path: &str, more: &[&str]| {
        let own = [
            "Authorization: Role garden-shop:garden-shop",
            r#"Keelboard-From: {"session":"taker"}"#,
        ];
        open(user.at(), path, &[&own, more].concat())
    };
    let json = ["Content-Type: application/json", "Content-Length: 13"];
    let mut take = as_taker("POST /api/agent/take", &json);
    take.write_all(br#"{"id":"open"}"#).unwrap();
    assert_eq!(reply(take).0, 200);
    let new = user.program("new", "new", WELL);
    let output = user.upgrade(&new, "").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(user.answer("open"), 200);
    let has = reply(as_taker("GET /api/agent/inbox/peek", &[])).2;
    let own = json!([{
        "id": "open", "state": "answered", "answerVersion": 1, "fetched": false, "read": false, "taken": true,
    }]);
    assert_eq!(has["own"], own);
}

#[test]
fn whatever_step_fails_the_old_program_runs_with_all_that_is_on_the_board() {
    let steps = [
        "stage", "copy", "try", "tried", "end", "stop", "licences", "keep", "swap", "start",
    ];
    beside_each_other(&steps, |step| {
        let user = User::new();
        let (before, pid) = (user.board(), user.pid());
        let new = user.program("new", "new", WELL);
        let output = user
            .upgrade(&new, &format!("fail:{step}"))
            .output()
            .unwrap();
        // Later its end could meet the copy of the next upgrade.
        assert!(!user.place().join(".trial").exists(), "{step}");
        let said = said(&output);
        assert_eq!(output.status.code(), Some(1), "{step}: {said}");
        assert!(said.contains(&format!("a test, at {step}")), "{said}");
        // Nobody has started it again.
        assert_eq!(user.runs(), "old", "{step}");
        let is_stopped = ["licences", "keep", "swap", "start"].contains(step);
        assert_eq!(user.pid() != pid, is_stopped, "{step}");
        let word = match is_stopped {
            true => "The one before runs again",
            false => "Nothing was changed",
        };
        assert!(said.contains(word), "{step}: {said}");
        user.is_well(&before, step);
        assert!(user.programs().len() <= 2, "{step}: {:?}", user.programs());
        assert!(
            !user.programs().contains(&".keelboard.new".into()),
            "{step}"
        );
    });
}

#[test]
fn killed_at_any_step_the_next_session_has_the_board_with_all_that_is_on_it() {
    let steps = [
        ("stage", "old"),
        ("copy", "old"),
        ("try", "old"),
        ("tried", "old"),
        ("end", "old"),
        ("stop", "old"),
        ("licences", "old"),
        ("keep", "old"),
        ("swap", "old"),
        ("start", "new"),
    ];
    beside_each_other(&steps, |(step, runs)| {
        let user = User::new();
        let before = user.board();
        let new = user.program("new", "new", WELL);
        let output = user
            .upgrade(&new, &format!("kill:{step}"))
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(137), "{step}: {output:?}");
        // The old program may know nothing of the try, so its end doesn't wait for the next start.
        let is_alive = |pid: &str| {
            let look = Command::new("/bin/kill").args(["-0", pid]).output();
            look.unwrap().status.success()
        };
        until(step, || !user.place().join(".trial").exists());
        if let Ok(pid) = fs::read_to_string(user.home.0.join("tries")) {
            until(step, || !is_alive(pid.trim()));
        }
        // The plugin's hook, with the program that is in its place.
        assert_eq!(user.home.start(&user.shop).0, Value::Null, "{step}");
        assert_eq!(&user.runs(), runs, "{step}");
        assert!(is_there(user.port), "{step}");
        user.is_well(&before, step);
        // The same command goes on from there.
        let before = user.board();
        let output = user.upgrade(&new, "").output().unwrap();
        assert!(output.status.success(), "{step}: {output:?}");
        assert_eq!(user.runs(), "new", "{step}");
        assert_eq!(user.board(), before, "{step}");
    });
}

/// The copy of the first one is deleted late, and that must not be the copy of the second.
#[test]
fn after_a_kill_the_next_upgrade_waits_until_the_first_try_has_ended() {
    let user = User::new();
    let before = user.board();
    let new = user.program("new", "new", WELL);
    let real = env!("CARGO_BIN_EXE_keelboard");
    let slow = format!("'{real}' & trap \"sleep 2; echo 'new ended' >>$HOME/ran; kill $!; exit\" TERM; wait; exit ;;");
    let text = fs::read_to_string(&new).unwrap();
    let ends_late = text.replacen("0*/.trial/*) ;;", &format!("0*/.trial/*) {slow}"), 1);
    write_program(&new, &ends_late);
    let output = user.upgrade(&new, "kill:tried").output().unwrap();
    assert_eq!(output.status.code(), Some(137), "{output:?}");
    let output = user.upgrade(&new, "").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let ran = user.ran();
    let tries = ran
        .lines()
        .filter(|l| ["new tries", "new ended"].contains(l));
    let tries: Vec<_> = tries.take(3).collect();
    assert_eq!(tries, ["new tries", "new ended", "new tries"], "{ran}");
    assert_eq!(user.runs(), "new");
    user.is_well(&before, "the second one");
}

#[test]
fn one_that_opens_only_the_copy_gives_way_to_the_old_one() {
    let user = User::new();
    let before = user.board();
    let new = user.program("new", "new", FAILS);
    let output = user.upgrade(&new, "").output().unwrap();
    let words = said(&output);
    assert!(
        words.contains("this one never starts") && words.contains("runs again"),
        "{words}"
    );
    assert_eq!(user.runs(), "old");
    assert_eq!(user.programs(), ["keelboard"]);
    assert_eq!(user.board(), before);

    // Killed on the way back: the new one is in its place, and says why it doesn't start.
    let output = user.upgrade(&new, "kill:back").output().unwrap();
    assert_eq!(output.status.code(), Some(137), "{output:?}");
    assert!(!is_there(user.port));
    let old = user.home.0.join(".local/bin/keelboard.before");
    let output = user.upgrade(&old, "").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(user.runs(), "old");
    assert_eq!(user.board(), before);

    let output = user.upgrade(&new, "kill:restart").output().unwrap();
    assert_eq!(output.status.code(), Some(137), "{output:?}");
    user.start();
    user.is_well(&before, "killed before the old one starts");
}

#[test]
fn if_going_back_fails_too_it_says_which_program_is_in_its_place_and_nothing_is_lost() {
    let user = User::new();
    let before = user.board();
    let new = user.program("new", "new", FAILS);
    // Nothing was migrated, so sessions go on with the one that ran until now.
    let words = said(&user.upgrade(&new, "fail:restart").output().unwrap());
    assert!(words.contains("The old one is in its place"), "{words}");
    assert_eq!(user.programs(), ["keelboard"]);
    assert!(!is_there(user.port));
    user.start();
    assert_eq!(user.runs(), "old");
    assert_eq!(user.board(), before);

    let words = said(&user.upgrade(&new, "fail:back").output().unwrap());
    assert!(words.contains("The new one is in its place"), "{words}");
    assert_eq!(user.programs(), ["keelboard", "keelboard.before"]);
    let old = user.home.0.join(".local/bin/keelboard.before");
    let output = user.upgrade(&old, "").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(user.runs(), "old");
    user.is_well(&before, "after both");
}

/// It never happens to a program that could open the copy, unless the disk fills up or the port goes just then.
#[test]
fn data_that_the_new_one_has_migrated_stay_and_the_old_one_does_not_touch_them() {
    let user = User::new();
    let before = user.board();
    let new = user.program("new", "new", MIGRATES_AND_FAILS);
    let database = user.place().join("data/board.db");
    let mut schema = [0; 4];
    let db = fs::File::open(&database).unwrap();
    db.read_exact_at(&mut schema, SCHEMA_AT).unwrap();
    drop(db);
    let output = user.upgrade(&new, "").output().unwrap();
    let words = said(&output);
    for part in [
        "the board is off, and all its data are there",
        "it was migrated, and no more",
        "schema 99",
        "The new one is in its place",
    ] {
        assert!(words.contains(part), "{words}");
    }
    assert!(!is_there(user.port));
    assert_eq!(user.programs(), ["keelboard", "keelboard.before"]);
    let place = fs::read_to_string(user.installed()).unwrap();
    assert!(place.contains("new tries"), "the old one is in its place");

    fs::File::options()
        .write(true)
        .open(&database)
        .unwrap()
        .write_all_at(&schema, SCHEMA_AT)
        .unwrap();
    user.program(".local/bin/keelboard", "mended", WELL);
    user.start();
    user.is_well(&before, "mended");
}

/// One that takes longer than a session waits for a board, and all that can come in between.
#[test]
fn an_answer_or_a_session_in_the_middle_is_not_lost_and_starts_no_old_board() {
    let user = User::new();
    let slow = r#"n=0; while [ ! -e "$HOME/go" ] && [ $((n += 1)) -lt 400 ]; do sleep 0.05; done"#;
    let new = user.program("new", "new", slow);
    let text = fs::read_to_string(&new).unwrap();
    let trial = text.replace(
        r#"echo $$ >"$HOME/tries" ;;"#,
        &format!(
            r#"echo $$ >"$HOME/tries"; {} ;;"#,
            slow.replace("go", "try")
        ),
    );
    write_program(&new, &trial);
    let upgrade: Child = user.upgrade(&new, "").spawn().unwrap();
    until("it is tried", || user.ran().contains("new tries"));
    // The board is in use all the while.
    assert_eq!(user.answer("open"), 200);
    let before = user.board();
    assert_eq!(user.home.start(&user.shop).0, Value::Null);
    fs::write(user.home.0.join("try"), "").unwrap();
    until("the new one starts", || user.runs() == "new");
    let begun = user.ran();
    assert_eq!(user.home.start(&user.shop).0, Value::Null);
    assert_eq!(user.runs(), "new", "{}", user.ran());
    assert!(!is_there(user.port));
    let busy = user.keelboard(&["stop"]);
    assert!(!busy.status.success(), "{busy:?}");
    // The session's limit is five seconds.
    sleep(Duration::from_secs(6));
    fs::write(user.home.0.join("go"), "").unwrap();
    let output = upgrade.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(is_there(user.port));
    assert_eq!(user.board(), before);
    assert_eq!(begun.matches("new \n").count(), 1, "{begun}");
}

#[test]
fn a_program_that_can_not_open_the_board_changes_and_stops_nothing() {
    let user = User::new();
    let (before, pid) = (user.board(), user.pid());
    let data = user.place().join("data");
    let none = user.home.0.join("none");
    let text = user.home.0.join("text");
    fs::write(&text, "no program").unwrap();
    for new in [&none, &text, &PathBuf::from("/usr/bin/true")] {
        let output = user.upgrade(new, "").output().unwrap();
        let words = said(&output);
        assert_eq!(output.status.code(), Some(1), "{words}");
        assert!(words.contains("Nothing was changed"), "{words}");
    }
    assert_eq!(user.pid(), pid);
    assert_eq!(user.programs(), ["keelboard"]);
    assert_eq!(user.board(), before);

    // Another one comes first in the PATH: sessions would go on with that.
    let other = user.home.0.join("other");
    fs::create_dir(&other).unwrap();
    user.program("other/keelboard", "other", WELL);
    let new = user.program("new", "new", WELL);
    let mut command = user.upgrade(&new, "");
    command.env("PATH", format!("{}:/usr/bin:/bin", other.display()));
    let words = said(&command.output().unwrap());
    assert!(words.contains("other/keelboard"), "{words}");

    // A board that doesn't end in time gets no second one beside it.
    user.home
        .well(&user.home.0, &["board", "KEELBOARD_DRAIN_SECS=1"]);
    let pid = user.pid();
    let signal = |name: &str| {
        let sent = Command::new("/bin/kill").args([name, &pid]).status();
        assert!(sent.unwrap().success());
    };
    signal("-STOP");
    let output = user.upgrade(&new, "").output().unwrap();
    signal("-CONT");
    let words = said(&output);
    assert!(words.contains("could not be stopped"), "{words}");
    assert!(
        words.contains("`keelboard start` brings it back"),
        "{words}"
    );
    assert_eq!(user.programs(), ["keelboard"]);
    assert!(!user.ran().contains("new \n"), "{}", user.ran());
    until("it has ended", || {
        fs::read_to_string(data.join("board.pid"))
            .unwrap()
            .is_empty()
    });
    user.start();
    user.is_well(&before, "a board that didn't end");
}

#[test]
fn what_it_can_not_replace_it_leaves_alone() {
    let user = User::new();
    let new = user.program("new", "new", WELL);
    let refused = |new: &Path, why: &str| {
        let output = user.upgrade(new, "").output().unwrap();
        let words = said(&output);
        assert_eq!(output.status.code(), Some(1), "{words}");
        assert!(words.contains(why), "{words}");
        assert!(!user.ran().contains("new"), "{why}: {}", user.ran());
    };
    // A file that it would delete before it reads it.
    let staged = user.program(".local/bin/.keelboard.new", "staged", WELL);
    refused(&staged, "Move it first");
    assert!(staged.exists());
    fs::remove_file(staged).unwrap();

    let pid = user.pid();
    let elsewhere = user.home.0.join("elsewhere");
    fs::rename(user.installed(), &elsewhere).unwrap();
    refused(&new, "is not there");
    std::os::unix::fs::symlink(&elsewhere, user.installed()).unwrap();
    refused(&new, "only a link");
    assert_eq!(fs::read_link(user.installed()).unwrap(), elsewhere);
    fs::rename(&elsewhere, user.installed()).unwrap();
    assert_eq!(user.pid(), pid);

    let docker = "KEELBOARD_URL=http://127.0.0.1:1";
    user.home.well(&user.home.0, &["board", docker]);
    refused(&new, "the image is the program");
    fs::remove_dir_all(user.place()).unwrap();
    refused(&new, "there is no board for all projects yet");
    assert_eq!(user.programs(), ["keelboard"]);
}

/// With the real program alone, on data from before several schemas: the store's own backup is the way back.
#[test]
fn an_old_board_is_migrated_after_its_backup() {
    let user = User::new();
    user.keelboard(&["stop"]);
    let data = user.place().join("data");
    fs::remove_dir_all(&data).unwrap();
    common::schema_7_board(&data);
    let new = PathBuf::from(env!("CARGO_BIN_EXE_keelboard"));
    let output = user.upgrade(&new, "").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(
        said(&output).contains("can't open the board any more"),
        "{output:?}"
    );
    assert!(!user.shown().as_array().unwrap().is_empty());
    let backups = fs::read_dir(data.join("backups")).unwrap().count();
    assert!(backups >= 1);
    assert!(!user.place().join(".trial").exists());
}
