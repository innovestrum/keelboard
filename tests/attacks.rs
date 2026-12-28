//! What somebody would try who wants in, and where each of it is tested. What had no test yet is in this file, against
//! the program itself, at both doors.
//!
//! | They try | Tested in |
//! |---|---|
//! | A website that calls the board, or sends it a form | `home.rs` `a_website_a_template_and_a_tunnel_get_nothing_at_home_and_change_nothing`, `api.rs` `a_request_from_another_page_is_refused_before_it_reads_or_writes`, `door.rs` `a_foreign_page_gets_no_code_and_a_malformed_request_repeats_none` |
//! | The same in an old browser, which doesn't say where a call is from | `home.rs` `an_old_browser_keeps_a_website_from_reading_and_from_writing` |
//! | A name of their own that leads to this computer (DNS rebinding) | `home.rs`, as above, `server.rs` `foreign_host_is_refused_on_every_path`; with the owner signed in: here |
//! | A picture or a link on a website, whose address does something | here |
//! | A frame around the page, to steal a press | `page.rs` `the_page_and_its_files_come_with_the_policy_and_behind_the_address_check` |
//! | An answer without a sign-in, or with another key | `door.rs` `every_route_refuses_every_key_but_the_owners_sign_in_before_any_store_call` and what follows it |
//! | A key in the address, where histories and logs keep it | here |
//! | A way out of the folder | here; in an archive `archive.rs` `a_hostile_or_damaged_archive_is_refused_and_leaves_the_data_dir_empty` |
//! | A file or a template that runs code | `server.rs` `a_blob_is_served_with_a_type_that_cannot_run`, `frame.rs`, and in a browser `tests/page/templates.mjs` |
//! | An ask whose text is code | in a browser `tests/page/check.mjs` |
//! | Too much: a body | `api.rs` `an_oversized_body_is_refused_and_the_client_hears_why`, `door.rs` `a_stranger_who_sends_a_gigabyte_is_refused_at_once` |
//! | Too much: what stands before the body | here |
//! | Too slow, or too many at once | `server.rs` `a_silent_half_sent_or_idle_connection_is_closed_after_the_header_timeout` and what follows it, `api.rs` `a_body_that_trickles_in_is_cut_after_the_body_timeout` |
//! | A second request hidden in the first, past a proxy | here |
//!
//! Not an attack that keelboard can stop: a program or a person at the owner's computer (`SECURITY.md`).

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use keelboard::{Access, Role, Store};
use serde_json::{json, Value};

#[path = "common/doors.rs"]
mod doors;
use doors::Process;
#[path = "common/owner.rs"]
mod owner;
use owner::{bearer, Owner};
#[path = "common/temp.rs"]
mod temp;
use temp::temp_dir;

const READS: [&str; 3] = ["/api/board", "/api/waiting", "/"];
/// What changes something for the owner, at both doors.
const WRITES: [&str; 8] = [
    "/api/asks/q/answer",
    "/api/asks/q/problem",
    "/api/asks/q/frame",
    "/api/asks/q/remove",
    "/api/asks/q/reopen",
    "/api/asks/delete",
    "/api/answers",
    "/api/sign-out",
];

/// The same at the outside door only.
const SIGN_IN: [&str; 3] = ["/api/sign-in", "/api/device-code", "/api/sign-ins/seen"];

/// The program with one ask, `q`, one file, a signed-in owner and a role with a token.
struct Attacked {
    server: Option<Process>,
    owner: Owner,
    token: String,
    file: String,
}

impl Attacked {
    fn new() -> Self {
        let dir = temp_dir();
        let role = Role::new("engineering").unwrap();
        let mut store = Store::open(dir.join("board.db")).unwrap();
        let ask = json!({
            "title": "Guest orders", "question": "Do we keep them?", "status": "open",
            "createdAt": "2026-12-21T09:00:00Z", "role": "engineering",
            "options": [{ "key": "a", "label": "Keep" }]
        });
        store.push(&role, "q", ask, None).unwrap();
        let file = store.put_blob(b"PNG", "image/png").unwrap().id.url();
        drop(store);
        let owner = Owner::of(&dir);
        let token = Access::open(&dir).unwrap().new_role_token(&role).unwrap();
        Attacked {
            server: Some(Process::start(&dir)),
            owner,
            token: token.reveal().to_owned(),
            file,
        }
    }

    fn home(&self) -> SocketAddr {
        self.server.as_ref().unwrap().home
    }

    fn outside(&self) -> SocketAddr {
        self.server.as_ref().unwrap().outside
    }

    /// What an attacker could change. The backups and the time move by themselves.
    fn state(&self) -> Value {
        let reply = send(self.home(), "GET /api/board", &["Host: localhost"]);
        let (_, body) = reply.split_once("\r\n\r\n").unwrap();
        let board: Value = serde_json::from_str(body).unwrap();
        let parts = ["cursor", "asks", "answers", "signIns"].map(|part| board[part].clone());
        assert!(!parts.contains(&Value::Null), "{board}");
        json!(parts)
    }
}

impl Drop for Attacked {
    fn drop(&mut self) {
        if let Some(server) = self.server.take() {
            server.kill();
        }
        let _ = fs::remove_dir_all(&self.owner.data_dir);
    }
}

/// All that comes back until the board hangs up. It may do that before it has read everything.
fn raw(addr: SocketAddr, request: &str) -> String {
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let _ = s.write_all(request.as_bytes());
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    String::from_utf8_lossy(&out).into_owned()
}

fn send(addr: SocketAddr, line: &str, headers: &[&str]) -> String {
    let headers: String = headers.iter().map(|h| format!("{h}\r\n")).collect();
    raw(
        addr,
        &format!("{line} HTTP/1.1\r\nConnection: close\r\n{headers}\r\n"),
    )
}

fn status(reply: &str) -> &str {
    reply.split(' ').nth(1).unwrap_or("none")
}

#[test]
fn under_another_name_or_from_another_site_not_even_the_owners_sign_in_opens_anything() {
    let board = Attacked::new();
    let before = board.state();
    let key = board.owner.header();
    let lines = READS.into_iter().chain([&*board.file]);
    let lines = lines.map(|path| format!("GET {path}"));
    let both = lines.chain(WRITES.map(|path| format!("POST {path}")));
    let both: Vec<_> = both.map(|line| (line, true)).collect();
    let outside = SIGN_IN.map(|path| (format!("POST {path}"), false));
    let lines = [&both[..], &outside].concat();
    for (headers, refused) in [
        (vec!["Host: evil.example:8080"], "421"),
        (vec!["Host: localhost.evil.example"], "421"),
        (vec!["Host: localhost@evil.example"], "421"),
        (
            vec!["Host: localhost", "Origin: http://evil.example"],
            "403",
        ),
        (
            vec!["Host: localhost", "Origin: http://localhost.evil.example"],
            "403",
        ),
    ] {
        for (line, is_at_home) in &lines {
            let home = is_at_home.then_some((board.home(), None));
            for (door, key) in [(board.outside(), Some(&*key))].into_iter().chain(home) {
                let headers: Vec<_> = headers.iter().copied().chain(key).collect();
                let reply = send(door, line, &headers);
                assert_eq!(status(&reply), refused, "{line}, {headers:?}: {reply}");
            }
        }
    }
    let own = send(
        board.outside(),
        "GET /api/board",
        &["Host: localhost", &key],
    );
    assert_eq!(status(&own), "200", "{own}");
    assert_eq!(board.state(), before);
}

/// An `<img>` in an old browser: it says nothing of where it is from.
#[test]
fn an_address_that_is_only_opened_changes_nothing() {
    let board = Attacked::new();
    let before = board.state();
    for path in WRITES {
        for method in ["GET", "HEAD"] {
            let reply = send(
                board.home(),
                &format!("{method} {path}"),
                &["Host: localhost"],
            );
            assert_eq!(status(&reply), "405", "{method} {path}: {reply}");
        }
    }
    assert_eq!(board.state(), before);
}

#[test]
fn a_key_in_the_address_opens_nothing_and_is_not_repeated() {
    let mut board = Attacked::new();
    let keys = [
        board.owner.sign_in.clone(),
        board.owner.key.reveal().to_owned(),
        board.token.clone(),
    ];
    for key in &keys {
        for path in ["/api/board", "/api/agent/inbox", &board.file] {
            for name in ["key", "token", "access_token", "Authorization"] {
                let line = format!("GET {path}?{name}={key}");
                let reply = send(board.outside(), &line, &["Host: localhost"]);
                assert_eq!(status(&reply), "401", "{line}: {reply}");
                assert!(!reply.contains(key.as_str()), "{reply}");
            }
        }
    }
    // Where they belong they open what is theirs.
    for (path, key) in [("/api/board", &keys[0]), ("/api/agent/inbox", &keys[2])] {
        let line = format!("GET {path}");
        let reply = send(board.outside(), &line, &["Host: localhost", &bearer(key)]);
        assert_eq!(status(&reply), "200", "{path}: {reply}");
    }
    let log = board.server.take().unwrap().kill();
    for key in &keys {
        assert!(!log.contains(key.as_str()), "{log}");
    }
}

#[test]
fn no_address_leads_out_of_the_folder_of_the_files() {
    let board = Attacked::new();
    let key = board.owner.header();
    let headers = ["Host: localhost", &key];
    for door in [board.home(), board.outside()] {
        let file = send(door, &format!("GET {}", board.file), &headers);
        assert!(file.ends_with("\r\n\r\nPNG"), "{file}");
        for up in [
            "/../access.db",
            "//access.db",
            "/_blob/../access.db",
            "/_blob/..%2faccess.db",
            "/_blob/%2e%2e%2faccess.db",
            "/_blob/..%252faccess.db",
            "/_blob/..%5caccess.db",
            "/_blob/%2fetc%2fpasswd",
            "/_blob/access.db%00",
            "/_frame/..%2f../access.db",
            "/_frame/%2e%2e%2faccess.db/",
        ] {
            let reply = send(door, &format!("GET {up}"), &headers);
            assert_eq!(status(&reply), "404", "{up}: {reply}");
            assert!(!reply.contains("SQLite format"), "{up}");
        }
    }
}

#[test]
fn a_request_with_too_much_before_its_body_is_refused_and_the_board_goes_on() {
    let board = Attacked::new();
    let long = "a".repeat(1 << 20);
    let many: String = (0..200).map(|n| format!("X-{n}: 1\r\n")).collect();
    for door in [board.home(), board.outside()] {
        let reply = send(door, "GET /healthz", &["Host: localhost", many.trim_end()]);
        assert_eq!(status(&reply), "431", "{reply}");
        // The board hangs up on the rest, and then the reply can get lost.
        for request in [
            send(door, &format!("GET /{long}"), &["Host: localhost"]),
            send(
                door,
                "GET /healthz",
                &["Host: localhost", &format!("X: {long}")],
            ),
        ] {
            assert!(["431", "none"].contains(&status(&request)), "{request}");
        }
        let healthy = send(door, "GET /healthz", &["Host: localhost"]);
        assert_eq!(status(&healthy), "200", "{healthy}");
    }
}

/// A proxy in front that takes the first length for the true one would let the second request pass unseen.
#[test]
fn a_request_that_says_two_lengths_gets_one_reply() {
    let board = Attacked::new();
    let hidden = "GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    let first =
        "POST /api/answers HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\n";
    for lengths in [
        "Content-Length: 5\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
        "Transfer-Encoding: chunked\r\nContent-Length: 5\r\n\r\n0\r\n\r\n",
        "Content-Length: 0\r\nContent-Length: 70\r\n\r\n",
    ] {
        for door in [board.home(), board.outside()] {
            let replies = raw(door, &format!("{first}{lengths}{hidden}"));
            assert_eq!(replies.matches("HTTP/1.1 ").count(), 1, "{replies}");
            assert!(!replies.contains("\r\n\r\nok\n"), "{replies}");
        }
    }
}
