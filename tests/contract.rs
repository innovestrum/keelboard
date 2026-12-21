//! Contract tests: what a client of the board relies on. The refusals are ADR-0001's, the ask format
//! is ADR-0008's.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};

use keelboard::blobs::{MemVolume, OPAQUE};
use keelboard::store::MAX_DOC_BYTES;
use keelboard::{AnswerIn, BlobId, BlobMeta, Error, Role, Store, Volume};
use serde_json::{json, Value};

mod common;

static ENG: LazyLock<Role> = LazyLock::new(|| Role::new("engineering").unwrap());
static PROD: LazyLock<Role> = LazyLock::new(|| Role::new("product").unwrap());

/// A store whose clock ticks one second per read, so every timestamp is distinct and predictable.
fn store() -> Store {
    let tick = Arc::new(AtomicU64::new(0));
    Store::open_in_memory().unwrap().with_clock(move || {
        let s = tick.fetch_add(1, Ordering::SeqCst);
        format!("2026-12-08T10:{:02}:{:02}.000Z", s / 60, s % 60)
    })
}

fn ask(role: &Role, created: &str) -> Value {
    json!({
        "title": "Pick the map style",
        "question": "Which style ships?",
        "status": "open",
        "createdAt": created,
        "role": role.as_str(),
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
        project: None,
    }
}

const T1: &str = "2026-12-08T09:00:00Z";
const T2: &str = "2026-12-08T09:30:00Z";

#[test]
fn the_smallest_ask_is_the_five_core_fields() {
    let mut s = store();
    let smallest =
        json!({ "title": "t", "question": "q", "status": "open", "createdAt": T1, "role": "ops" });
    let ops = Role::new("ops").unwrap();
    s.push(&ops, "a", smallest.clone(), None).unwrap();
    assert_eq!(s.ask("a").unwrap().unwrap().doc, smallest);
    for field in ["title", "question", "status", "createdAt", "role"] {
        let mut without = smallest.clone();
        without.as_object_mut().unwrap().remove(field);
        assert!(
            matches!(s.push(&ops, "b", without, None), Err(Error::Invalid(_))),
            "{field}"
        );
    }
}

#[test]
fn the_project_picks_ids_and_a_dropped_one_is_free_again() {
    let mut s = store();
    let longest = "x".repeat(64);
    for id in ["guest-orders", "q42-1", "7", "a--b-", &longest] {
        s.push(&ENG, id, ask(&ENG, T1), None).unwrap();
    }
    // Listed as they arrived, not by name.
    let listed: Vec<_> = s
        .list(None, None)
        .unwrap()
        .into_iter()
        .map(|a| a.id)
        .collect();
    assert_eq!(listed, ["guest-orders", "q42-1", "7", "a--b-", &longest]);
    // A second agent with the same idea, or a retry after a lost reply, doesn't replace the ask.
    assert!(matches!(
        s.push(&PROD, "guest-orders", ask(&PROD, T2), None),
        Err(Error::VersionRequired { current: 1, .. })
    ));
    s.drop_ask(&ENG, "guest-orders", 1, None).unwrap();
    s.push(&PROD, "guest-orders", ask(&PROD, T2), None).unwrap();
}

#[test]
fn a_write_to_an_existing_ask_names_its_version() {
    let mut s = store();
    s.push(&ENG, "q1-1", ask(&ENG, T1), None).unwrap();
    assert!(matches!(
        s.push(&ENG, "q1-1", ask(&ENG, T1), None),
        Err(Error::VersionRequired { current: 1, .. })
    ));
    assert!(matches!(
        s.push(&ENG, "q1-1", ask(&ENG, T1), Some(5)),
        Err(Error::Conflict {
            current: 1,
            given: 5,
            ..
        })
    ));
    let mut fixed = ask(&ENG, T1);
    fixed["title"] = json!("Pick the map style (typo fixed)");
    let v = s.push(&ENG, "q1-1", fixed, Some(1)).unwrap();
    assert_eq!(v.version, 2);
    assert!(matches!(
        s.push(&ENG, "q1-1", ask(&ENG, T2), Some(2)),
        Err(Error::CreatedAtChanged(_))
    ));
}

#[test]
fn a_role_touches_only_its_own_asks() {
    let named = |a: &str, b: &str| (Role::new(a).unwrap(), Role::new(b).unwrap());
    // The later pairs differ as little as two names can.
    for (mine, other) in [
        named("engineering", "product"),
        named("shop", "shop-2"),
        named("a-b", "ab"),
        named("owner-1", "owners"),
    ] {
        let mut s = store();
        s.push(&mine, "q1-1", ask(&mine, T1), None).unwrap();
        s.answer_ask("q1-1", answer(Some("a"), "", T1)).unwrap();
        assert!(matches!(
            s.push(&other, "q1-2", ask(&mine, T1), None),
            Err(Error::WrongRole { .. })
        ));
        assert!(matches!(
            s.push(&other, "q1-1", ask(&other, T1), Some(1)),
            Err(Error::WrongRole { .. })
        ));
        assert!(matches!(
            s.close(&other, "q1-1", 1),
            Err(Error::WrongRole { .. })
        ));
        assert!(matches!(
            s.drop_ask(&other, "q1-1", 1, Some(1)),
            Err(Error::WrongRole { .. })
        ));
        assert_eq!(s.list(Some(&other), None).unwrap().len(), 0);
        assert_eq!(s.answered(&other).unwrap().len(), 0);
        assert_eq!(s.list(Some(&mine), None).unwrap().len(), 1);
        assert_eq!(s.answered(&mine).unwrap().len(), 1);
    }
}

/// The type and the schema agree on every name, so neither lets in what the other refuses.
#[test]
fn a_role_name_has_one_spelling_and_is_never_the_owners() {
    let mut s = store();
    let mut push = |id: &str, name: &str| {
        let mut doc = ask(&ENG, T1);
        doc["role"] = json!(name);
        s.push(&ENG, id, doc, None)
    };
    let longest = "r".repeat(32);
    for (i, good) in ["x", "shop", "ops-2", "owner-1", "a-", &longest]
        .iter()
        .enumerate()
    {
        assert_eq!(Role::new(*good).unwrap().as_str(), *good);
        // Well-formed, only not the caller's.
        let pushed = push(&format!("good-{i}"), good);
        assert!(matches!(pushed, Err(Error::WrongRole { .. })), "{good:?}");
    }
    let too_long = "r".repeat(33);
    for bad in [
        "",
        "owner",
        "Owner",
        "OWNER",
        "Engineering",
        " engineering",
        "engineering ",
        "engineering\n",
        "engineering\0",
        "ops team",
        "ops_team",
        "ops.team",
        "ops/team",
        "2ops",
        "-ops",
        "\u{0435}ngineering",
        "engin\u{0435}ering",
        "engIneering",
        "\u{ff45}ngineering",
        "engineering\u{200b}",
        "\u{043e}wner",
        &too_long,
    ] {
        assert!(matches!(Role::new(bad), Err(Error::Invalid(_))), "{bad:?}");
        assert!(
            matches!(push("bad", bad), Err(Error::Invalid(_))),
            "{bad:?}"
        );
        assert!(
            serde_json::from_value::<Role>(json!(bad)).is_err(),
            "{bad:?}"
        );
    }
}

#[test]
fn an_ask_must_match_the_schema_and_its_id() {
    let mut s = store();
    let with = |field: &str, value: Value| {
        let mut doc = ask(&ENG, T1);
        doc[field] = value;
        doc
    };
    let mut no_title = ask(&ENG, T1);
    no_title.as_object_mut().unwrap().remove("title");
    let option = |key: &str| json!({ "key": key, "label": "L" });
    for bad in [
        no_title,
        with("context", json!("a string context can blank the page")),
        with(
            "files",
            json!([{ "name": "s", "url": "https://example.com/x.png" }]),
        ),
        with("project", json!("not an object")),
        with("issue", json!(7)),
        with("createdAt", json!("soonZ")),
        with("createdAt", json!("2026-12-08T09:00:00+02:00")),
        with("createdAt", json!("2026-12-08T09:00:00Z\n")),
        // Broken in ways a schema can't say.
        with("options", json!([option("a"), option("a")])),
        with("recommended", json!("c")),
        with("status", json!("closed")),
        with("closedAt", json!(T1)),
        with("removedFrom", json!("open")),
        // Stored as open, it would refuse every answer.
        with("removedAt", json!(T1)),
    ] {
        let pushed = s.push(&ENG, "q1-1", bad.clone(), None);
        assert!(matches!(pushed, Err(Error::Invalid(_))), "{bad}");
    }
    let too_long = "x".repeat(65);
    for id in [
        "", "Q1-1", "../x", "-a", "a b", "a_b", "q1-1\n", "\u{0430}", &too_long,
    ] {
        let pushed = s.push(&ENG, id, ask(&ENG, T1), None);
        assert!(matches!(pushed, Err(Error::Invalid(_))), "{id:?}");
    }
    assert!(s.events_since(0, 10).unwrap().is_empty());
    // No recommendation is not a broken one.
    s.push(&ENG, "q1-1", with("recommended", Value::Null), None)
        .unwrap();
}

/// Data that looks like the board's own fields, markup or a program is still only data.
fn project_data() -> Value {
    json!({
        "issue": 118, "status": "removed", "removedAt": T1, "role": "product", "": [],
        "floats": [0.1 + 0.2, 1.0, -0.0, 5e-324, 1.797_693_134_862_315_7e308, 52.520_008_123_456_78],
        "ints": [u64::MAX, i64::MIN], "nothing": null,
        "text": "<script>alert(1)</script> \u{0} \u{1F5FA} так \"\\", "deep": [[[[{ "a": [{}] }]]]]
    })
}

#[test]
fn project_data_comes_back_equal_and_means_nothing_to_the_board() {
    let mut s = store();
    let mut doc = ask(&ENG, T1);
    doc["project"] = project_data();
    s.push(&ENG, "q1-1", doc.clone(), None).unwrap();
    assert_eq!(s.ask("q1-1").unwrap().unwrap().doc, doc);
    let given = AnswerIn {
        project: project_data().as_object().cloned(),
        ..answer(None, "", T1)
    };
    s.answer_ask("q1-1", given).unwrap();
    let taken = s.answered(&ENG).unwrap().remove(0);
    assert_eq!(taken.answer.doc["project"], project_data());
    assert_eq!(taken.answer.doc["choice"], Value::Null);
    let closed = s.close(&ENG, "q1-1", 1).unwrap();
    assert_eq!(closed.doc["project"], project_data());
    let removed = s.remove("q1-1").unwrap();
    assert_eq!(s.ask("q1-1").unwrap().unwrap().doc, removed.doc);
    assert_eq!(removed.doc["project"], project_data());
}

/// `doc` with its project data padded until the whole takes `size` bytes.
fn padded(mut doc: Value, size: usize) -> Value {
    doc["project"] = json!({ "pad": "" });
    let pad = size - doc.to_string().len();
    doc["project"]["pad"] = json!("x".repeat(pad));
    doc
}

#[test]
fn an_ask_or_answer_over_the_limit_is_refused_and_changes_nothing() {
    let mut s = store();
    let over = MAX_DOC_BYTES + 1;
    let too_big = |r: Result<_, Error>| matches!(r, Err(Error::TooBig { size, limit: MAX_DOC_BYTES, .. }) if size == over);
    assert!(too_big(s.push(
        &ENG,
        "q1-1",
        padded(ask(&ENG, T1), over),
        None
    )));
    assert!(s.ask("q1-1").unwrap().is_none());

    let largest = padded(ask(&ENG, T1), MAX_DOC_BYTES);
    s.push(&ENG, "q1-1", largest.clone(), None).unwrap();
    assert!(too_big(s.push(
        &ENG,
        "q1-1",
        padded(ask(&ENG, T1), over),
        Some(1)
    )));
    // The limit counts the stored answer, with the time the board adds.
    let empty = s.answer_ask("q1-1", answer(None, "x", T1)).unwrap();
    let room = MAX_DOC_BYTES - empty.doc.to_string().len() + 1;
    let full = answer(None, &"x".repeat(room), T1);
    let kept = s.answer_ask("q1-1", full).unwrap();
    assert!(too_big(
        s.answer_ask("q1-1", answer(None, &"x".repeat(room + 1), T1))
    ));
    assert_eq!(s.ask("q1-1").unwrap().unwrap().doc, largest);
    assert_eq!(s.answer("q1-1").unwrap().unwrap(), kept);
    assert_eq!(s.events_since(0, 10).unwrap().len(), 3);

    // The board's own fields push it over the limit; it can still leave the board.
    let closed = s.close(&ENG, "q1-1", 1).unwrap();
    assert!(closed.doc.to_string().len() > MAX_DOC_BYTES);
    let removed = s.remove("q1-1").unwrap();
    s.drop_ask(&ENG, "q1-1", removed.version, None).unwrap();
}

/// The names and the ask of a push. Other calls still quote the id, choice or time they were given.
#[test]
fn a_refused_push_or_role_name_does_not_quote_oversized_input() {
    let mut s = store();
    let long = "x".repeat(MAX_DOC_BYTES * 2);
    let mut big_title = ask(&ENG, T1);
    big_title["title"] = json!(long);
    for refused in [
        Role::new(long.clone()).err(),
        s.push(&ENG, &long, ask(&ENG, T1), None).err(),
        s.push(&ENG, "q1-1", big_title, None).err(),
    ] {
        let said = refused.unwrap().to_string();
        assert!(said.len() < 200, "{} bytes", said.len());
    }
}

/// JSON nested past what a reader parses would make every later list fail, for every role.
#[test]
fn an_ask_or_answer_too_deep_to_read_back_is_refused() {
    let mut s = store();
    let deep = (0..200).fold(json!({}), |inner, _| json!({ "in": inner }));
    let mut doc = ask(&ENG, T1);
    doc["project"] = deep.clone();
    assert!(matches!(
        s.push(&ENG, "q1-1", doc, None),
        Err(Error::Invalid(_))
    ));
    s.push(&ENG, "q1-1", ask(&ENG, T1), None).unwrap();
    let given = AnswerIn {
        project: deep.as_object().cloned(),
        ..answer(Some("a"), "", T1)
    };
    assert!(matches!(
        s.answer_ask("q1-1", given),
        Err(Error::Invalid(_))
    ));
    assert_eq!(s.list(None, None).unwrap().len(), 1);
    assert!(s.answered(&ENG).unwrap().is_empty());
}

#[test]
fn an_answer_belongs_to_the_ask_it_was_given_to() {
    let mut s = store();
    s.push(&ENG, "q1-1", ask(&ENG, T1), None).unwrap();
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
    let empty_project = AnswerIn {
        project: Some(serde_json::Map::new()),
        ..answer(None, "", T1)
    };
    assert!(matches!(
        s.answer_ask("q1-1", empty_project),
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
    s.drop_ask(&ENG, "q1-1", 1, Some(2)).unwrap();
    s.push(&ENG, "q1-1", ask(&ENG, T2), None).unwrap();
    assert!(s.answer("q1-1").unwrap().is_none());
    assert!(s.answered(&ENG).unwrap().is_empty());
}

#[test]
fn answers_are_taken_per_role() {
    let mut s = store();
    s.push(&ENG, "q1-1", ask(&ENG, T1), None).unwrap();
    s.push(&PROD, "q2-1", ask(&PROD, T1), None).unwrap();
    s.push(&ENG, "q3-1", ask(&ENG, T1), None).unwrap();
    s.answer_ask("q1-1", answer(Some("a"), "", T1)).unwrap();
    s.answer_ask("q2-1", answer(Some("b"), "cheaper", T1))
        .unwrap();
    let eng: Vec<_> = s
        .answered(&ENG)
        .unwrap()
        .into_iter()
        .map(|a| a.ask.id)
        .collect();
    let prod: Vec<_> = s
        .answered(&PROD)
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
    s.push(&ENG, "q1-1", ask(&ENG, T1), None).unwrap();
    s.answer_ask("q1-1", answer(Some("a"), "", T1)).unwrap();
    assert!(matches!(
        s.close(&ENG, "q1-1", 9),
        Err(Error::Conflict { .. })
    ));
    let closed = s.close(&ENG, "q1-1", 1).unwrap();
    assert_eq!(closed.doc["status"], "closed");
    assert!(closed.doc["closedAt"].is_string());
    assert!(matches!(
        s.answer_ask("q1-1", answer(Some("b"), "", T1)),
        Err(Error::NotOpen { .. })
    ));
    assert!(matches!(
        s.push(&ENG, "q1-1", ask(&ENG, T1), Some(2)),
        Err(Error::NotOpen { .. })
    ));
}

#[test]
fn a_drop_refuses_when_the_answer_moved_after_the_read() {
    let mut s = store();
    s.push(&ENG, "q1-1", ask(&ENG, T1), None).unwrap();
    s.answer_ask("q1-1", answer(Some("a"), "", T1)).unwrap();
    s.close(&ENG, "q1-1", 1).unwrap();
    // The caller read no answer, but one landed before the close froze the ask: it gets its decision line first.
    assert!(matches!(
        s.drop_ask(&ENG, "q1-1", 2, None),
        Err(Error::AnswerMoved {
            current: Some(1),
            given: None,
            ..
        })
    ));
    s.drop_ask(&ENG, "q1-1", 2, Some(1)).unwrap();
    assert!(s.ask("q1-1").unwrap().is_none());
    assert!(s.answer("q1-1").unwrap().is_none());
}

#[test]
fn an_owner_removal_is_the_record() {
    let mut s = store();
    s.push(&ENG, "q1-1", ask(&ENG, T1), None).unwrap();
    s.answer_ask("q1-1", answer(Some("a"), "", T1)).unwrap();
    let removed = s.remove("q1-1").unwrap();
    assert_eq!(removed.doc["status"], "removed");
    assert_eq!(removed.doc["removedFrom"], "open");
    assert!(
        s.answer("q1-1").unwrap().is_none(),
        "the answer goes with the removal"
    );
    assert!(
        s.answered(&ENG).unwrap().is_empty(),
        "a removal is never an answer"
    );
    assert!(matches!(
        s.close(&ENG, "q1-1", removed.version),
        Err(Error::Removed(_))
    ));
    assert!(matches!(
        s.push(&ENG, "q1-1", ask(&ENG, T1), Some(removed.version)),
        Err(Error::Removed(_))
    ));
    assert!(matches!(
        s.answer_ask("q1-1", answer(Some("a"), "", T1)),
        Err(Error::Removed(_))
    ));
    // A second delete from the page changes nothing.
    assert_eq!(s.remove("q1-1").unwrap().version, removed.version);
    assert_eq!(s.list(Some(&ENG), Some("removed")).unwrap().len(), 1);
    s.drop_ask(&ENG, "q1-1", removed.version, None).unwrap();
}

#[test]
fn a_removal_of_a_closed_ask_says_so() {
    let mut s = store();
    s.push(&PROD, "q4-1", ask(&PROD, T1), None).unwrap();
    s.close(&PROD, "q4-1", 1).unwrap();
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
    let shop = Role::new("shop").unwrap();
    s.push(&ENG, "q1-1", ask(&ENG, T1), None).unwrap();
    s.push(&PROD, "q2-1", ask(&PROD, T1), None).unwrap();
    s.push(&PROD, "q3-1", ask(&PROD, T1), None).unwrap();
    s.push(&shop, "guest-orders", ask(&shop, T1), None).unwrap();
    s.push(&shop, "again", ask(&shop, T1), None).unwrap();
    for id in ["q1-1", "q3-1", "again", "guest-orders"] {
        s.answer_ask(id, answer(Some("a"), "", T1)).unwrap();
    }
    let e = s.submit().unwrap();
    assert_eq!(e.kind, "answers.submitted");
    assert_eq!(
        e.payload,
        json!({ "engineering": ["q1-1"], "product": ["q3-1"], "shop": ["guest-orders", "again"] })
    );
}

#[test]
fn the_event_log_is_a_resumable_cursor() {
    let mut s = store();
    s.push(&ENG, "q1-1", ask(&ENG, T1), None).unwrap();
    s.answer_ask("q1-1", answer(Some("a"), "", T1)).unwrap();
    let first = s.events_since(0, 100).unwrap();
    let kinds: Vec<_> = first.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(kinds, ["ask.pushed", "ask.answered"]);
    assert_eq!(first[1].actor, "owner");
    assert_eq!(first[1].role.as_deref(), Some("engineering"));
    let cursor = first.last().unwrap().seq;
    s.close(&ENG, "q1-1", 1).unwrap();
    let next = s.events_since(cursor, 100).unwrap();
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].kind, "ask.closed");
    // A refused write leaves no event.
    let _ = s.close(&ENG, "q1-1", 1);
    assert!(s.events_since(next[0].seq, 100).unwrap().is_empty());
}

#[test]
fn state_survives_a_restart() {
    let dir = std::env::temp_dir().join(format!("keelboard-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("board.db");
    let path = path.to_str().unwrap();
    {
        let mut s = Store::open(path).unwrap();
        s.push(&ENG, "q1-1", ask(&ENG, T1), None).unwrap();
        s.answer_ask("q1-1", answer(Some("a"), "", T1)).unwrap();
    }
    let s = Store::open(path).unwrap();
    assert_eq!(s.answered(&ENG).unwrap().len(), 1);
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
fn ask_showing(blob: &BlobMeta) -> Value {
    let mut doc = ask(&ENG, T1);
    doc["files"] = json!([{ "name": "shot", "url": blob.id.url() }]);
    doc
}

fn ids(s: &Store) -> Vec<BlobId> {
    s.blobs().unwrap().into_iter().map(|b| b.id).collect()
}

#[test]
fn rotation_evicts_oldest_first_and_never_an_open_asks_blob() {
    let mut s = store().with_blob_quota(100);
    let shown = s.put_blob(&[1; 30], "image/png").unwrap();
    s.push(&ENG, "q1-1", ask_showing(&shown), None).unwrap();
    let closed = s.put_blob(&[2; 30], "image/png").unwrap();
    s.push(&ENG, "q2-1", ask_showing(&closed), None).unwrap();
    s.close(&ENG, "q2-1", 1).unwrap();
    let dropped = s.put_blob(&[3; 30], "image/png").unwrap();
    s.push(&ENG, "q3-1", ask_showing(&dropped), None).unwrap();
    s.drop_ask(&ENG, "q3-1", 1, None).unwrap();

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
fn a_blob_named_only_in_project_data_stays_while_the_ask_is_open() {
    let mut s = store().with_blob_quota(100);
    let [base, keyed, quoted] = [1, 2, 3].map(|b| s.put_blob(&[b; 30], "image/png").unwrap().id);
    let mut doc = ask(&ENG, T1);
    doc["project"] = json!({
        "maps": [{ "base": base.url() }], keyed.url(): "a key", "text": format!("see {}", quoted.url())
    });
    s.push(&ENG, "q1-1", doc, None).unwrap();
    let new = s.put_blob(&[4; 70], "image/png").unwrap().id;
    assert_eq!(
        ids(&s),
        [base, new],
        "only the exact URL as a value keeps a blob"
    );
    s.close(&ENG, "q1-1", 1).unwrap();
    s.put_blob(&[5; 30], "image/png").unwrap();
    assert_eq!(s.blob(base).unwrap(), None);
}

#[test]
fn a_blob_the_open_asks_leave_no_room_for_is_refused_and_evicts_nothing() {
    let mut s = store().with_blob_quota(100);
    let shown = s.put_blob(&[1; 60], "image/png").unwrap();
    s.push(&ENG, "q1-1", ask_showing(&shown), None).unwrap();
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

// ---- databases from before ADR-0008 ----

fn old_board(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("keelboard-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    common::schema_2_board(&dir);
    dir
}

/// Every row of the tables that hold board state, as stored, and the schema version.
fn raw(db: &std::path::Path) -> Vec<Vec<rusqlite::types::Value>> {
    let conn = rusqlite::Connection::open(db).unwrap();
    let mut out = Vec::new();
    for sql in [
        "pragma user_version",
        "select type, name, sql from sqlite_schema order by name",
        "select rowid, * from asks order by rowid",
        "select rowid, * from answers order by rowid",
        "select * from events order by seq",
        "select * from blobs order by rowid",
    ] {
        let mut stmt = conn.prepare(sql).unwrap();
        let columns = stmt.column_count();
        let mut rows = stmt.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            out.push((0..columns).map(|i| row.get(i).unwrap()).collect());
        }
    }
    out
}

/// The fixture's ask with every field cruiso had, as the store must now return it.
fn migrated_ask() -> Value {
    let url = |id: &str| format!("/_blob/{id}");
    json!({
        "title": "Pick the map style",
        "question": "Which \"style\" ships? \u{0} \\ \u{1F5FA} так",
        "status": "open", "createdAt": T1, "role": "engineering",
        "context": ["Two styles are ready."],
        "options": [{ "key": "a", "label": "Light", "detail": "One day." }, { "key": "b", "label": "Dark" }],
        "recommended": "a",
        "project": {
            "issue": 7, "pr": 12, "from": "issue-implementer",
            "images": [{
                "name": "shot", "look": "top left",
                "before": url("1e488061479154ab9d5affb75a507c65"), "after": url("192a986f9cd85b45b75c5859d4fe291d")
            }],
            "audio": [{
                "name": "horn", "listen": "the start",
                "before": null, "after": url("6251e9b54cddae1582542279c162b99a")
            }],
            "maps": [{
                "name": "drive", "basemap": url("dc0149c5bd6092d459e2f85afb10d5c7"),
                "width": 640, "height": 480, "t0": "2026-12-01T08:00:00+02:00",
                "tracks": [{ "name": "car", "points": [[0, 1.5, 2.25, null, -0.125]] }],
                "marks": [{ "id": "m1", "kind": "brake", "t": 3, "x": 1, "y": 2, "label": "Hard brake" }]
            }]
        }
    })
}

#[test]
fn a_schema_2_database_keeps_every_ask_and_answer() {
    let dir = old_board("v2");
    let s = Store::open(dir.join("board.db")).unwrap();
    let options = json!([{ "key": "a", "label": "Light", "detail": "One day." }, { "key": "b", "label": "Dark" }]);
    let asks: Vec<_> = s
        .list(None, None)
        .unwrap()
        .into_iter()
        .map(|a| (a.id, a.version, a.doc))
        .collect();
    let want = [
        ("q7-2", 1, migrated_ask()),
        (
            "q7-1",
            1,
            json!({
                "title": "Name it", "question": "Which name?", "status": "open", "createdAt": T2, "role": "product",
                "recommended": null, "project": { "issue": 7, "pr": null }
            }),
        ),
        (
            "q8-1",
            2,
            json!({
                "title": "Close me", "question": "Which?", "status": "closed", "createdAt": T1, "role": "engineering",
                "options": options, "closedAt": "2026-12-08T10:00:15.000Z", "project": { "issue": 8 }
            }),
        ),
        (
            "q8-2",
            2,
            json!({
                "title": "Remove me", "question": "Which?", "status": "removed", "createdAt": T1, "role": "engineering",
                "options": options, "removedAt": "2026-12-08T10:00:16.000Z", "removedFrom": "open",
                "project": { "issue": 8 }
            }),
        ),
    ];
    assert_eq!(asks, want.map(|(id, v, doc)| (id.to_string(), v, doc)));

    let answers = ["q7-2", "q7-1", "q8-1", "q8-2"].map(|id| {
        let answer = s.answer(id).unwrap();
        answer.map(|a| (a.version, a.doc))
    });
    let want = [
        Some((
            2,
            json!({
                "choice": "b", "note": "so said the owner", "at": "2026-12-08T10:00:11.000Z", "for": T1,
                "project": { "marks": { "m1": { "choice": "a", "note": "too hard" } } }
            }),
        )),
        Some((
            1,
            json!({ "choice": null, "note": "neither", "at": "2026-12-08T10:00:12.000Z", "for": T2 }),
        )),
        Some((
            1,
            json!({ "choice": "a", "note": "", "at": "2026-12-08T10:00:13.000Z", "for": T1 }),
        )),
        None,
    ];
    assert_eq!(answers, want);
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Same cursor, same versions, same owners; and the next open has nothing left to do.
#[test]
fn a_migrated_board_goes_on_where_it_was() {
    let dir = old_board("v2-goes-on");
    let db = dir.join("board.db");
    let mut s = Store::open(&db).unwrap();
    let events = s.events_since(0, 100).unwrap();
    assert_eq!(events.len(), 13);
    assert_eq!(events[7].role.as_deref(), Some("product"));
    assert_eq!(events[9].role, None);
    assert_eq!(s.answered(&ENG).unwrap().len(), 1);
    assert_eq!(s.answered(&PROD).unwrap().len(), 1);
    assert!(matches!(
        s.close(&PROD, "q7-2", 1),
        Err(Error::WrongRole { .. })
    ));
    let mut fixed = migrated_ask();
    fixed["title"] = json!("Pick the map style (typo fixed)");
    assert_eq!(s.push(&ENG, "q7-2", fixed, Some(1)).unwrap().version, 2);
    assert_eq!(s.events_since(13, 10).unwrap()[0].seq, 14);
    drop(s);
    let once = raw(&db);
    drop(Store::open(&db).unwrap());
    assert_eq!(raw(&db), once);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_migrated_open_asks_blobs_are_still_never_rotated_out() {
    let dir = old_board("v2-blobs");
    // 24 bytes stored, 19 of them shown by the open ask: only the loose 5 can go.
    let mut s = Store::open(dir.join("board.db"))
        .unwrap()
        .with_blob_quota(24);
    let before = ids(&s);
    assert_eq!(before.len(), 5);
    let new = s.put_blob(b"12345", "image/png").unwrap().id;
    assert_eq!(ids(&s)[..4], before[..4]);
    assert_eq!(ids(&s)[4], new);
    assert!(matches!(
        s.put_blob(b"123456", "image/png"),
        Err(Error::BlobQuota { size: 6, room: 5 })
    ));
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The asks are rewritten before the migration reaches the broken answer: they must come back too, as
/// after a kill at that point.
#[test]
fn a_migration_that_fails_midway_leaves_the_old_database_as_it_was() {
    let dir = old_board("v2-fails");
    let db = dir.join("board.db");
    let sql = |sql: &str| {
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute_batch(sql).unwrap();
    };
    sql(
        "create table saved as select doc from answers where id = 'q8-1';
         update answers set doc = '{' where id = 'q8-1';",
    );
    let before = raw(&db);
    for _ in 0..2 {
        assert!(matches!(Store::open(&db), Err(Error::Db(_))));
        assert_eq!(raw(&db), before);
    }
    assert_eq!(std::fs::read_dir(dir.join("blobs")).unwrap().count(), 5);
    sql("update answers set doc = (select doc from saved) where id = 'q8-1'; drop table saved;");
    let s = Store::open(&db).unwrap();
    assert_eq!(s.ask("q7-2").unwrap().unwrap().doc, migrated_ask());
    assert_eq!(s.answer("q8-1").unwrap().unwrap().doc["choice"], "a");
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_schema_1_database_gains_blobs_and_keeps_its_asks() {
    let dir = old_board("v1");
    let db = dir.join("board.db");
    // Schema 1 is schema 2 without its one table.
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch("drop table blobs; pragma user_version = 1;")
        .unwrap();
    drop(conn);
    std::fs::remove_dir_all(dir.join("blobs")).unwrap();

    let mut s = Store::open(&db).unwrap();
    assert_eq!(s.ask("q7-2").unwrap().unwrap().doc, migrated_ask());
    let blob = s.put_blob(b"x", "image/png").unwrap();
    assert_eq!(ids(&s), [blob.id]);
    drop(s);
    let conn = rusqlite::Connection::open(&db).unwrap();
    let v: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(v, 3);
    drop(conn);
    std::fs::remove_dir_all(&dir).unwrap();
}
