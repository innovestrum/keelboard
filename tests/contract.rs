//! Contract tests: the behaviour cruiso's `ask-board` skill and ADR-0117 rely on, so the skill's
//! adapter can move from the claude.ai Artifact store to keelboard without its callers changing.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use keelboard::blobs::{MemVolume, OPAQUE};
use keelboard::{AnswerIn, BlobId, BlobMeta, Error, Role, Store, Volume};
use serde_json::{json, Value};

const ENG: Role = Role::Engineering;
const PROD: Role = Role::Product;

/// A store whose clock ticks one second per read, so every timestamp is distinct and predictable.
fn store() -> Store {
    let tick = Arc::new(AtomicU64::new(0));
    Store::open_in_memory().unwrap().with_clock(move || {
        let s = tick.fetch_add(1, Ordering::SeqCst);
        format!("2026-12-08T10:{:02}:{:02}.000Z", s / 60, s % 60)
    })
}

fn ask(issue: i64, role: Role, created: &str) -> Value {
    json!({
        "issue": issue,
        "title": "Pick the map style",
        "ask": "Which style ships?",
        "status": "open",
        "createdAt": created,
        "coordinator": role.as_str(),
        "context": ["Two styles are ready."],
        "options": [{ "key": "a", "label": "Light" }, { "key": "b", "label": "Dark" }],
        "recommended": "a"
    })
}

fn answer(choice: Option<&str>, note: &str, created: &str) -> AnswerIn {
    AnswerIn {
        choice: choice.map(String::from),
        note: note.into(),
        for_created_at: created.into(),
        marks: None,
    }
}

const T1: &str = "2026-12-08T09:00:00Z";
const T2: &str = "2026-12-08T09:30:00Z";

#[test]
fn ids_count_both_roles_and_come_back_after_a_drop() {
    let mut s = store();
    assert_eq!(s.next_id(7).unwrap(), "q7-1");
    s.push(ENG, "q7-1", ask(7, ENG, T1), None).unwrap();
    assert_eq!(s.next_id(7).unwrap(), "q7-2");
    s.push(PROD, "q7-2", ask(7, PROD, T1), None).unwrap();
    assert_eq!(s.next_id(7).unwrap(), "q7-3");
    s.drop_ask(PROD, "q7-2", 1, None).unwrap();
    assert_eq!(s.next_id(7).unwrap(), "q7-2");
}

#[test]
fn a_write_to_an_existing_ask_names_its_version() {
    let mut s = store();
    s.push(ENG, "q1-1", ask(1, ENG, T1), None).unwrap();
    assert!(matches!(
        s.push(ENG, "q1-1", ask(1, ENG, T1), None),
        Err(Error::VersionRequired { current: 1, .. })
    ));
    assert!(matches!(
        s.push(ENG, "q1-1", ask(1, ENG, T1), Some(5)),
        Err(Error::Conflict {
            current: 1,
            given: 5,
            ..
        })
    ));
    let mut fixed = ask(1, ENG, T1);
    fixed["title"] = json!("Pick the map style (typo fixed)");
    let v = s.push(ENG, "q1-1", fixed, Some(1)).unwrap();
    assert_eq!(v.version, 2);
    assert!(matches!(
        s.push(ENG, "q1-1", ask(1, ENG, T2), Some(2)),
        Err(Error::CreatedAtChanged(_))
    ));
}

#[test]
fn a_role_touches_only_its_own_asks() {
    let mut s = store();
    s.push(ENG, "q1-1", ask(1, ENG, T1), None).unwrap();
    assert!(matches!(
        s.push(PROD, "q1-2", ask(1, ENG, T1), None),
        Err(Error::WrongRole { .. })
    ));
    assert!(matches!(
        s.push(PROD, "q1-1", ask(1, PROD, T1), Some(1)),
        Err(Error::WrongRole { .. })
    ));
    assert!(matches!(
        s.close(PROD, "q1-1", 1),
        Err(Error::WrongRole { .. })
    ));
    assert!(matches!(
        s.drop_ask(PROD, "q1-1", 1, None),
        Err(Error::WrongRole { .. })
    ));
    assert_eq!(s.list(Some(PROD), None).unwrap().len(), 0);
    assert_eq!(s.list(Some(ENG), None).unwrap().len(), 1);
}

#[test]
fn an_ask_must_match_the_schema_and_its_id() {
    let mut s = store();
    let mut bad = ask(1, ENG, T1);
    bad["context"] = json!("a string context can blank the page");
    assert!(matches!(
        s.push(ENG, "q1-1", bad, None),
        Err(Error::Invalid(_))
    ));
    let mut no_title = ask(1, ENG, T1);
    no_title.as_object_mut().unwrap().remove("title");
    assert!(matches!(
        s.push(ENG, "q1-1", no_title, None),
        Err(Error::Invalid(_))
    ));
    let mut foreign_blob = ask(1, ENG, T1);
    foreign_blob["images"] = json!([{ "name": "s", "after": "https://example.com/x.png" }]);
    assert!(matches!(
        s.push(ENG, "q1-1", foreign_blob, None),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        s.push(ENG, "q2-1", ask(1, ENG, T1), None),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        s.push(ENG, "1-1", ask(1, ENG, T1), None),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn an_answer_belongs_to_the_ask_it_was_given_to() {
    let mut s = store();
    s.push(ENG, "q1-1", ask(1, ENG, T1), None).unwrap();
    assert!(matches!(
        s.answer_ask("q1-1", answer(Some("a"), "", T2)),
        Err(Error::StaleAnswer { .. })
    ));
    assert!(matches!(
        s.answer_ask("q1-1", answer(Some("z"), "", T1)),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        s.answer_ask("q1-1", answer(None, "  ", T1)),
        Err(Error::Invalid(_))
    ));
    let a = s
        .answer_ask("q1-1", answer(None, "neither: keep both", T1))
        .unwrap();
    assert_eq!(a.doc["for"], T1);
    assert_eq!(
        s.answer_ask("q1-1", answer(Some("later"), "", T1))
            .unwrap()
            .version,
        2
    );

    // Dropped and re-pushed under the same id: the old answer went with it and answers nothing.
    s.drop_ask(ENG, "q1-1", 1, Some(2)).unwrap();
    s.push(ENG, "q1-1", ask(1, ENG, T2), None).unwrap();
    assert!(s.answer("q1-1").unwrap().is_none());
    assert!(s.answered(ENG).unwrap().is_empty());
}

#[test]
fn answers_are_taken_per_role() {
    let mut s = store();
    s.push(ENG, "q1-1", ask(1, ENG, T1), None).unwrap();
    s.push(PROD, "q2-1", ask(2, PROD, T1), None).unwrap();
    s.push(ENG, "q3-1", ask(3, ENG, T1), None).unwrap();
    s.answer_ask("q1-1", answer(Some("a"), "", T1)).unwrap();
    s.answer_ask("q2-1", answer(Some("b"), "cheaper", T1))
        .unwrap();
    let eng: Vec<_> = s
        .answered(ENG)
        .unwrap()
        .into_iter()
        .map(|a| a.ask.id)
        .collect();
    let prod: Vec<_> = s
        .answered(PROD)
        .unwrap()
        .into_iter()
        .map(|a| (a.ask.id, a.answer.doc["note"].clone()))
        .collect();
    assert_eq!(eng, vec!["q1-1"]);
    assert_eq!(prod, vec![("q2-1".to_string(), json!("cheaper"))]);
}

#[test]
fn a_close_freezes_the_ask() {
    let mut s = store();
    s.push(ENG, "q1-1", ask(1, ENG, T1), None).unwrap();
    s.answer_ask("q1-1", answer(Some("a"), "", T1)).unwrap();
    assert!(matches!(
        s.close(ENG, "q1-1", 9),
        Err(Error::Conflict { .. })
    ));
    let closed = s.close(ENG, "q1-1", 1).unwrap();
    assert_eq!(closed.doc["status"], "closed");
    assert!(closed.doc["closedAt"].is_string());
    assert!(matches!(
        s.answer_ask("q1-1", answer(Some("b"), "", T1)),
        Err(Error::NotOpen { .. })
    ));
    assert!(matches!(
        s.push(ENG, "q1-1", ask(1, ENG, T1), Some(2)),
        Err(Error::NotOpen { .. })
    ));
}

#[test]
fn a_drop_refuses_when_the_answer_moved_after_the_read() {
    let mut s = store();
    s.push(ENG, "q1-1", ask(1, ENG, T1), None).unwrap();
    s.answer_ask("q1-1", answer(Some("a"), "", T1)).unwrap();
    s.close(ENG, "q1-1", 1).unwrap();
    // The caller read no answer, but one landed before the close froze the ask: it gets its decision line first.
    assert!(matches!(
        s.drop_ask(ENG, "q1-1", 2, None),
        Err(Error::AnswerMoved {
            current: Some(1),
            given: None,
            ..
        })
    ));
    s.drop_ask(ENG, "q1-1", 2, Some(1)).unwrap();
    assert!(s.ask("q1-1").unwrap().is_none());
    assert!(s.answer("q1-1").unwrap().is_none());
}

#[test]
fn an_owner_removal_is_the_record() {
    let mut s = store();
    s.push(ENG, "q1-1", ask(1, ENG, T1), None).unwrap();
    s.answer_ask("q1-1", answer(Some("a"), "", T1)).unwrap();
    let removed = s.remove("q1-1").unwrap();
    assert_eq!(removed.doc["status"], "removed");
    assert_eq!(removed.doc["removedFrom"], "open");
    assert!(
        s.answer("q1-1").unwrap().is_none(),
        "the answer goes with the removal"
    );
    assert!(
        s.answered(ENG).unwrap().is_empty(),
        "a removal is never an answer"
    );
    assert!(matches!(
        s.close(ENG, "q1-1", removed.version),
        Err(Error::Removed(_))
    ));
    assert!(matches!(
        s.push(ENG, "q1-1", ask(1, ENG, T1), Some(removed.version)),
        Err(Error::Removed(_))
    ));
    assert!(matches!(
        s.answer_ask("q1-1", answer(Some("a"), "", T1)),
        Err(Error::Removed(_))
    ));
    // A second delete from the page changes nothing.
    assert_eq!(s.remove("q1-1").unwrap().version, removed.version);
    assert_eq!(s.list(Some(ENG), Some("removed")).unwrap().len(), 1);
    s.drop_ask(ENG, "q1-1", removed.version, None).unwrap();
}

#[test]
fn a_removal_of_a_closed_ask_says_so() {
    let mut s = store();
    s.push(PROD, "q4-1", ask(4, PROD, T1), None).unwrap();
    s.close(PROD, "q4-1", 1).unwrap();
    let removed = s.remove("q4-1").unwrap();
    assert_eq!(removed.doc["removedFrom"], "closed");
    assert!(
        removed.doc["closedAt"].is_string(),
        "the close's fields stay"
    );
}

#[test]
fn submit_lists_answered_ids_per_role() {
    let mut s = store();
    s.push(ENG, "q1-1", ask(1, ENG, T1), None).unwrap();
    s.push(PROD, "q2-1", ask(2, PROD, T1), None).unwrap();
    s.push(PROD, "q3-1", ask(3, PROD, T1), None).unwrap();
    s.answer_ask("q1-1", answer(Some("a"), "", T1)).unwrap();
    s.answer_ask("q3-1", answer(Some("b"), "", T1)).unwrap();
    let e = s.submit().unwrap();
    assert_eq!(e.kind, "answers.submitted");
    assert_eq!(
        e.payload,
        json!({ "engineering": ["q1-1"], "product": ["q3-1"] })
    );
}

#[test]
fn the_event_log_is_a_resumable_cursor() {
    let mut s = store();
    s.push(ENG, "q1-1", ask(1, ENG, T1), None).unwrap();
    s.answer_ask("q1-1", answer(Some("a"), "", T1)).unwrap();
    let first = s.events_since(0, 100).unwrap();
    let kinds: Vec<_> = first.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(kinds, ["ask.pushed", "ask.answered"]);
    assert_eq!(first[1].actor, "owner");
    assert_eq!(first[1].coordinator.as_deref(), Some("engineering"));
    let cursor = first.last().unwrap().seq;
    s.close(ENG, "q1-1", 1).unwrap();
    let next = s.events_since(cursor, 100).unwrap();
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].kind, "ask.closed");
    // A refused write leaves no event.
    let _ = s.close(ENG, "q1-1", 1);
    assert!(s.events_since(next[0].seq, 100).unwrap().is_empty());
}

#[test]
fn prune_drops_only_the_callers_asks_on_the_issue() {
    let mut s = store();
    s.push(ENG, "q5-1", ask(5, ENG, T1), None).unwrap();
    s.push(PROD, "q5-2", ask(5, PROD, T1), None).unwrap();
    s.push(ENG, "q6-1", ask(6, ENG, T1), None).unwrap();
    s.answer_ask("q5-1", answer(Some("a"), "", T1)).unwrap();
    assert_eq!(s.prune(ENG, 5).unwrap(), vec!["q5-1"]);
    assert!(s.ask("q5-2").unwrap().is_some());
    assert!(s.ask("q6-1").unwrap().is_some());
}

#[test]
fn state_survives_a_restart() {
    let dir = std::env::temp_dir().join(format!("keelboard-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("board.db");
    let path = path.to_str().unwrap();
    {
        let mut s = Store::open(path).unwrap();
        s.push(ENG, "q1-1", ask(1, ENG, T1), None).unwrap();
        s.answer_ask("q1-1", answer(Some("a"), "", T1)).unwrap();
    }
    let s = Store::open(path).unwrap();
    assert_eq!(s.answered(ENG).unwrap().len(), 1);
    assert_eq!(s.events_since(0, 10).unwrap().len(), 2);
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_newer_database_is_refused() {
    let dir = std::env::temp_dir().join(format!("keelboard-newer-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("board.db");
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.pragma_update(None, "user_version", 99).unwrap();
    drop(conn);
    assert!(matches!(
        Store::open(path.to_str().unwrap()),
        Err(Error::Invalid(_))
    ));
    std::fs::remove_dir_all(&dir).unwrap();
}

// ---- blobs (ADR-0005) ----

/// An ask showing `blob` as its image.
fn ask_showing(issue: i64, blob: &BlobMeta) -> Value {
    let mut doc = ask(issue, ENG, T1);
    doc["images"] = json!([{ "name": "shot", "after": blob.id.url() }]);
    doc
}

fn ids(s: &Store) -> Vec<BlobId> {
    s.blobs().unwrap().into_iter().map(|b| b.id).collect()
}

#[test]
fn rotation_evicts_oldest_first_and_never_an_open_asks_blob() {
    let mut s = store().with_blob_quota(100);
    let shown = s.put_blob(&[1; 30], "image/png").unwrap();
    s.push(ENG, "q1-1", ask_showing(1, &shown), None).unwrap();
    let closed = s.put_blob(&[2; 30], "image/png").unwrap();
    s.push(ENG, "q2-1", ask_showing(2, &closed), None).unwrap();
    s.close(ENG, "q2-1", 1).unwrap();
    let dropped = s.put_blob(&[3; 30], "image/png").unwrap();
    s.push(ENG, "q3-1", ask_showing(3, &dropped), None).unwrap();
    s.drop_ask(ENG, "q3-1", 1, None).unwrap();

    // 90 + 30 > 100: the oldest blob no open ask names goes, the open ask's older one stays.
    let fourth = s.put_blob(&[4; 30], "image/png").unwrap();
    assert_eq!(ids(&s), [shown.id, dropped.id, fourth.id]);
    assert_eq!(s.blob(closed.id).unwrap(), None);
    let fifth = s.put_blob(&[5; 30], "image/png").unwrap();
    assert_eq!(ids(&s), [shown.id, fourth.id, fifth.id]);
    let sixth = s.put_blob(&[6; 30], "image/png").unwrap();
    assert_eq!(ids(&s), [shown.id, fifth.id, sixth.id]);
    assert_eq!(s.blob(shown.id).unwrap().unwrap().bytes, [1; 30]);
    let total: u64 = s.blobs().unwrap().iter().map(|b| b.size).sum();
    assert!(total <= 100, "{total}");
}

#[test]
fn a_blob_the_open_asks_leave_no_room_for_is_refused_and_evicts_nothing() {
    let mut s = store().with_blob_quota(100);
    let shown = s.put_blob(&[1; 60], "image/png").unwrap();
    s.push(ENG, "q1-1", ask_showing(1, &shown), None).unwrap();
    let loose = s.put_blob(&[2; 30], "image/png").unwrap();
    assert!(matches!(
        s.put_blob(&[3; 50], "image/png"),
        Err(Error::BlobQuota { size: 50, room: 40 })
    ));
    assert!(matches!(
        s.put_blob(&[4; 101], "image/png"),
        Err(Error::BlobQuota { size: 101, .. })
    ));
    assert_eq!(
        ids(&s),
        [shown.id, loose.id],
        "a refused put evicted a blob"
    );
    // Once the ask is removed its blob can go too.
    s.remove("q1-1").unwrap();
    s.put_blob(&[3; 50], "image/png").unwrap();
    assert_eq!(s.blob(shown.id).unwrap(), None);
}

/// A volume that runs out of space on demand.
struct Filling {
    inner: MemVolume,
    full: Arc<AtomicBool>,
}

impl Volume for Filling {
    fn write(&mut self, id: BlobId, bytes: &[u8]) -> io::Result<()> {
        if self.full.load(Ordering::SeqCst) {
            return Err(io::Error::from(io::ErrorKind::StorageFull));
        }
        self.inner.write(id, bytes)
    }
    fn read(&self, id: BlobId) -> io::Result<Option<Vec<u8>>> {
        self.inner.read(id)
    }
    fn remove(&mut self, id: BlobId) -> io::Result<()> {
        self.inner.remove(id)
    }
    fn recover(&mut self) -> io::Result<Vec<BlobId>> {
        self.inner.recover()
    }
}

#[test]
fn disk_full_on_a_blob_write_is_its_own_error_and_keeps_nothing() {
    let full = Arc::new(AtomicBool::new(false));
    let volume = Filling {
        inner: MemVolume::default(),
        full: Arc::clone(&full),
    };
    let mut s = store().with_volume(volume).unwrap().with_blob_quota(100);
    let old = s.put_blob(&[1; 60], "image/png").unwrap();
    full.store(true, Ordering::SeqCst);
    // The put would evict `old` to fit; the failed write must leave it, and add no row.
    assert!(matches!(
        s.put_blob(&[2; 60], "image/png"),
        Err(Error::DiskFull(_))
    ));
    assert_eq!(ids(&s), [old.id]);
    assert_eq!(s.blob(old.id).unwrap().unwrap().bytes, [1; 60]);
    full.store(false, Ordering::SeqCst);
    let new = s.put_blob(&[2; 60], "image/png").unwrap();
    assert_eq!(ids(&s), [new.id]);
}

#[test]
fn blobs_keep_only_inline_safe_types() {
    let mut s = store();
    let png = s.put_blob(b"png", "image/png").unwrap();
    let svg = s
        .put_blob(b"<svg onload=alert(1)>", "image/svg+xml")
        .unwrap();
    let html = s.put_blob(b"<script>", "text/html; charset=utf-8").unwrap();
    assert_eq!(png.content_type, "image/png");
    assert_eq!(svg.content_type, OPAQUE);
    assert_eq!(s.blob(html.id).unwrap().unwrap().meta.content_type, OPAQUE);
}

fn blob_dir() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("keelboard-blobs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn blobs_survive_a_restart_and_crash_leftovers_are_cleared() {
    let dir = blob_dir();
    let db = dir.join("board.db");
    let files = dir.join("blobs");
    let (kept, lost) = {
        let mut s = Store::open(&db).unwrap();
        let kept = s.put_blob(&[7; 10], "audio/webm").unwrap();
        let lost = s.put_blob(&[8; 10], "audio/webm").unwrap();
        (kept, lost)
    };
    // What a crash can leave: a temp file, a file whose row never committed, a row whose file is gone.
    let orphan = BlobId::parse("0123456789abcdef0123456789abcdef").unwrap();
    std::fs::write(files.join(format!(".{orphan}.tmp")), b"half").unwrap();
    std::fs::write(files.join(orphan.to_string()), b"no row").unwrap();
    std::fs::remove_file(files.join(lost.id.to_string())).unwrap();
    std::fs::write(files.join("notes.txt"), b"not ours").unwrap();

    let s = Store::open(&db).unwrap();
    assert_eq!(s.blobs().unwrap(), std::slice::from_ref(&kept));
    assert_eq!(s.blob(kept.id).unwrap().unwrap().bytes, [7; 10]);
    let mut left: Vec<String> = std::fs::read_dir(&files)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, [kept.id.to_string(), "notes.txt".into()]);
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_schema_1_database_gains_blobs_and_keeps_its_asks() {
    let dir = std::env::temp_dir().join(format!("keelboard-v1-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("board.db");
    Store::open(&db)
        .unwrap()
        .push(ENG, "q1-1", ask(1, ENG, T1), None)
        .unwrap();
    // Back to what a step-1 build wrote.
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch("drop table blobs; pragma user_version = 1;")
        .unwrap();
    drop(conn);

    let mut s = Store::open(&db).unwrap();
    assert!(s.ask("q1-1").unwrap().is_some());
    let blob = s.put_blob(b"x", "image/png").unwrap();
    assert_eq!(ids(&s), [blob.id]);
    drop(s);
    let conn = rusqlite::Connection::open(&db).unwrap();
    let v: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(v, 2);
    drop(conn);
    std::fs::remove_dir_all(&dir).unwrap();
}
