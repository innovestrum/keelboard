//! Export and import (ADR-0006): a board survives the trip whole, a running board can be exported,
//! and an import either finishes or leaves nothing that looks like a board. At the end the backups the
//! binary makes by itself (ADR-0013); when they are made and removed is tested in `src/backup.rs`.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use keelboard::archive::{export, import};
use keelboard::blobs::OPAQUE;
use keelboard::{
    AnswerIn, ArchiveError, BlobId, Error, Event, Prepared, Problem, ProblemWhen, Relayed, Role,
    Store, Versioned,
};
use serde_json::{json, Value};

mod common;
#[path = "common/template.rs"]
mod template;
use template::{one_template, remove_template, save_template, template_file};

static ENG: LazyLock<Role> = LazyLock::new(|| Role::new("engineering").unwrap());
static PROD: LazyLock<Role> = LazyLock::new(|| Role::new("product").unwrap());
const T1: &str = "2026-12-21T09:00:00Z";
const QUOTA: u64 = 1 << 20;

/// A fresh directory per test, removed when it passes.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("keelboard-archive-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// A store in the data dir `name`.
    fn board(&self, name: &str) -> Store {
        std::fs::create_dir_all(self.at(name)).unwrap();
        Store::open(self.at(name).join("board.db")).unwrap()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// Runs on the way out of a failed test too, so it fails instead of leaving a thread or process.
struct OnDrop<F: FnMut()>(F);

impl<F: FnMut()> Drop for OnDrop<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

fn ask(role: &Role, image: Option<BlobId>) -> Value {
    let mut ask = json!({
        "title": "Pick one", "question": "Which ships?", "status": "open",
        "createdAt": T1, "role": role.as_str(), "context": ["Two are ready."],
        "options": [{ "key": "a", "label": "A" }, { "key": "b", "label": "B" }],
        "recommended": "a", "data": { "issue": 118, "failedOrders": [{ "order": 5012 }] }
    });
    if let Some(blob) = image {
        ask["files"] = json!([{ "name": "x", "url": blob.url() }]);
    }
    ask
}

fn answer(choice: &str) -> AnswerIn {
    AnswerIn {
        choice: Some(choice.into()),
        choices: None,
        note: "so said the owner".into(),
        for_created_at: T1.into(),
        ask_version: 1,
        prepared: None,
        auth: None,
        via: None,
    }
}

/// Every kind of row: asks open, answered, settled, reopened, withdrawn, replaced, removed, an acknowledged
/// removal, a draft, one that is gone and one with a relayed answer, in both roles, and blobs.
fn fill(s: &mut Store) {
    let shown = s.put_blob(b"shown", "image/png").unwrap();
    s.put_blob(b"<svg/>", "image/svg+xml").unwrap();
    s.push(&ENG, "q1-1", ask(&ENG, Some(shown.id)), None)
        .unwrap();
    s.push(&PROD, "q1-2", ask(&PROD, None), None).unwrap();
    s.push(&ENG, "q2-1", ask(&ENG, None), None).unwrap();
    s.push(&ENG, "q2-2", ask(&ENG, None), None).unwrap();
    s.push(&ENG, "q3-1", ask(&ENG, None), None).unwrap();
    s.answer_ask("q1-1", answer("a")).unwrap();
    s.answer_ask("q1-1", answer("b")).unwrap();
    s.answer_ask("q2-1", answer("a")).unwrap();
    s.settle(&ENG, "q2-1", Some(1), Some("docs/log.md"))
        .unwrap();
    s.remove("q2-2", None).unwrap();
    s.withdraw(&ENG, "q3-1", 1, "moot").unwrap();
    s.delete_now("q3-1").unwrap();
    for id in ["q4-1", "q4-2", "q4-3"] {
        s.push(&PROD, id, ask(&PROD, None), None).unwrap();
    }
    s.withdraw(&PROD, "q4-1", 1, "moot").unwrap();
    s.remove("q4-2", None).unwrap();
    s.settle(&PROD, "q4-2", None, None).unwrap();
    s.answer_ask("q4-3", answer("a")).unwrap();
    s.settle(&PROD, "q4-3", Some(1), None).unwrap();
    s.reopen("q4-3").unwrap();
    let mut draft = ask(&PROD, None);
    draft["status"] = json!("draft");
    s.push(&PROD, "q5-1", draft, None).unwrap();
    s.push(&PROD, "q5-2", ask(&PROD, None), None).unwrap();
    let mut newer = ask(&PROD, None);
    newer["replaces"] = json!("q5-2");
    s.push(&PROD, "q5-3", newer, None).unwrap();
    s.push(&ENG, "q6-1", ask(&ENG, None), None).unwrap();
    let relayed = Relayed {
        id: "q6-1".into(),
        version: 1,
        choice: Some("a".into()),
        link: Some("https://chat.example/7".into()),
        ..Relayed::default()
    };
    s.relay(&ENG, relayed).unwrap();
}

type Contents = (
    Vec<Versioned>,
    Vec<Option<Versioned>>,
    Vec<Event>,
    Vec<(keelboard::BlobMeta, Vec<u8>)>,
);

/// Everything a client can read.
fn contents(s: &Store) -> Contents {
    let asks = s.list(None, None).unwrap();
    let answers = asks.iter().map(|a| s.answer(&a.id).unwrap()).collect();
    let blobs = s.blobs().unwrap().into_iter();
    let blobs = blobs.map(|m| (m.clone(), s.blob(m.id).unwrap().unwrap().bytes));
    (
        asks,
        answers,
        s.events_since(0, 10_000).unwrap(),
        blobs.collect(),
    )
}

fn entries(dir: &Path) -> Vec<String> {
    let Ok(dir) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    dir.map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect()
}

fn sql(file: &Path, sql: &str) {
    let conn = rusqlite::Connection::open(file).unwrap();
    conn.execute_batch(sql).unwrap();
}

/// An archive of a filled board.
fn archive(dir: &Dir) -> PathBuf {
    let mut s = dir.board("source");
    fill(&mut s);
    let file = dir.at("archive");
    export(&dir.at("source"), &file).unwrap();
    file
}

#[test]
fn a_round_trip_restores_every_ask_answer_event_and_blob_and_goes_on_from_the_same_cursor() {
    let dir = Dir::new();
    // Still open while it is exported, as a running server's store is.
    let mut from = dir.board("source");
    fill(&mut from);
    let exported = export(&dir.at("source"), &dir.at("archive")).unwrap();
    assert_eq!(exported.damaged, []);
    let imported = import(&dir.at("fresh"), QUOTA, &dir.at("archive")).unwrap();
    assert_eq!(imported, exported.summary);

    let mut to = dir.board("fresh");
    let (want, got) = (contents(&from), contents(&to));
    assert_eq!(want.2.len(), 27);
    assert_eq!(imported.cursor, want.2.last().unwrap().seq);
    assert_eq!(got, want);
    for s in [&mut from, &mut to] {
        // The states go on too: what is gone stays gone, and a lock holds.
        let used = s.push(&ENG, "q3-1", ask(&ENG, None), None);
        assert!(matches!(used, Err(Error::IdUsed(_))), "{used:?}");
        let locked = s.settle(&ENG, "q2-1", Some(1), None);
        assert!(matches!(locked, Err(Error::AlreadySettled { .. })));
        let reopened = s.settle(&PROD, "q4-3", Some(1), None);
        assert!(matches!(reopened, Err(Error::NotAnswered(_))));
        s.push(&ENG, "q9-1", ask(&ENG, None), None).unwrap();
        let next = s.events_since(imported.cursor, 10).unwrap();
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].seq, imported.cursor + 1);
    }
}

/// A data dir under `SMOKE_DIR`, the directory `.github/scripts/container_smoke.sh` works in.
fn smoke_board(name: &str) -> Store {
    let work = std::env::var_os("SMOKE_DIR").expect("container_smoke.sh sets SMOKE_DIR");
    let dir = PathBuf::from(work).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    Store::open(dir.join("board.db")).unwrap()
}

/// The two ends of the container round trip; the script exports and imports in between.
#[test]
#[ignore = "a step of .github/scripts/container_smoke.sh"]
fn container_smoke_seeds_a_board() {
    let mut s = smoke_board("seeded");
    fill(&mut s);
    s.shutdown().unwrap();
}

#[test]
#[ignore = "a step of .github/scripts/container_smoke.sh"]
fn container_smoke_restored_the_seeded_board() {
    let (want, got) = (smoke_board("seeded"), smoke_board("restored"));
    assert_eq!(contents(&got), contents(&want));
}

#[test]
fn an_export_under_concurrent_writes_is_one_consistent_moment() {
    let dir = Dir::new();
    // Room for a few blobs, so puts keep rotating while exports run.
    let mut s = dir.board("live").with_blob_quota(4096 * 4);
    s.put_blob(&[0; 4096], "image/png").unwrap();
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let _stop = OnDrop(|| stop.store(true, Ordering::SeqCst));
        scope.spawn(|| {
            for n in 1.. {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let blob = s.put_blob(&[1; 4096], "image/png").unwrap();
                s.push(&ENG, &format!("q{n}-1"), ask(&ENG, Some(blob.id)), None)
                    .unwrap();
                if n > 2 {
                    let id = format!("q{}-1", n - 2);
                    s.withdraw(&ENG, &id, 1, "moot").unwrap();
                    if n % 2 == 0 {
                        s.delete_now(&id).unwrap();
                    }
                }
            }
        });
        for i in 0..10 {
            let (file, to) = (dir.at(&format!("a{i}")), format!("to{i}"));
            let exported = export(&dir.at("live"), &file).unwrap();
            assert_eq!(exported.damaged, [], "a rotated blob reported as damage");
            import(&dir.at(&to), QUOTA, &file).unwrap();
            let (asks, _, events, _) = contents(&dir.board(&to));
            let logged = |kind: &str| events.iter().filter(|e| e.kind == kind).count();
            let left = logged("ask.pushed") - logged("ask.deleted");
            assert_eq!(asks.len(), left, "asks and their events disagree");
            let restored = dir.board(&to);
            for ask in asks.iter().filter(|a| a.doc["status"] == "open") {
                let url = ask.doc["files"][0]["url"].as_str().unwrap();
                let id = BlobId::from_url(url).unwrap();
                assert!(
                    restored.blob(id).unwrap().is_some(),
                    "{} lost {url}",
                    ask.id
                );
            }
        }
    });
}

/// An export's read holds SQLite's write lock for a moment when it catches a commit halfway. Here
/// another connection holds it on purpose, and longer, as each kind of write begins.
#[test]
fn a_write_waits_for_a_lock_an_export_holds_for_a_moment() {
    type Write = fn(&mut Store) -> keelboard::Result<()>;
    let writes: [(&str, Write); 9] = [
        ("put", |s| s.put_blob(b"x", "image/png").map(drop)),
        ("push", |s| {
            s.push(&ENG, "q1-1", ask(&ENG, None), None).map(drop)
        }),
        ("answer", |s| s.answer_ask("q1-1", answer("a")).map(drop)),
        ("settle", |s| {
            s.settle(&ENG, "q1-1", Some(1), None).map(drop)
        }),
        ("reopen", |s| s.reopen("q1-1").map(drop)),
        ("remove", |s| s.remove("q1-1", None).map(drop)),
        ("acknowledge", |s| {
            s.settle(&ENG, "q1-1", None, None).map(drop)
        }),
        ("delete", |s| s.delete_now("q1-1")),
        ("expire", |s| s.expire().map(drop)),
    ];
    let dir = Dir::new();
    let mut s = dir.board("live");
    let mut other = rusqlite::Connection::open(dir.at("live/board.db")).unwrap();
    let begin = std::sync::Barrier::new(2);
    for (name, write) in writes {
        let lock = other
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .unwrap();
        std::thread::scope(|scope| {
            let writer = scope.spawn(|| {
                begin.wait();
                write(&mut s)
            });
            begin.wait();
            std::thread::sleep(Duration::from_millis(100));
            lock.rollback().unwrap();
            let written = writer.join().unwrap();
            assert!(written.is_ok(), "{name}: {written:?}");
        });
    }
}

#[test]
fn an_export_leaves_the_live_data_dir_alone() {
    let dir = Dir::new();
    let mut s = dir.board("live");
    fill(&mut s);
    // What a put has on disk before its row commits; reconciling now would lose the blob.
    let blobs = dir.at("live/blobs");
    let in_flight = "0123456789abcdef0123456789abcdef";
    std::fs::write(blobs.join(in_flight), b"renamed").unwrap();
    std::fs::write(blobs.join(format!(".{in_flight}.tmp")), b"half").unwrap();
    let before = entries(&blobs);
    let exported = export(&dir.at("live"), &dir.at("archive")).unwrap();
    assert_eq!(exported.summary.blobs, 2);
    assert_eq!(entries(&blobs), before);
}

#[test]
fn a_blob_missing_or_damaged_on_the_volume_is_named_and_the_rest_exported() {
    let dir = Dir::new();
    let mut s = dir.board("live");
    let put = |s: &mut Store, b: &[u8]| s.put_blob(b, "image/png").unwrap().id;
    let (gone, cut, whole) = (
        put(&mut s, b"one"),
        put(&mut s, b"two"),
        put(&mut s, b"three"),
    );
    s.push(&ENG, "q1-1", ask(&ENG, Some(gone)), None).unwrap();
    std::fs::remove_file(dir.at("live/blobs").join(gone.to_string())).unwrap();
    std::fs::write(dir.at("live/blobs").join(cut.to_string()), b"t").unwrap();
    let exported = export(&dir.at("live"), &dir.at("archive")).unwrap();
    assert_eq!(exported.damaged, [gone, cut]);
    import(&dir.at("to"), QUOTA, &dir.at("archive")).unwrap();
    let blobs = dir.board("to").blobs().unwrap();
    assert_eq!(blobs.iter().map(|b| b.id).collect::<Vec<_>>(), [whole]);
}

#[test]
fn an_export_never_overwrites_and_never_creates_a_board() {
    let dir = Dir::new();
    dir.board("live");
    std::fs::write(dir.at("taken"), b"last week's").unwrap();
    assert!(matches!(
        export(&dir.at("live"), &dir.at("taken")),
        Err(ArchiveError::Exists(_))
    ));
    assert_eq!(std::fs::read(dir.at("taken")).unwrap(), b"last week's");
    std::fs::create_dir(dir.at("empty")).unwrap();
    assert!(matches!(
        export(&dir.at("empty"), &dir.at("out")),
        Err(ArchiveError::NoBoard(_))
    ));
    assert_eq!(entries(&dir.at("empty")), Vec::<String>::new());
    assert!(!dir.at("out").exists());
}

/// `schema` is what the source board is at; the archive carries it on.
fn old_archive(dir: &Dir, schema: i64) -> PathBuf {
    let old = dir.at("old");
    match schema {
        3 => common::schema_3_board(&old),
        5 => common::schema_5_board(&old),
        6 => common::schema_6_board(&old),
        7 => common::schema_7_board(&old),
        10 => common::schema_10_board(&old),
        4 => {
            // Migration 5 changed no data: only a draft tells the two schemas apart.
            common::schema_5_board(&old);
            // Over what a push takes now; from before that limit it has to come through.
            let long =
                "update asks set doc = json_set(doc, '$.context', json_array(printf('%.*c', 20000, 'x')))";
            let long = format!(
                "delete from asks where status = 'draft'; {long}; pragma user_version = 4;"
            );
            sql(&old.join("board.db"), &long);
        }
        _ => common::schema_2_board(&old),
    }
    let db = old.join("board.db");
    if schema == 1 {
        sql(&db, "drop table blobs; pragma user_version = 1;");
        std::fs::remove_dir_all(old.join("blobs")).unwrap();
    }
    export(&old, &dir.at("archive")).unwrap();
    let left: i64 = rusqlite::Connection::open(&db)
        .unwrap()
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(left, schema, "the export migrated a live board");
    assert_eq!(old.join("blobs").exists(), schema > 1);
    dir.at("archive")
}

#[test]
fn an_older_board_is_exported_as_it_is_and_migrated_by_the_import() {
    for (schema, id) in [
        (1, "q7-2"),
        (2, "q7-2"),
        (3, "closed"),
        (4, "open"),
        (5, "open"),
        (6, "open"),
        (7, "open"),
        (10, "garden-shop:q"),
    ] {
        let dir = Dir::new();
        let file = old_archive(&dir, schema);
        import(&dir.at("to"), QUOTA, &file).unwrap();
        // The same board as when the server migrates the database itself.
        assert_eq!(contents(&dir.board("to")), contents(&dir.board("old")));
        let mut to = dir.board("to");
        let ask = to.ask(id).unwrap().unwrap().doc;
        match schema {
            6 => assert_eq!(ask["template"], "table"),
            7 => assert_eq!(ask["options"][1]["label"], "The shop"),
            10 => assert_eq!(ask["templateVersion"], 1),
            4 | 5 => assert_eq!(ask["data"]["beds"], 7),
            _ => assert_eq!(ask["data"]["issue"], 7),
        }
        assert_eq!(ask["status"], "open");
        to.put_blob(b"x", "image/png").unwrap();
    }
}

/// An ask that names a template, what that made for its answer, and what went wrong in it.
#[test]
fn an_archive_carries_what_templates_brought() {
    let dir = Dir::new();
    let templates = one_template("beds", &json!({}));
    let mut s = dir.board("from").with_templates(templates);
    let photo = s.put_blob(b"photo", "image/png").unwrap();
    let mut doc = ask(&ENG, None);
    doc["template"] = json!("beds");
    doc["data"] = json!({ "beds": [{ "photo": photo.id.url() }] });
    s.push(&ENG, "q", doc, None).unwrap();
    let prepared = Prepared {
        words: "Only the north bed.".into(),
        data: json!({ "north": true }).as_object().unwrap().clone(),
        words_for: Some("a".into()),
        template: Some("beds".into()),
        made_for: Some(1),
    };
    let given = AnswerIn {
        prepared: Some(prepared),
        ..answer("a")
    };
    s.answer_ask("q", given).unwrap();
    let problem = Problem {
        what: "x is not a function".into(),
        line: None,
        when: ProblemWhen::InUse,
    };
    s.note_problem("q", T1, 1, problem).unwrap();
    let before = (contents(&s), s.problems("q").unwrap());
    assert!(before.1.is_some());
    drop(s);
    export(&dir.at("from"), &dir.at("archive")).unwrap();
    import(&dir.at("to"), QUOTA, &dir.at("archive")).unwrap();
    // On a board that doesn't have the template.
    let to = dir.board("to");
    assert_eq!((contents(&to), to.problems("q").unwrap()), before);
    assert_eq!(to.blob(photo.id).unwrap().unwrap().bytes, b"photo");

    sql(&dir.at("archive"), "update problems set seen = '[{]'");
    let broken = import(&dir.at("broken"), QUOTA, &dir.at("archive"));
    assert!(
        matches!(broken, Err(ArchiveError::Damaged(_))),
        "{broken:?}"
    );
}

/// Both versions that something on the board needs, and which ask and answer needs which.
#[test]
fn an_archive_carries_the_templates_with_their_versions() {
    let dir = Dir::new();
    let seats = |title: &str| template_file(title, &json!({ "rows": [] }));
    let mut s = dir.board("from");
    save_template(&mut s, &ENG, "seats", &seats("First"), None).unwrap();
    let mut doc = ask(&ENG, None);
    doc["template"] = json!("seats");
    s.push(&ENG, "old", doc.clone(), None).unwrap();
    let prepared = Prepared {
        words: "Only row 1.".into(),
        template: Some("seats".into()),
        ..Prepared::default()
    };
    let given = AnswerIn {
        prepared: Some(prepared),
        ..answer("a")
    };
    s.answer_ask("old", given).unwrap();
    save_template(&mut s, &PROD, "seats", &seats("Second"), Some(1)).unwrap();
    s.push(&ENG, "new", doc.clone(), None).unwrap();
    save_template(&mut s, &ENG, "gone", &seats("Gone"), None).unwrap();
    remove_template(&mut s, &ENG, "gone", 1).unwrap();
    let state = |s: &Store| {
        let files = [1, 2].map(|n| s.template(&ENG, "seats", Some(n)).unwrap());
        let shown = ["old", "new"].map(|id| s.framed(id, T1, 1).unwrap());
        (contents(s), s.templates(&ENG).unwrap(), files, shown)
    };
    let before = state(&s);
    assert_eq!(before.2[0].html, before.3[0].1);
    assert_eq!(
        s.answer("old").unwrap().unwrap().doc["template"]["version"],
        1
    );
    drop(s);
    export(&dir.at("from"), &dir.at("archive")).unwrap();
    import(&dir.at("to"), QUOTA, &dir.at("archive")).unwrap();
    let mut to = dir.board("to");
    assert_eq!(state(&to), before);
    // It goes on where the other board was.
    assert_eq!(
        save_template(&mut to, &ENG, "seats", &seats("Third"), Some(2)).unwrap(),
        3
    );
    assert_eq!(
        save_template(&mut to, &ENG, "gone", &seats("Gone"), None).unwrap(),
        2
    );

    // Written for a board that is newer: it comes along, and the page says why it shows nothing.
    let file = dir.at("archive");
    sql(
        &file,
        "update templates set html = replace(html, 'content=\"1\"', 'content=\"9\"')",
    );
    import(&dir.at("newer"), QUOTA, &file).unwrap();
    let newer = dir.board("newer").templates(&ENG).unwrap();
    assert_eq!(newer.last().unwrap().interface, 9);
    for (n, broken) in [
        "update templates set html = '<title>x</title>' where version = 1",
        "update templates set html = x'ff00'",
        "update templates set name = '../x' where version = 2",
        "update templates set version = 0 where version = 1",
    ]
    .iter()
    .enumerate()
    {
        let bad = dir.at("bad");
        std::fs::copy(&file, &bad).unwrap();
        sql(&bad, broken);
        let refused = import(&dir.at(&format!("bad{n}")), QUOTA, &bad);
        assert!(
            matches!(refused, Err(ArchiveError::Damaged(_))),
            "{broken}: {refused:?}"
        );
    }
}

/// SQLite reads all of these as JSON except the first, so only a check before the migration tells.
#[test]
fn an_older_archive_with_a_broken_ask_or_answer_is_damaged() {
    let dir = Dir::new();
    let good = old_archive(&dir, 2);
    let mut targets = (0..).map(|n| dir.at(&format!("to{n}")));
    for table in ["asks", "answers"] {
        for doc in ["'{'", "x'7b7d'", "x'0c'", "'{a: 1}'", "'{\"a\": 1,}'"] {
            let bad = dir.at("bad");
            std::fs::copy(&good, &bad).unwrap();
            sql(
                &bad,
                &format!("update {table} set doc = {doc} where id = 'q7-1';"),
            );
            let to = targets.next().unwrap();
            let refused = import(&to, QUOTA, &bad);
            assert!(
                matches!(refused, Err(ArchiveError::Damaged(_))),
                "{table} {doc}: {refused:?}"
            );
            assert_eq!(entries(&to), Vec::<String>::new());
        }
    }
}

#[test]
fn a_newer_schema_is_refused_on_both_sides() {
    let dir = Dir::new();
    let file = archive(&dir);
    sql(&file, "pragma user_version = 99;");
    assert!(matches!(
        import(&dir.at("to"), QUOTA, &file),
        Err(ArchiveError::NewerSchema { found: 99, .. })
    ));
    sql(&dir.at("source/board.db"), "pragma user_version = 99;");
    assert!(matches!(
        export(&dir.at("source"), &dir.at("out")),
        Err(ArchiveError::NewerSchema { found: 99, .. })
    ));
    assert!(!dir.at("out").exists());
}

#[test]
fn an_import_into_anything_but_an_empty_dir_is_refused_and_changes_nothing() {
    let dir = Dir::new();
    let file = archive(&dir);
    let mut live = dir.board("live");
    live.push(&ENG, "q5-1", ask(&ENG, None), None).unwrap();
    let before = contents(&live);
    drop(live);
    std::fs::create_dir_all(dir.at("other")).unwrap();
    std::fs::write(dir.at("other/notes.txt"), b"mine").unwrap();
    // A kill between the last rename and the cleanup: the board is complete.
    std::fs::create_dir_all(dir.at("live/.import")).unwrap();
    for name in ["live", "other"] {
        assert!(matches!(
            import(&dir.at(name), QUOTA, &file),
            Err(ArchiveError::NotEmpty { .. })
        ));
    }
    assert_eq!(contents(&dir.board("live")), before);
    assert_eq!(entries(&dir.at("other")), ["notes.txt"]);
    // A fresh ext volume.
    std::fs::create_dir_all(dir.at("ext/lost+found")).unwrap();
    import(&dir.at("ext"), QUOTA, &file).unwrap();
}

#[test]
fn a_file_that_is_not_an_archive_is_told_apart() {
    let dir = Dir::new();
    archive(&dir);
    std::fs::write(dir.at("text"), "x".repeat(4096)).unwrap();
    std::fs::write(dir.at("short"), "SQLite format 3\0").unwrap();
    for file in ["text", "short", "source", "source/board.db"] {
        assert!(
            matches!(
                import(&dir.at("to"), QUOTA, &dir.at(file)),
                Err(ArchiveError::NotAnArchive(_))
            ),
            "{file}"
        );
    }
    assert!(matches!(
        import(&dir.at("to"), QUOTA, &dir.at("absent")),
        Err(ArchiveError::File { .. })
    ));
}

/// Each edit is one an attacker or a bad disk could make; the last ones are only found once the
/// staging directory is full, so they also drive the cleanup.
#[test]
fn a_hostile_or_damaged_archive_is_refused_and_leaves_the_data_dir_empty() {
    let edits = [
        "update blobs set id = '../../evil' where rowid = 1;
         update blob_bytes set id = '../../evil' where rowid = 1;",
        "update blobs set id = upper(id) || '/' where rowid = 1;",
        "create trigger t after insert on asks begin delete from answers; end;",
        "drop table answers; create view answers as select 1 as id, 2 as version, 3 as doc;",
        "create table extra(x);",
        "alter table asks add column x;",
        "delete from blob_bytes where rowid = 1;",
        "insert into blob_bytes values('0123456789abcdef0123456789abcdef', x'00');",
        "update blob_bytes set bytes = x'00';",
        "update blob_bytes set bytes = 'text';",
        "update blobs set size = -1;",
        "update asks set doc = '{' where id = 'q1-1';",
        "update asks set doc = x'7b7d' where id = 'q1-1';",
        "update answers set doc = 'null and void';",
        "update events set payload = '' where seq = 21;",
    ];
    let dir = Dir::new();
    let good = archive(&dir);
    for edit in edits {
        let bad = dir.at("bad");
        std::fs::copy(&good, &bad).unwrap();
        sql(&bad, edit);
        let refused = import(&dir.at("to"), QUOTA, &bad);
        assert!(
            matches!(refused, Err(ArchiveError::Damaged(_))),
            "{edit}: {refused:?}"
        );
        assert_eq!(entries(&dir.at("to")), Vec::<String>::new(), "{edit}");
    }
    let whole = std::fs::read(&good).unwrap();
    std::fs::write(dir.at("cut"), &whole[..whole.len() / 2]).unwrap();
    assert!(matches!(
        import(&dir.at("to"), QUOTA, &dir.at("cut")),
        Err(ArchiveError::Damaged(_))
    ));
    assert_eq!(entries(&dir.at("to")), Vec::<String>::new());
    import(&dir.at("to"), QUOTA, &good).unwrap();
}

/// A blob whose pages loop reads back at its full size, so only the integrity check can tell; in a
/// crafted file the same loop lets a few pages claim a value of any size.
#[test]
fn an_archive_whose_pages_loop_is_refused() {
    let dir = Dir::new();
    let blob = [0xAB; 100_000];
    dir.board("source").put_blob(&blob, "image/png").unwrap();
    export(&dir.at("source"), &dir.at("archive")).unwrap();
    let mut bytes = std::fs::read(dir.at("archive")).unwrap();
    // An overflow page is the next page's number, then content.
    let looped = bytes
        .as_chunks::<4096>()
        .0
        .iter()
        .position(|page| page[4..].iter().all(|b| *b == 0xAB))
        .unwrap();
    let number = u32::try_from(looped + 1).unwrap().to_be_bytes();
    bytes[looped * 4096..][..4].copy_from_slice(&number);
    std::fs::write(dir.at("bad"), bytes).unwrap();
    let refused = import(&dir.at("to"), QUOTA, &dir.at("bad"));
    assert!(
        matches!(refused, Err(ArchiveError::Damaged(_))),
        "{refused:?}"
    );
}

#[test]
fn blobs_over_the_quota_are_refused_not_rotated() {
    let dir = Dir::new();
    let file = archive(&dir);
    assert!(matches!(
        import(&dir.at("to"), 10, &file),
        Err(ArchiveError::BlobQuota {
            size: 11,
            quota: 10
        })
    ));
    import(&dir.at("to"), 11, &file).unwrap();
}

#[test]
fn an_archive_cannot_make_a_blob_render() {
    let dir = Dir::new();
    let file = archive(&dir);
    sql(&file, "update blobs set content_type = 'text/html';");
    import(&dir.at("to"), QUOTA, &file).unwrap();
    for blob in dir.board("to").blobs().unwrap() {
        assert_eq!(blob.content_type, OPAQUE);
    }
}

// ---- the binary ----

fn keelboard(data_dir: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_keelboard"));
    cmd.args(args)
        .env_clear()
        .env("KEELBOARD_DATA_DIR", data_dir)
        .env("KEELBOARD_PORT", "0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

fn failure(out: &Output) -> String {
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    String::from_utf8(out.stderr.clone()).unwrap()
}

/// A server that must not start; killed if it does.
fn refused_start(data_dir: &Path) -> String {
    refuses_to_start(keelboard(data_dir, &[]))
}

fn refuses_to_start(mut server: Command) -> String {
    let mut child = server.spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            child.kill().unwrap();
            panic!("the server started: {server:?}");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    failure(&child.wait_with_output().unwrap())
}

#[test]
fn the_binary_exports_a_running_board_and_imports_it_but_not_under_a_server() {
    use std::io::{BufRead, BufReader};
    let dir = Dir::new();
    fill(&mut dir.board("live"));
    let mut server = keelboard(&dir.at("live"), &[]).spawn().unwrap();
    let mut line = String::new();
    let stdout = server.stdout.take().unwrap();
    let server = OnDrop(|| {
        server.kill().unwrap();
        server.wait().unwrap();
    });
    BufReader::new(stdout).read_line(&mut line).unwrap();
    assert!(line.contains("listening"), "{line}");

    let file = dir.at("archive");
    let file = file.to_str().unwrap();
    let out = keelboard(&dir.at("live"), &["export", file])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let said = String::from_utf8(out.stdout).unwrap();
    assert!(said.contains("events: 27 (cursor 27)"), "{said}");

    let live = keelboard(&dir.at("live"), &["import", file])
        .output()
        .unwrap();
    assert!(cfg!(not(unix)) || failure(&live).contains("in use by a running server"));
    // Emptied under the server, the directory is still the server's.
    for entry in entries(&dir.at("live")) {
        let path = dir.at("live").join(entry);
        let _ = std::fs::remove_file(&path).or_else(|_| std::fs::remove_dir_all(&path));
    }
    let emptied = keelboard(&dir.at("live"), &["import", file])
        .output()
        .unwrap();
    assert!(cfg!(not(unix)) || failure(&emptied).contains("in use by a running server"));
    drop(server);

    let out = keelboard(&dir.at("fresh"), &["import", file])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(contents(&dir.board("fresh")).2.len(), 27);
}

#[cfg(unix)]
#[test]
fn a_server_does_not_start_while_an_import_runs() {
    let dir = Dir::new();
    let held = std::fs::File::open(&dir.0).unwrap();
    held.try_lock().unwrap();
    assert!(refused_start(&dir.0).contains("is running"));
}

/// A real SIGKILL while blobs are being written: enough of them that the import can't finish first.
#[test]
fn a_killed_import_is_no_board_to_the_server_and_the_next_import_clears_it() {
    let dir = Dir::new();
    let good = archive(&dir);
    let big = dir.at("big");
    std::fs::copy(&good, &big).unwrap();
    sql(
        &big,
        "with recursive n(i) as (select 1 union all select i + 1 from n where i < 50000)
         insert into blobs select printf('%032x', i), 'image/png', 1, 'x' from n;
         insert into blob_bytes select id, x'00' from blobs where stored_at = 'x';",
    );
    let to = dir.at("to");
    let mut child = keelboard(&to, &["import", big.to_str().unwrap()])
        .spawn()
        .unwrap();
    while entries(&to.join(".import/blobs")).is_empty() {
        assert!(
            child.try_wait().unwrap().is_none(),
            "the import ended early"
        );
    }
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(entries(&to), [".import"]);
    assert!(refused_start(&to).contains("did not finish"));

    import(&to, QUOTA, &good).unwrap();
    assert_eq!(contents(&dir.board("to")), contents(&dir.board("source")));
}

/// The other place a kill can land: the blobs are renamed, the database isn't yet.
#[test]
fn an_import_killed_between_its_renames_is_cleared_too() {
    let dir = Dir::new();
    let good = archive(&dir);
    let to = dir.at("to");
    import(&to, QUOTA, &good).unwrap();
    std::fs::create_dir(to.join(".import")).unwrap();
    std::fs::rename(to.join("board.db"), to.join(".import/board.db")).unwrap();
    std::fs::write(to.join("blobs/0123456789abcdef0123456789abcdef"), b"x").unwrap();
    assert!(refused_start(&to).contains("did not finish"));
    import(&to, QUOTA, &good).unwrap();
    assert_eq!(contents(&dir.board("to")), contents(&dir.board("source")));
    let mut files = entries(&to);
    files.retain(|f| !f.starts_with("board.db"));
    assert_eq!(files, ["blobs"]);
}

#[test]
fn a_bad_command_line_prints_the_usage_and_exits_2() {
    let dir = Dir::new();
    for args in [&["exprot", "x"][..], &["export"], &["import", "a", "b"]] {
        let out = keelboard(&dir.0, args).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(String::from_utf8(out.stderr).unwrap().contains("usage:"));
    }
    assert_eq!(entries(&dir.0), Vec::<String>::new());
}

// ---- the backups a running board makes by itself ----

/// The whole backups in `dir`, oldest first; what is still being written has another name.
fn backups(dir: &Path) -> Vec<PathBuf> {
    let mut names = entries(dir);
    names.retain(|n| n.starts_with("board-"));
    names.sort_unstable();
    names.iter().map(|n| dir.join(n)).collect()
}

/// Runs the server until `done`, then ends it with `signal` and returns what it printed.
fn serve_until(mut server: Command, signal: &str, mut done: impl FnMut() -> bool) -> Output {
    let mut child = server.spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done() {
        let ended = child.try_wait().unwrap();
        if ended.is_some() || Instant::now() > deadline {
            let _ = child.kill();
            panic!("ended: {ended:?}, {:?}", child.wait_with_output());
        }
    }
    let kill = Command::new("kill")
        .args([signal, &child.id().to_string()])
        .status();
    assert!(kill.unwrap().success());
    child.wait_with_output().unwrap()
}

/// A board that takes a while to copy: 48 MiB of pictures.
fn big_board(dir: &Dir) -> Contents {
    let mut s = dir.board("live");
    fill(&mut s);
    for n in 0..48 {
        s.put_blob(&vec![n; 1 << 20], "image/png").unwrap();
    }
    contents(&s)
}

/// Step 3's exit: nobody asked for this backup, and it is the whole board.
#[cfg(unix)]
#[test]
fn a_backup_the_board_made_by_itself_restores_it() {
    let dir = Dir::new();
    fill(&mut dir.board("live"));
    let made = dir.at("live/backups");
    let server = keelboard(&dir.at("live"), &[]);
    let out = serve_until(server, "-TERM", || !backups(&made).is_empty());
    assert!(out.status.success(), "{out:?}");
    let newest = backups(&made).pop().unwrap();

    let listed = keelboard(&dir.at("live"), &["backups"]).output().unwrap();
    assert!(listed.status.success(), "{listed:?}");
    let listed = String::from_utf8(listed.stdout).unwrap();
    let name = newest.file_name().unwrap().to_str().unwrap();
    assert!(listed.contains(&format!("{name}\tcursor 27")), "{listed}");

    let newest = newest.to_str().unwrap();
    let restored = keelboard(&dir.at("fresh"), &["import", newest]).output();
    assert!(restored.unwrap().status.success());
    let mut fresh = dir.board("fresh");
    assert_eq!(contents(&fresh), contents(&dir.board("live")));
    fresh.push(&ENG, "q9-1", ask(&ENG, None), None).unwrap();
    assert_eq!(fresh.cursor().unwrap(), 28);
}

#[cfg(unix)]
#[test]
fn a_backup_killed_halfway_is_none_and_the_next_start_makes_a_whole_one() {
    let dir = Dir::new();
    let want = big_board(&dir);
    let made = dir.at("live/backups");
    let server = keelboard(&dir.at("live"), &[]);
    serve_until(server, "-KILL", || !entries(&made).is_empty());
    let left = entries(&made);
    assert!(left.iter().all(|n| n.starts_with('.')), "{left:?}");

    let server = keelboard(&dir.at("live"), &[]);
    serve_until(server, "-TERM", || !backups(&made).is_empty());
    import(&dir.at("to"), 1 << 30, &backups(&made)[0]).unwrap();
    assert_eq!(contents(&dir.board("to")), want);
}

/// `docker stop` in the middle of a backup.
#[cfg(unix)]
#[test]
fn a_stop_lets_a_running_backup_finish_and_closes_the_store() {
    let dir = Dir::new();
    big_board(&dir);
    let made = dir.at("live/backups");
    let server = keelboard(&dir.at("live"), &[]);
    let out = serve_until(server, "-TERM", || !entries(&made).is_empty());
    assert!(out.status.success(), "{out:?}");
    assert!(!dir.at("live/board.db-wal").exists(), "{out:?}");
    assert_eq!(entries(&made).len(), 1);
    import(&dir.at("to"), 1 << 30, &backups(&made)[0]).unwrap();
}

/// A target that takes no more than half a megabyte or so of the backup: the shell's limit on the size
/// of a file.
#[cfg(unix)]
#[test]
fn a_target_that_fills_up_costs_the_backup_not_the_board_and_the_command_says_so() {
    let dir = Dir::new();
    let mut s = dir
        .board("live")
        .with_clock(|| "2026-01-01T00:00:00.000Z".into());
    s.push(&ENG, "q1-1", ask(&ENG, None), None).unwrap();
    s.shutdown().unwrap();
    let (live, target) = (dir.at("live"), dir.at("target"));
    std::fs::create_dir(&target).unwrap();
    let with_target = |mut cmd: Command| {
        cmd.env("KEELBOARD_BACKUP_DIR", &target);
        cmd
    };
    serve_until(with_target(keelboard(&live, &[])), "-TERM", || {
        !backups(&target).is_empty()
    });
    let whole = backups(&target);

    // The one that is there counts as made long ago, and the board has moved on.
    let old = "board-20260101T000000Z.keelboard";
    std::fs::rename(&whole[0], target.join(old)).unwrap();
    let mut s = dir
        .board("live")
        .with_clock(|| "2026-01-02T00:00:00.000Z".into());
    let picture = s.put_blob(&[1; 4 << 20], "image/png").unwrap().id;
    s.push(&ENG, "q1-2", ask(&ENG, Some(picture)), None)
        .unwrap();
    s.shutdown().unwrap();
    let log = dir.at("log");
    let mut limited = with_target(Command::new("sh"));
    let run = "trap '' XFSZ; ulimit -f 1000; exec \"$0\"";
    limited
        .args(["-c", run, env!("CARGO_BIN_EXE_keelboard")])
        .env("KEELBOARD_DATA_DIR", &live)
        .env("KEELBOARD_PORT", "0")
        .stdout(Stdio::piped())
        .stderr(std::fs::File::create(&log).unwrap());
    let said = || std::fs::read_to_string(&log).unwrap();
    let out = serve_until(limited, "-TERM", || said().contains("backing up to"));
    assert!(out.status.success(), "{out:?}");
    assert_eq!(entries(&target), [old], "a half one stayed: {}", said());

    let late = with_target(keelboard(&live, &["backups"]))
        .output()
        .unwrap();
    assert!(failure(&late).contains("should have made one"), "{late:?}");
}

#[cfg(unix)]
#[test]
fn a_start_that_would_migrate_the_board_backs_it_up_first_or_does_not_start() {
    let dir = Dir::new();
    let live = dir.at("live");
    common::schema_3_board(&live);
    let schema = |file: &Path| -> i64 {
        let conn = rusqlite::Connection::open(file).unwrap();
        conn.pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap()
    };
    // Damaged keys stop the start before either.
    std::fs::write(live.join("access.db"), "no keys").unwrap();
    let refused = refuses_to_start(keelboard(&live, &[]));
    assert!(refused.contains("keys file"), "{refused}");
    assert!(!live.join("backups").exists());
    std::fs::remove_file(live.join("access.db")).unwrap();
    let mut nowhere = keelboard(&live, &[]);
    nowhere.env("KEELBOARD_BACKUP_DIR", dir.at("not-mounted"));
    let refused = refuses_to_start(nowhere);
    assert!(refused.contains("The database is as it was"), "{refused}");
    assert_eq!(schema(&live.join("board.db")), 3);

    let made = live.join("backups");
    let server = keelboard(&live, &[]);
    serve_until(server, "-TERM", || schema(&live.join("board.db")) > 3);
    let first = backups(&made).remove(0);
    assert_eq!(schema(&first), 3, "an older build can't open it");
    import(&dir.at("to"), QUOTA, &first).unwrap();
    assert_eq!(contents(&dir.board("to")).2, contents(&dir.board("live")).2);
}

/// Agents get a rule as an instruction (ADR-0028), so an archive brings none that the board wouldn't take.
#[test]
fn the_rule_of_a_project_comes_along_and_one_that_hides_a_word_does_not() {
    let dir = Dir::new();
    let mut s = dir.board("from");
    let asked = s.propose_rule(&ENG, "Money", keelboard::Language::English);
    let id = asked.unwrap().unwrap().ask.id;
    s.answer_ask(&id, template::from_page(&s, &id, "a"))
        .unwrap();
    drop(s);
    export(&dir.at("from"), &dir.at("good")).unwrap();
    import(&dir.at("to"), QUOTA, &dir.at("good")).unwrap();
    assert_eq!(dir.board("to").rule(&ENG).unwrap().unwrap(), "Money");
    sql(
        &dir.at("from").join("board.db"),
        "update rules set words = 'Money' || char(8203)",
    );
    export(&dir.at("from"), &dir.at("bad")).unwrap();
    assert!(import(&dir.at("refused"), QUOTA, &dir.at("bad")).is_err());
}
