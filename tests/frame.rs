//! The frame of a template (ADR-0017) over real sockets: what its key opens and what ends it, and the headers
//! that keep the code in it away from everything else. What a browser makes of them is in
//! `tests/page/templates.mjs`.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::io::{Read, Write};
use std::net::TcpStream;

use keelboard::http::{router, Board, HostPolicy};
use keelboard::{Access, Api, Config, Limits, Role, Store};
use serde_json::{json, Value};

#[path = "common/client.rs"]
mod client;
use client::{assert_refused, open, reply, Reply};
#[path = "common/owner.rs"]
mod owner;
use owner::Owner;
#[path = "common/serving.rs"]
mod serving;
use serving::{start, stop, Running, WAIT};
#[path = "common/temp.rs"]
mod temp;
use temp::temp_dir;
#[path = "common/template.rs"]
mod template;
use template::{one_template, remove_template, save_template, template_file};

const T1: &str = "2026-12-21T09:00:00Z";
/// As a browser sees the board through a proxy, which has another port and may rewrite `Host`.
const ORIGIN: &str = "https://localhost:8443";

fn role() -> Role {
    Role::new("engineering").unwrap()
}

struct Served {
    server: Option<Running>,
    board: Board,
    owner: Owner,
    /// Named in the data of `q`, only in the files of `q`, and by the ask `other`.
    files: [String; 3],
}

impl Served {
    fn new() -> Self {
        let owner = Owner::of(&temp_dir());
        let templates = one_template("beds", &json!({}));
        let mut store = Store::open_in_memory().unwrap().with_templates(templates);
        let put = |bytes: &[u8]| store.put_blob(bytes, "text/csv").unwrap().id.url();
        let files = [b"a,b\n1,2\n".as_slice(), b"beside", b"other"].map(put);
        for (id, file) in [("q", &files[0]), ("other", &files[2])] {
            let mut doc = ask(file);
            doc["files"] = json!([{ "name": "x", "url": files[1] }]);
            store.push(&role(), id, doc, None).unwrap();
        }
        let mut served = Served {
            server: None,
            board: Board::new(store),
            owner,
            files,
        };
        served.start();
        served
    }

    /// The same board in another process: nothing that was only in memory is left.
    fn start(&mut self) {
        if let Some(server) = self.server.take() {
            stop(server);
            let store = self.board.take().unwrap();
            self.board = Board::new(store);
        }
        let config = Config {
            data_dir: self.owner.data_dir.clone(),
            ..Config::default()
        };
        let app = router(self.board.clone(), HostPolicy::new(&[]), Api::from(&config));
        self.server = Some(start(app, self.board.clone(), Limits::from(&config)));
    }

    fn access(&self) -> Access {
        Access::open(&self.owner.data_dir).unwrap()
    }

    fn store<T: Send + 'static>(&self, f: impl FnOnce(&mut Store) -> T + Send + 'static) -> T {
        let rt = tokio::runtime::Builder::new_current_thread().build();
        rt.unwrap().block_on(self.board.call_once(f)).unwrap()
    }

    fn ask_for(&self, id: &str, headers: &[&str], body: &Value) -> Reply {
        let body = body.to_string();
        let length = format!("Content-Length: {}", body.len());
        let sign_in = self.owner.header();
        let headers = [
            &[&*sign_in, "Content-Type: application/json", &length],
            headers,
        ];
        let line = format!("POST /api/asks/{id}/frame");
        let mut s = open(self.addr(), &line, &headers.concat());
        s.write_all(body.as_bytes()).unwrap();
        reply(s)
    }

    /// The address of the frame for the ask `id` in `version`.
    fn frame(&self, id: &str, version: i64) -> String {
        let origin = format!("Origin: {ORIGIN}");
        let made = self.ask_for(id, &[&origin], &seen(version));
        assert_eq!(made.0, 200, "{made:?}");
        made.2["url"].as_str().unwrap().to_owned()
    }

    fn addr(&self) -> std::net::SocketAddr {
        self.server.as_ref().unwrap().addr
    }

    fn get(&self, path: &str, headers: &[&str]) -> (u16, String, String) {
        text(open(self.addr(), &format!("GET {path}"), headers))
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        if let Some(server) = self.server.take() {
            stop(server);
        }
        let _ = std::fs::remove_dir_all(&self.owner.data_dir);
    }
}

fn ask(file: &str) -> Value {
    json!({
        "title": "</script><b>Beds", "question": "Which?", "status": "open", "createdAt": T1,
        "role": "engineering", "options": [{ "key": "a", "label": "North" }], "recommended": "a",
        "template": "beds", "data": { "rows": file, "said": format!("not a file: {file}") }
    })
}

fn seen(version: i64) -> Value {
    json!({ "for": T1, "askVersion": version })
}

/// Status, head in lower case and the body as it is.
fn text(mut s: TcpStream) -> (u16, String, String) {
    s.set_read_timeout(Some(WAIT)).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    let (head, body) = out.split_once("\r\n\r\n").unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, head.to_ascii_lowercase(), body.to_owned())
}

#[test]
fn the_document_brings_its_ask_and_the_rules_for_the_code_in_it() {
    let board = Served::new();
    let url = board.frame("q", 1);
    // A frame has no origin, so its browser calls it foreign, and it can send no key.
    let (status, head, body) = board.get(&url, &["Origin: null", "Sec-Fetch-Site: cross-site"]);
    assert_eq!(status, 200, "{head}");
    let base = format!("{ORIGIN}{url}");
    for line in [
        "document-isolation-policy: isolate-and-credentialless",
        "connection-allowlist: (response-origin)",
        "cache-control: no-store",
        "referrer-policy: no-referrer",
        "x-content-type-options: nosniff",
        "default-src 'none'",
        &format!("connect-src {base} data: blob:;"),
        &format!("img-src {base} data: blob:;"),
        &format!("frame-ancestors {ORIGIN};"),
        "form-action 'none'",
        // Without a word that would give it an origin, a window or the page around it.
        "; sandbox allow-scripts allow-forms\r\n",
    ] {
        assert!(head.contains(line), "no {line} in {head}");
    }

    let file = board.files[0].replace("/_blob/", &base);
    assert!(body.contains(&format!(r#""rows":"{file}""#)), "{body}");
    assert!(body.contains(&format!("not a file: {}", board.files[0])));
    assert!(!body.contains("</script><b>"), "a text ends our script");
    let ours = body.find("window.ask = ").unwrap();
    let theirs = body.find(r#"id="example""#).unwrap();
    assert!(ours < theirs, "`ask` comes after the template's first line");
}

/// The template can run in either document, and a rule that only one of them has would be none.
#[test]
fn the_gate_has_the_rules_of_the_document_and_nothing_of_the_ask() {
    let board = Served::new();
    let url = board.frame("q", 1);
    let foreign = ["Origin: null", "Sec-Fetch-Site: cross-site"];
    let rules = |head: &str| -> Vec<String> {
        let changes = ["content-length:", "date:", "access-control-allow-origin:"];
        let lines = head.lines().map(str::to_owned);
        let mut rules: Vec<_> = lines
            .filter(|line| !changes.iter().any(|name| line.starts_with(name)))
            .collect();
        rules.sort();
        rules
    };
    let (_, document, _) = board.get(&url, &foreign);
    let (status, gate, body) = board.get(&format!("{url}gate"), &foreign);
    assert_eq!(status, 200, "{gate}");
    assert_eq!(rules(&gate), rules(&document));
    // Its own question counts as answered only with this.
    assert!(gate.contains("access-control-allow-origin: *"), "{gate}");
    assert!(!document.contains("access-control-allow-origin"));
    assert!(
        body.contains("<script>") && !body.contains("Beds"),
        "{body}"
    );
    let nobody = format!("/_frame/{}/gate", "0".repeat(32));
    assert_eq!(board.get(&nobody, &foreign).0, 404);
}

#[test]
fn a_key_opens_the_files_that_its_ask_names_in_data_and_nothing_else() {
    let board = Served::new();
    let url = board.frame("q", 1);
    let at = |file: &String| file.replace("/_blob/", &url);
    let [named, beside, other] = &board.files;
    let (status, head, body) = board.get(&at(named), &["Origin: null"]);
    assert_eq!((status, &*body), (200, "a,b\n1,2\n"));
    assert!(head.contains("access-control-allow-origin: *"), "{head}");
    assert!(head.contains("default-src 'none'; sandbox"), "{head}");
    let (status, _, body) = board.get(&at(named), &["Range: bytes=4-6"]);
    assert_eq!((status, &*body), (206, "1,2"));
    for path in [
        at(beside),
        at(other),
        format!("{url}x"),
        format!("/_frame/{}/", "0".repeat(32)),
        "/_frame/x/".to_owned(),
    ] {
        assert_eq!(board.get(&path, &[]).0, 404, "{path}");
    }
    // The key opens nothing where a sign-in or a cookie is asked for.
    let key = url.trim_start_matches("/_frame/").trim_end_matches('/');
    let bearer = format!("Authorization: Bearer {key}");
    assert_eq!(board.get("/api/board", &[&bearer]).0, 401);
    assert_eq!(board.get(named, &["Sec-Fetch-Site: cross-site"]).0, 403);
    // Only for reading, and only at an address of this board.
    let post = text(open(
        board.addr(),
        &format!("POST {url}"),
        &["Content-Length: 0"],
    ));
    assert_eq!(post.0, 405);
    let mut s = TcpStream::connect(board.addr()).unwrap();
    write!(
        s,
        "GET {url} HTTP/1.1\r\nHost: evil.example\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    assert_eq!(text(s).0, 421);
}

#[test]
fn a_key_for_the_files_of_an_ask_opens_those_that_a_browser_shows_and_nothing_else() {
    let board = Served::new();
    let [in_data, beside, _] = board.files.clone();
    let (picture, csv) = board.store(move |s| {
        let picture = s.put_blob(b"png", "image/png").unwrap().id.url();
        let mut doc = ask(&in_data);
        doc["files"] = json!([
            { "name": "</script><b>now", "url": picture },
            { "name": "prices", "url": beside },
        ]);
        s.push(&role(), "both", doc.clone(), None).unwrap();
        doc.as_object_mut().unwrap().remove("template");
        s.push(&role(), "plain", doc, None).unwrap();
        (picture, beside)
    });
    let origin = format!("Origin: {ORIGIN}");
    let mut files = seen(1);
    files["files"] = json!(true);
    for id in ["both", "plain"] {
        let made = board.ask_for(id, &[&origin], &files);
        // The page may trust the code of our gallery, whatever template stands beside it.
        assert_eq!(made.2["ours"], true, "{id}");
        let url = made.2["url"].as_str().unwrap().to_owned();
        let (status, _, body) = board.get(&url, &[]);
        assert_eq!(status, 200, "{id}");
        let own = picture.replace("/_blob/", &format!("{ORIGIN}{url}"));
        assert!(body.contains(&format!(r#""kinds":{{"{own}":"picture"}}"#)));
        assert!(!body.contains("</script><b>"), "a name ends our script");
        let opens = |file: &str| board.get(&file.replace("/_blob/", &url), &[]).0;
        assert_eq!(opens(&picture), 200, "{id}");
        assert_eq!(opens(&board.files[0]), 404, "{id}: a file of its data");
        assert_eq!(opens(&csv), 404, "{id}: a file for a download");
    }
    // The template of the same ask has another key, and opens none of these.
    let template = board.ask_for("both", &[&origin], &seen(1));
    assert_eq!(template.2["ours"], false, "a template of an agent");
    let template = template.2["url"].as_str().unwrap();
    let opened = board.get(&picture.replace("/_blob/", template), &[]);
    assert_eq!(opened.0, 404);
    let nothing = board.ask_for("q", &[&origin], &files);
    assert_refused(&nothing, 422, "invalid", "only a file for a download");
}

#[test]
fn a_key_ends_with_its_sign_in_a_correction_a_deletion_and_a_restart() {
    let mut board = Served::new();
    let opens = |board: &Served, url: &str| {
        let file = board.files[0].replace("/_blob/", url);
        let file = board.get(&file, &[]).0;
        let document = board.get(url, &[]).0;
        assert_eq!(document, file, "the document and its file");
        // Whether the ask is still the same the page learns from the document, which it fetches after that.
        let gate = board.get(&format!("{url}gate"), &[]).0;
        assert!(
            document != 200 || gate == 200,
            "the document without the gate"
        );
        document == 200
    };
    let first = board.frame("q", 1);
    assert!(opens(&board, &first));

    // The new text never shows under the marks for the old one.
    let mut corrected = ask(&board.files[0]);
    corrected["question"] = json!("Which now?");
    board.store(move |s| s.push(&role(), "q", corrected, Some(1)).unwrap());
    assert!(!opens(&board, &first), "after a correction");
    let second = board.frame("q", 2);
    assert_ne!(first, second);
    assert_eq!(board.frame("q", 2), second, "a page that is loaded again");

    // An ask that has ended still shows, in the archive too.
    board.store(|s| s.withdraw(&role(), "q", 2, "moot").unwrap());
    assert!(opens(&board, &second), "after its end");

    board.start();
    assert!(!opens(&board, &second), "after a restart");
    let third = board.frame("q", 2);
    board.access().sign_out(&board.owner.sign_in).unwrap();
    assert!(!opens(&board, &third), "after signing out");

    let key = board.owner.key.reveal().to_owned();
    let sign_in = board.access().sign_in(&key).unwrap().unwrap();
    board.owner.sign_in = sign_in.reveal().to_owned();
    let fourth = board.frame("q", 2);
    assert!(opens(&board, &fourth));
    assert!(!opens(&board, &third), "another sign-in brings it back");
    board.store(|s| s.delete_now("q").unwrap());
    assert!(!opens(&board, &fourth), "after a deletion");
}

#[test]
fn no_key_is_given_for_another_ask_than_the_one_the_owner_sees() {
    let board = Served::new();
    let origin = format!("Origin: {ORIGIN}");
    let mut plain = ask(&board.files[0]);
    plain.as_object_mut().unwrap().remove("template");
    let mut draft = ask(&board.files[0]);
    draft["status"] = json!("draft");
    board.store(move |s| {
        s.push(&role(), "plain", plain, None).unwrap();
        s.push(&role(), "draft", draft, None).unwrap();
    });
    let other_ask = json!({ "for": "2026-12-20T09:00:00Z", "askVersion": 1 });
    let cases = [
        ("q", seen(7), 409, "ask_corrected"),
        ("q", other_ask, 409, "stale"),
        ("q", json!({ "for": T1 }), 400, "malformed"),
        ("plain", seen(1), 422, "invalid"),
        ("draft", seen(1), 404, "not_found"),
        ("nobody", seen(1), 404, "not_found"),
    ];
    for (id, body, status, code) in cases {
        let refused = board.ask_for(id, &[&origin], &body);
        assert_refused(&refused, status, code, &format!("{id} {body}"));
    }
    let nowhere = board.ask_for("q", &[], &seen(1));
    assert_refused(&nowhere, 400, "malformed", "no origin to put in the policy");
    let foreign = board.ask_for("q", &[&origin, "Sec-Fetch-Site: same-site"], &seen(1));
    assert_refused(&foreign, 403, "foreign", "a page on another port");
    for bad in [
        "null",
        "https://evil.example",
        "https://localhost; script-src *",
    ] {
        // Without a body: the address check comes before it is read.
        let headers = [&*board.owner.header(), &format!("Origin: {bad}")];
        let refused = reply(open(board.addr(), "POST /api/asks/q/frame", &headers));
        assert_eq!(refused.0, 403, "{bad}");
    }

    // As after an import from a board that has other templates.
    board.store(|s| {
        let old = std::mem::replace(s, Store::open_in_memory().unwrap());
        *s = old.with_templates(one_template("others", &json!({})));
    });
    let unknown = board.ask_for("q", &[&origin], &seen(1));
    assert_refused(&unknown, 422, "unknown_template", "a template that is gone");
}

#[test]
fn of_too_many_keys_the_oldest_goes() {
    let board = Served::new();
    let first = board.frame("q", 1);
    for n in 0..256 {
        let origin = format!("Origin: http://localhost:{}", 20_000 + n);
        assert_eq!(board.ask_for("q", &[&origin], &seen(1)).0, 200);
    }
    assert_eq!(board.get(&first, &[]).0, 404);
}

/// The page takes the code of our own templates at its word. A file that an agent saved is none of them, whatever it
/// is called.
#[test]
fn a_saved_template_is_shown_in_the_version_of_its_ask_and_is_never_ours() {
    let board = Served::new();
    let origin = format!("Origin: {ORIGIN}");
    let file = board.files[0].clone();
    board.store(move |s| {
        let save = |s: &mut Store, name: &str, title: &str, version| {
            let html = template_file(title, &json!({}));
            save_template(s, &role(), name, &html, version).unwrap();
        };
        let named = |name: &str| {
            let mut doc = ask(&file);
            doc["template"] = json!(name);
            doc
        };
        s.push(&role(), "ours", named("gallery"), None).unwrap();
        save(s, "gallery", "First", Some(0));
        s.push(&role(), "saved", named("gallery"), None).unwrap();
        save(s, "gallery", "Second", Some(1));
        remove_template(s, &role(), "gallery", 2).unwrap();
    });
    let shown = |id: &str| {
        let made = board.ask_for(id, &[&origin], &seen(1)).2;
        let url = made["url"].as_str().unwrap().to_owned();
        (made["ours"] == true, board.get(&url, &[]).2, url)
    };
    let (ours, html, _) = shown("ours");
    assert!(ours && !html.contains("<title>First"));
    let (ours, html, url) = shown("saved");
    assert!(!ours && html.contains("<title>First</title>"), "{ours}");
    // Its files come by the same key.
    let rows = board.files[0].replace("/_blob/", &url);
    assert_eq!(board.get(&rows, &[]).0, 200);
}

/// Saving refuses it, so it has come in an archive. The page puts the reason into the box for a broken template.
#[test]
fn a_template_for_a_newer_interface_is_not_run() {
    let dir = temp_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("board.db");
    let mut s = Store::open(&db).unwrap();
    save_template(
        &mut s,
        &role(),
        "later",
        &template_file("Later", &json!({})),
        None,
    )
    .unwrap();
    let mut doc = ask("none");
    doc["template"] = json!("later");
    s.push(&role(), "q", doc, None).unwrap();
    drop(s);
    let raw = rusqlite::Connection::open(&db).unwrap();
    raw.execute_batch(
        "update templates set html = replace(html, 'content=\"1\"', 'content=\"3\"')",
    )
    .unwrap();
    drop(raw);
    let board = Served::new();
    let store = Store::open(&db).unwrap();
    board.store(move |s| *s = store);
    let (_, _, html) = board.get(&board.frame("q", 1), &[]);
    assert!(html.contains("\"tooNew\":3"), "{html}");
    assert!(!html.contains("<title>Later"), "it would run");
    std::fs::remove_dir_all(&dir).unwrap();
}
