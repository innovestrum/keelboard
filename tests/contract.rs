//! Contract tests: what a client of the board relies on. The refusals are ADR-0001's, the ask format
//! is ADR-0008's, and what becomes of an ask is ADR-0012's.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::collections::{BTreeSet, HashMap};
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Barrier, LazyLock, Mutex};

use keelboard::blobs::{DirVolume, MemVolume, OPAQUE};
use keelboard::browser::Browser;
use keelboard::store::proposals::{NewTemplate, Proposed};
use keelboard::store::{MAX_ANSWER_DATA_BYTES, MAX_DOC_BYTES, MAX_TEMPLATE_BYTES, MAX_WORDS_CHARS};
use keelboard::{
    AnswerIn, Asker, BlobId, BlobMeta, Error, Language, LongText, Origin, Prepared, Problem,
    ProblemWhen, ProjectKey, Pushed, Relayed, Role, Store, Templates, Upload, Via, Volume,
};
use serde_json::{json, Value};

mod common;
#[path = "common/older.rs"]
mod older;
#[path = "common/template.rs"]
mod template;
use template::{from_page, one_template, propose, remove_template, save_template, template_file};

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
        choices: None,
        note: note.into(),
        for_created_at: created.into(),
        ask_version: 1,
        prepared: None,
        auth: None,
        via: None,
    }
}

/// What a template adds to an answer, for tests in which only its data matters.
fn with_data(data: Value) -> Option<Prepared> {
    Some(Prepared {
        data: data.as_object().unwrap().clone(),
        ..Prepared::default()
    })
}

fn with_text(field: &str, text: &str) -> Value {
    let mut doc = ask(&ENG, T1);
    doc[field] = json!(text);
    doc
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
fn the_project_picks_ids_and_an_id_in_use_is_not_replaced() {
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
}

#[test]
fn a_write_to_an_existing_ask_names_its_version() {
    let mut s = store();
    s.push(&ENG, "q1-1", ask(&ENG, T1), None).unwrap();
    let mut fixed = ask(&ENG, T1);
    fixed["title"] = json!("Pick the map style (typo fixed)");
    assert!(matches!(
        s.push(&ENG, "q1-1", fixed.clone(), None),
        Err(Error::VersionRequired { current: 1, .. })
    ));
    assert!(matches!(
        s.push(&ENG, "q1-1", fixed.clone(), Some(5)),
        Err(Error::Conflict {
            current: 1,
            given: 5,
            ..
        })
    ));
    let v = s.push(&ENG, "q1-1", fixed, Some(1)).unwrap();
    assert_eq!(v.ask.version, 2);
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
            s.settle(&other, "q1-1", Some(1), None),
            Err(Error::WrongRole { .. })
        ));
        assert!(matches!(
            s.withdraw(&other, "q1-1", 1, "moot"),
            Err(Error::WrongRole { .. })
        ));
        assert_eq!(s.list(Some(&other), None).unwrap().len(), 0);
        assert_eq!(s.unsettled(&other).unwrap().len(), 0);
        assert_eq!(s.list(Some(&mine), None).unwrap().len(), 1);
        assert_eq!(s.unsettled(&mine).unwrap().len(), 1);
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
        with("data", json!("not an object")),
        with("issue", json!(7)),
        with("createdAt", json!("soonZ")),
        with("createdAt", json!("2026-12-08T09:00:00+02:00")),
        with("createdAt", json!("2026-12-08T09:00:00Z\n")),
        // Broken in ways a schema can't say.
        with("options", json!([option("a"), option("a")])),
        with("recommended", json!("c")),
        with("status", json!("settled")),
        with("settledAt", json!(T1)),
        with("withdrawnAt", json!(T1)),
        with("withdrawReason", json!("moot")),
        with("closedAt", json!(T1)),
        with("replacedBy", json!("q2")),
        with("replaces", json!("Q2")),
        with("replaces", json!("q1-1")),
        with("why", json!(" \n")),
        with("blocks", json!("")),
        with("sensitive", json!("yes")),
        // Only texts, so that 118 and "118" can't look like two topics.
        with("refs", json!({ "topic": 118 })),
        with("refs", json!({ "topic": "" })),
        with("refs", json!({ "": "x" })),
        with("refs", json!({ "topic": { "id": "x" } })),
        with(
            "refs",
            (0..11).map(|i| (format!("r{i}"), json!("x"))).collect(),
        ),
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
fn free_data() -> Value {
    json!({
        "issue": 118, "status": "removed", "removedAt": T1, "role": "product", "": [],
        "floats": [0.1 + 0.2, 1.0, -0.0, 5e-324, 1.797_693_134_862_315_7e308, 52.520_008_123_456_78],
        "ints": [u64::MAX, i64::MIN], "nothing": null,
        "text": "<script>alert(1)</script> \u{0} \u{1F5FA} так \"\\", "deep": [[[[{ "a": [{}] }]]]]
    })
}

#[test]
fn free_data_comes_back_equal_and_means_nothing_to_the_board() {
    let mut s = store();
    let mut doc = ask(&ENG, T1);
    doc["data"] = free_data();
    s.push(&ENG, "q1-1", doc.clone(), None).unwrap();
    assert_eq!(s.ask("q1-1").unwrap().unwrap().doc, doc);
    let given = AnswerIn {
        prepared: with_data(free_data()),
        ..answer(None, "", T1)
    };
    s.answer_ask("q1-1", given).unwrap();
    // Sent again it is still the same content, last bits of its floats included.
    assert_eq!(s.push(&ENG, "q1-1", doc, None).unwrap().ask.version, 1);
    let taken = s.settle(&ENG, "q1-1", Some(1), None).unwrap();
    let given = taken.answer.unwrap().doc;
    assert_eq!(given["data"], free_data());
    assert_eq!(given["choice"], Value::Null);
    assert_eq!(taken.ask.doc["data"], free_data());
    s.reopen("q1-1").unwrap();
    let removed = s.remove("q1-1", None).unwrap();
    assert_eq!(s.ask("q1-1").unwrap().unwrap().doc, removed.doc);
    assert_eq!(removed.doc["data"], free_data());
}

/// `doc` with its data padded until the whole takes `size` bytes.
fn padded(mut doc: Value, size: usize) -> Value {
    doc["data"] = json!({ "pad": "" });
    let pad = size - doc.to_string().len();
    doc["data"]["pad"] = json!("x".repeat(pad));
    doc
}

#[test]
fn an_ask_or_answer_over_the_limit_is_refused_and_changes_nothing() {
    let mut s = store();
    let over = MAX_DOC_BYTES + 1;
    let too_big = |r: Option<Error>| matches!(r, Some(Error::TooBig { size, limit: MAX_DOC_BYTES, .. }) if size == over);
    let push_over = |s: &mut Store, version| {
        let doc = padded(ask(&ENG, T1), over);
        s.push(&ENG, "q1-1", doc, version).err()
    };
    assert!(too_big(push_over(&mut s, None)));
    assert!(s.ask("q1-1").unwrap().is_none());

    let largest = padded(ask(&ENG, T1), MAX_DOC_BYTES);
    s.push(&ENG, "q1-1", largest.clone(), None).unwrap();
    assert!(too_big(push_over(&mut s, Some(1))));
    // The limit counts the stored answer, with the time the board adds.
    let empty = s.answer_ask("q1-1", answer(None, "x", T1)).unwrap();
    let room = MAX_DOC_BYTES - empty.doc.to_string().len() + 1;
    let full = answer(None, &"x".repeat(room), T1);
    let kept = s.answer_ask("q1-1", full).unwrap();
    assert!(too_big(
        s.answer_ask("q1-1", answer(None, &"x".repeat(room + 1), T1))
            .err()
    ));
    assert_eq!(s.ask("q1-1").unwrap().unwrap().doc, largest);
    assert_eq!(s.answer("q1-1").unwrap().unwrap(), kept);
    assert_eq!(s.events_since(0, 10).unwrap().len(), 3);

    // The board's own fields push it over the limit; it can still leave the board.
    let record = "r".repeat(500);
    let settled = s.settle(&ENG, "q1-1", Some(2), Some(&record)).unwrap();
    assert!(settled.ask.doc.to_string().len() > MAX_DOC_BYTES);
    assert!(settled.answer.unwrap().doc.to_string().len() > MAX_DOC_BYTES);
    s.reopen("q1-1").unwrap();
    s.remove("q1-1", None).unwrap();
    s.settle(&ENG, "q1-1", None, None).unwrap();
    s.delete_now("q1-1").unwrap();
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
        s.push(&ENG, "q1-1", with_text("why", &long[..5_000]), None)
            .err(),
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
    doc["data"] = deep.clone();
    assert!(matches!(
        s.push(&ENG, "q1-1", doc, None),
        Err(Error::Invalid(_))
    ));
    s.push(&ENG, "q1-1", ask(&ENG, T1), None).unwrap();
    let given = AnswerIn {
        prepared: with_data(deep),
        ..answer(Some("a"), "", T1)
    };
    assert!(matches!(
        s.answer_ask("q1-1", given),
        Err(Error::Invalid(_))
    ));
    assert_eq!(s.list(None, None).unwrap().len(), 1);
    assert!(s.unsettled(&ENG).unwrap().is_empty());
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
    let empty_data = AnswerIn {
        prepared: with_data(json!({})),
        ..answer(None, "", T1)
    };
    assert!(matches!(
        s.answer_ask("q1-1", empty_data),
        Err(Error::Invalid(_))
    ));
    let a = s
        .answer_ask("q1-1", answer(None, "neither: keep both", T1))
        .unwrap();
    assert_eq!(a.doc["for"], T1);
    assert_eq!(a.doc["askVersion"], 1);
    assert_eq!(
        s.answer_ask("q1-1", answer(Some("later"), "", T1))
            .unwrap()
            .version,
        2
    );
}

/// `answer` for the version that the owner saw.
fn answer_seen(choice: Option<&str>, ask_version: i64) -> AnswerIn {
    AnswerIn {
        ask_version,
        ..answer(choice, "", T1)
    }
}

/// The version that the page shows for `id`.
fn pushed_version(s: &Store, id: &str) -> i64 {
    s.pushed_version(&s.ask(id).unwrap().unwrap()).unwrap()
}

#[test]
fn an_answer_to_a_text_the_role_has_corrected_since_is_refused_and_writes_nothing() {
    let mut s = store();
    s.push(&ENG, "q1-1", ask(&ENG, T1), None).unwrap();
    s.push(&ENG, "q1-1", with_text("question", "Another one?"), Some(1))
        .unwrap();
    // "later" and an option that no longer exists too: the owner has to see the new text first.
    for choice in [Some("a"), Some("z"), Some("later")] {
        assert!(matches!(
            s.answer_ask("q1-1", answer_seen(choice, 1)),
            Err(Error::AskCorrected {
                current: 2,
                given: 1,
                ..
            })
        ));
    }
    assert!(s.answer("q1-1").unwrap().is_none());
    assert_eq!(s.events_since(0, 9).unwrap().len(), 2);
    // A page that has seen a later version than a restored board has.
    assert!(matches!(
        s.answer_ask("q1-1", answer_seen(Some("a"), 3)),
        Err(Error::AskCorrected { .. })
    ));
    let given = s.answer_ask("q1-1", answer_seen(Some("a"), 2)).unwrap();
    assert_eq!(given.doc["askVersion"], 2);
}

/// The ask's own version moves with each of these, or the log gets one more push of it.
#[test]
fn an_answer_to_the_same_text_is_taken_whatever_else_has_moved_the_ask() {
    let mut s = store();
    let mut draft = ask(&ENG, T1);
    draft["status"] = json!("draft");
    s.push(&ENG, "q1-1", draft.clone(), None).unwrap();
    draft["why"] = json!("Because.");
    s.push(&ENG, "q1-1", draft.clone(), Some(1)).unwrap();
    s.publish(&ENG, "q1-1", 2).unwrap();
    assert_eq!(pushed_version(&s, "q1-1"), 2);
    let mut seen = draft;
    seen["status"] = json!("open");
    s.push(&ENG, "q1-1", seen.clone(), None).unwrap();
    s.answer_ask("q1-1", answer_seen(Some("a"), 2)).unwrap();
    for round in 1..3 {
        s.settle(&ENG, "q1-1", Some(round), None).unwrap();
        assert_eq!(pushed_version(&s, "q1-1"), 2);
        s.reopen("q1-1").unwrap();
        s.answer_ask("q1-1", answer_seen(Some("b"), 2)).unwrap();
    }
    // Two rounds of a settling and a reopening: each version since the push is this text.
    let version = s.ask("q1-1").unwrap().unwrap().version;
    assert_eq!(version, 6);
    for seen in 2..=version {
        s.answer_ask("q1-1", answer_seen(Some("a"), seen)).unwrap();
    }
    // Corrected after all that: now it is another text.
    seen["why"] = json!("For another reason.");
    s.push(&ENG, "q1-1", seen, Some(version)).unwrap();
    assert_eq!(pushed_version(&s, "q1-1"), 7);
    assert!(matches!(
        s.answer_ask("q1-1", answer_seen(Some("a"), version)),
        Err(Error::AskCorrected {
            current: 7,
            given: 6,
            ..
        })
    ));
}

/// ADR-0020. The owner who confirms what a program has sent gets a trace of their own.
#[test]
fn the_same_answer_by_another_way_is_a_new_one_and_from_another_browser_it_is_not() {
    let mut s = store();
    s.push(&ENG, "q1-1", ask(&ENG, T1), None).unwrap();
    let mut given = |via| {
        let given = AnswerIn {
            via,
            ..answer(Some("a"), "", T1)
        };
        let saved = s.answer_ask("q1-1", given).unwrap();
        (saved.version, saved.doc["via"].clone(), s.cursor().unwrap())
    };
    let page = |user_agent| Via::Page {
        browser: Browser::named_in(user_agent),
    };
    let direct = json!({ "kind": "direct" });
    let chrome = json!({ "kind": "page", "browser": "Chrome" });
    assert_eq!(given(Some(Via::Direct)), (1, direct.clone(), 2));
    assert_eq!(given(Some(Via::Direct)), (1, direct, 2));
    assert_eq!(given(Some(page("Chrome/1"))), (2, chrome.clone(), 3));
    assert_eq!(given(Some(page("Firefox/1"))), (2, chrome, 3));
    let late = s.settle(&ENG, "q1-1", Some(1), None);
    assert!(matches!(late, Err(Error::AnswerMoved { .. })), "{late:?}");
}

/// A reply can get lost, and two tabs can send the same. A new version would refuse the `settle` of an agent
/// that has read the first one, and wake it for nothing.
#[test]
fn the_same_answer_again_succeeds_and_changes_nothing() {
    let mut s = store();
    s.push(&ENG, "q1-1", ask(&ENG, T1), None).unwrap();
    let first = s
        .answer_ask("q1-1", answer(Some("a"), "only small ones", T1))
        .unwrap();
    let cursor = s.cursor().unwrap();
    let again = s
        .answer_ask("q1-1", answer(Some("a"), " only small ones ", T1))
        .unwrap();
    assert_eq!(again, first);
    assert_eq!(s.cursor().unwrap(), cursor);
    // Another choice, another note, and the first one once more are three answers.
    for (choice, note) in [
        ("b", "only small ones"),
        ("b", ""),
        ("a", "only small ones"),
    ] {
        s.answer_ask("q1-1", answer(Some(choice), note, T1))
            .unwrap();
    }
    assert_eq!(s.answer("q1-1").unwrap().unwrap().version, 4);
    // The owner took it back in between, so it has to count anew.
    s.settle(&ENG, "q1-1", Some(4), None).unwrap();
    s.reopen("q1-1").unwrap();
    let anew = s
        .answer_ask("q1-1", answer(Some("a"), "only small ones", T1))
        .unwrap();
    assert_eq!(anew.version, 5);
    assert_eq!(anew.doc.get("reopened"), None);
    // To another text it is another answer.
    let live = s.ask("q1-1").unwrap().unwrap().version;
    s.push(
        &ENG,
        "q1-1",
        with_text("question", "Another one?"),
        Some(live),
    )
    .unwrap();
    let kept = AnswerIn {
        ask_version: live + 1,
        ..answer(Some("a"), "only small ones", T1)
    };
    assert_eq!(s.answer_ask("q1-1", kept).unwrap().version, 6);
}

/// What the owner sends together: one that the board refuses holds up no other, and writes nothing.
#[test]
fn of_several_answers_each_is_saved_or_refused_by_itself() {
    let mut s = store();
    for id in ["one", "corrected", "settled", "removed", "two"] {
        s.push(&ENG, id, ask(&ENG, T1), None).unwrap();
    }
    s.push(&PROD, "three", ask(&PROD, T1), None).unwrap();
    s.push(
        &ENG,
        "corrected",
        with_text("question", "Another?"),
        Some(1),
    )
    .unwrap();
    s.answer_ask("settled", answer(Some("b"), "", T1)).unwrap();
    s.settle(&ENG, "settled", Some(1), None).unwrap();
    s.remove("removed", None).unwrap();
    let before = s.cursor().unwrap();
    let ids = [
        "one",
        "corrected",
        "settled",
        "removed",
        "gone",
        "two",
        "three",
    ];
    let sent = ids.map(|id| (id.to_owned(), answer(Some("a"), "", T1)));
    let outcomes = s.answer_all(sent.to_vec()).unwrap();
    let told: Vec<_> = outcomes
        .iter()
        .map(|(id, outcome)| match outcome {
            Ok(saved) => (id.as_str(), saved.version.to_string()),
            Err(Error::AskCorrected { .. }) => (id.as_str(), "corrected".into()),
            Err(Error::NotOpen { .. }) => (id.as_str(), "closed".into()),
            Err(Error::Removed(_)) => (id.as_str(), "removed".into()),
            Err(Error::NotFound(_)) => (id.as_str(), "gone".into()),
            Err(e) => panic!("{id}: {e}"),
        })
        .collect();
    let expected = ["1", "corrected", "closed", "removed", "gone", "1", "1"];
    assert_eq!(
        told,
        Vec::from_iter(ids.into_iter().zip(expected.map(String::from)))
    );
    // Each one is an event of its own, for its own role.
    let events = s.events_since(before, 9).unwrap();
    let events: Vec<_> = events
        .iter()
        .map(|e| (e.kind.as_str(), e.subject.as_deref(), e.role.as_deref()))
        .collect();
    let of = |id, role| ("ask.answered", Some(id), Some(role));
    assert_eq!(
        events,
        [
            of("one", ENG.as_str()),
            of("two", ENG.as_str()),
            of("three", PROD.as_str())
        ]
    );
    assert!(s.answer("corrected").unwrap().is_none());
    assert_eq!(s.answer("settled").unwrap().unwrap().doc["choice"], "b");
}

/// Two connections, as two processes have. If the answer comes first it was to the old text, and says so.
#[test]
fn an_answer_and_a_correction_at_the_same_moment_do_not_mix() {
    let dir = blob_dir("corrected");
    let db = dir.join("board.db");
    let mut owner = Store::open(&db).unwrap();
    let mut agent = Store::open(&db).unwrap();
    for round in 0..20 {
        let id = format!("q{round}");
        owner.push(&ENG, &id, ask(&ENG, T1), None).unwrap();
        let start = Barrier::new(2);
        let answered = std::thread::scope(|scope| {
            scope.spawn(|| {
                start.wait();
                let other = with_text("question", "Another one?");
                agent.push(&ENG, &id, other, Some(1)).unwrap();
            });
            start.wait();
            owner.answer_ask(&id, answer_seen(Some("a"), 1))
        });
        match answered {
            Ok(answer) => assert_eq!(answer.doc["askVersion"], 1),
            Err(e) => assert!(matches!(e, Error::AskCorrected { current: 2, .. }), "{e}"),
        }
    }
    drop((owner, agent));
    std::fs::remove_dir_all(dir).unwrap();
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
        .unsettled(&ENG)
        .unwrap()
        .into_iter()
        .map(|a| a.ask.id)
        .collect();
    let prod: Vec<_> = s
        .unsettled(&PROD)
        .unwrap()
        .into_iter()
        .map(|a| (a.ask.id, a.answer.unwrap().doc["note"].clone()))
        .collect();
    assert_eq!(eng, vec!["q1-1"]);
    assert_eq!(prod, vec![("q2-1".to_string(), json!("cheaper"))]);
}

#[test]
fn an_owner_removal_is_the_record() {
    let mut s = store();
    decided(&mut s, "q1-1", ask(&ENG, T1));
    let removed = s.remove("q1-1", None).unwrap();
    assert_eq!(removed.doc["status"], "removed");
    assert!(
        s.answer("q1-1").unwrap().is_none(),
        "the answer goes with the removal"
    );
    for refused in [
        s.push(&ENG, "q1-1", ask(&ENG, T1), Some(removed.version))
            .map(drop),
        s.answer_ask("q1-1", answer(Some("a"), "", T1)).map(drop),
        s.withdraw(&ENG, "q1-1", removed.version, "moot").map(drop),
        s.reopen("q1-1").map(drop),
        // It answers the ask it had read: it must notice that there is nothing to act on.
        s.settle(&ENG, "q1-1", Some(1), None).map(drop),
    ] {
        assert!(matches!(refused, Err(Error::Removed(_))), "{refused:?}");
    }
    // A second delete from the page changes nothing.
    assert_eq!(s.remove("q1-1", None).unwrap().version, removed.version);
    assert_eq!(s.list(Some(&ENG), Some("removed")).unwrap().len(), 1);
}

#[test]
fn a_removal_reaches_its_role_until_that_acknowledges_it() {
    let mut s = store();
    decided(&mut s, "q", ask(&ENG, T1));
    let removed = s.remove("q", None).unwrap();
    let told = s.unsettled(&ENG).unwrap();
    assert_eq!(told[0].ask, removed);
    assert_eq!(told[0].answer, None, "a removal is never an answer");
    // Deleted now, it would never reach its role.
    assert!(matches!(
        s.delete_now("q"),
        Err(Error::NotEnded { status, .. }) if status == "removed"
    ));
    assert!(matches!(
        s.settle(&ENG, "q", None, Some("docs/log.md")),
        Err(Error::Invalid(_))
    ));
    let known = s.settle(&ENG, "q", None, None).unwrap();
    assert_eq!(known.ask.doc["status"], "settled");
    assert_eq!(known.ask.doc["removedAt"], removed.doc["removedAt"]);
    assert!(s.unsettled(&ENG).unwrap().is_empty());
    assert!(matches!(s.reopen("q"), Err(Error::Removed(_))));
    assert!(matches!(
        s.settle(&ENG, "q", None, None),
        Err(Error::AlreadySettled { .. })
    ));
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
    s.settle(&ENG, "q1-1", Some(1), None).unwrap();
    let next = s.events_since(cursor, 100).unwrap();
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].kind, "ask.settled");
    // A refused write leaves no event, and neither does one that changes nothing.
    let _ = s.settle(&ENG, "q1-1", Some(1), None);
    s.expire().unwrap();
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
    assert_eq!(s.unsettled(&ENG).unwrap().len(), 1);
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
fn rotation_takes_what_was_longest_without_an_open_ask_and_never_an_open_asks_blob() {
    let mut s = store().with_blob_quota(150);
    let put = |s: &mut Store, id: &str| {
        let blob = s.put_blob(&[1; 30], "image/png").unwrap();
        if !id.is_empty() {
            s.push(&ENG, id, ask_showing(&blob), None).unwrap();
        }
        blob.id
    };
    let shown = put(&mut s, "open");
    let settled = put(&mut s, "settled");
    let removed = put(&mut s, "removed");
    let withdrawn = put(&mut s, "withdrawn");
    // They end in another order than they came.
    s.withdraw(&ENG, "withdrawn", 1, "moot").unwrap();
    let loose = put(&mut s, "");
    s.remove("removed", None).unwrap();
    s.answer_ask("settled", answer(Some("a"), "", T1)).unwrap();
    s.settle(&ENG, "settled", Some(1), None).unwrap();
    // The first one's blob, shown by the last one too: it goes with that.
    let both = s.blob(withdrawn).unwrap().unwrap().meta;
    s.push(&ENG, "both", ask_showing(&both), None).unwrap();
    s.withdraw(&ENG, "both", 1, "moot").unwrap();

    for (n, gone) in [loose, removed, settled, withdrawn].into_iter().enumerate() {
        assert!(s.blob(gone).unwrap().is_some(), "{n}: gone too early");
        // Stays, so that the next round takes the next one.
        put(&mut s, &format!("new-{n}"));
        assert_eq!(s.blob(gone).unwrap(), None, "{n}: another one went");
    }
    assert!(matches!(
        s.put_blob(&[1; 30], "image/png"),
        Err(Error::BlobQuota { size: 30, room: 0 })
    ));
    assert!(s.blob(shown).unwrap().is_some());
    // The text of an ask outlives its files.
    assert_eq!(s.ask("settled").unwrap().unwrap().doc["status"], "settled");
}

/// Two files for one ask, uploaded before its push while old asks fill the quota: the second must not
/// push out the first, or the owner sees the question without its picture.
#[test]
fn a_file_waiting_for_its_push_outlasts_those_of_ended_asks() {
    let mut s = store().with_blob_quota(90);
    for id in ["one", "two", "three"] {
        let old = s.put_blob(&[1; 30], "image/png").unwrap();
        s.push(&ENG, id, ask_showing(&old), None).unwrap();
        s.withdraw(&ENG, id, 1, "moot").unwrap();
    }
    let new = [2, 3].map(|b| s.put_blob(&[b; 30], "image/png").unwrap().id);
    assert_eq!(ids(&s)[1..], new);
}

#[test]
fn a_blob_named_only_in_data_stays_while_the_ask_is_open() {
    let mut s = store().with_blob_quota(100);
    let [base, keyed, quoted] = [1, 2, 3].map(|b| s.put_blob(&[b; 30], "image/png").unwrap().id);
    let mut doc = ask(&ENG, T1);
    doc["data"] = json!({
        "maps": [{ "base": base.url() }], keyed.url(): "a key", "text": format!("see {}", quoted.url())
    });
    s.push(&ENG, "q1-1", doc, None).unwrap();
    let new = s.put_blob(&[4; 70], "image/png").unwrap().id;
    assert_eq!(
        ids(&s),
        [base, new],
        "only the exact URL as a value keeps a blob"
    );
    s.withdraw(&ENG, "q1-1", 1, "moot").unwrap();
    s.put_blob(&[5; 71], "image/png").unwrap();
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
    s.remove("q1-1", None).unwrap();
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

#[test]
fn a_part_of_a_blob_is_that_of_the_stored_file_or_an_error() {
    let dir = blob_dir("parts");
    let bytes: Vec<u8> = (0..100).collect();
    // The directory reads only the part; every other volume cuts it out of the whole file.
    let on_disk = Store::open(dir.join("board.db")).unwrap();
    for mut s in [on_disk, store()] {
        let meta = s.put_blob(&bytes, "video/mp4").unwrap();
        assert_eq!(meta.content_type, "video/mp4");
        for part in [0..100, 0..1, 40..60, 99..100, 7..7] {
            let found = s.blob_part(meta.clone(), part.clone()).unwrap().unwrap();
            let there = part.start as usize..part.end as usize;
            assert_eq!(found.bytes, bytes[there], "{part:?}");
            assert_eq!(found.meta, meta);
        }
        #[allow(clippy::reversed_empty_ranges)] // on purpose: the caller's mistake
        for part in [0..101, 100..101, 60..40, 0..u64::MAX] {
            let got = s.blob_part(meta.clone(), part.clone());
            assert!(matches!(got, Err(Error::Io(_))), "{part:?}: {got:?}");
        }
    }

    let mut s = Store::open(dir.join("board.db")).unwrap();
    let meta = s.put_blob(&bytes, "video/mp4").unwrap();
    let file = dir.join("blobs").join(meta.id.to_string());
    for len in [99, 101, 0] {
        std::fs::write(&file, vec![9; len]).unwrap();
        for got in [s.blob_part(meta.clone(), 0..10), s.blob(meta.id)] {
            assert!(matches!(got, Err(Error::Io(_))), "{len} bytes: {got:?}");
        }
    }
    std::fs::remove_file(&file).unwrap();
    assert_eq!(s.blob_part(meta, 0..10).unwrap(), None);
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

fn blob_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("keelboard-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn blobs_survive_a_restart_and_crash_leftovers_are_cleared() {
    let dir = blob_dir("blobs");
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
        "data": {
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
                "recommended": null, "data": { "issue": 7, "pr": null }
            }),
        ),
        (
            "q8-1",
            2,
            json!({
                "title": "Close me", "question": "Which?", "status": "open", "createdAt": T1, "role": "engineering",
                "options": options, "data": { "issue": 8 }
            }),
        ),
        (
            "q8-2",
            2,
            json!({
                "title": "Remove me", "question": "Which?", "status": "removed", "createdAt": T1, "role": "engineering",
                "options": options, "removedAt": "2026-12-08T10:00:16.000Z",
                "data": { "issue": 8 }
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
                "data": { "marks": { "m1": { "choice": "a", "note": "too hard" } } }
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
    assert_eq!(s.unsettled(&ENG).unwrap().len(), 3);
    assert_eq!(s.unsettled(&PROD).unwrap().len(), 1);
    assert!(matches!(
        s.settle(&PROD, "q7-2", Some(2), None),
        Err(Error::WrongRole { .. })
    ));
    let mut fixed = migrated_ask();
    fixed["title"] = json!("Pick the map style (typo fixed)");
    assert_eq!(s.push(&ENG, "q7-2", fixed, Some(1)).unwrap().ask.version, 2);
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
    assert_eq!(v, 12);
    drop(conn);
    std::fs::remove_dir_all(&dir).unwrap();
}

// ---- how an ask ends (ADR-0012) ----

/// A store whose clock the test sets.
fn store_at(at: &str) -> (Store, impl Fn(&str)) {
    let clock = Arc::new(Mutex::new(at.to_owned()));
    let read = Arc::clone(&clock);
    let store = Store::open_in_memory().unwrap();
    let store = store.with_clock(move || read.lock().unwrap().clone());
    (store, move |at: &str| {
        *clock.lock().unwrap() = at.to_owned()
    })
}

/// An ask with a decision, ready to be settled as answer 1.
fn decided(s: &mut Store, id: &str, doc: Value) {
    s.push(&ENG, id, doc, None).unwrap();
    s.answer_ask(id, answer(Some("a"), "", T1)).unwrap();
}

#[test]
fn a_settle_locks_the_answer_and_returns_what_was_shown() {
    let mut s = store();
    decided(&mut s, "q", ask(&ENG, T1));
    let settled = s.settle(&ENG, "q", Some(1), Some(" docs/log.md ")).unwrap();
    let mut shown = ask(&ENG, T1);
    shown["status"] = json!("settled");
    shown["settledAt"] = settled.ask.doc["settledAt"].clone();
    assert!(shown["settledAt"].is_string());
    assert_eq!(settled.ask.doc, shown);
    let locked = settled.answer.unwrap();
    assert_eq!((&locked.doc["choice"], locked.version), (&json!("a"), 1));
    assert_eq!(locked.doc["record"], "docs/log.md");
    assert_eq!(s.answer("q").unwrap().unwrap(), locked);
    assert!(s.unsettled(&ENG).unwrap().is_empty());

    let frozen =
        |r: Option<Error>| matches!(r, Some(Error::NotOpen { status, .. }) if status == "settled");
    assert!(frozen(s.answer_ask("q", answer(Some("b"), "", T1)).err()));
    assert!(frozen(s.remove("q", None).err()));
    let mut fixed = ask(&ENG, T1);
    fixed["title"] = json!("Another title");
    assert!(frozen(s.push(&ENG, "q", fixed, Some(2)).err()));
    assert!(frozen(s.push(&ENG, "q", ask(&ENG, T1), None).err()));
    assert!(matches!(
        s.withdraw(&ENG, "q", 2, "moot"),
        Err(Error::NotOpen { .. })
    ));
    assert_eq!(s.answer("q").unwrap().unwrap(), locked);
}

/// The agent reads an answer and writes it down; meanwhile the owner changes it.
#[test]
fn an_answer_that_lands_before_the_settle_refuses_it_and_comes_with_the_refusal() {
    let mut s = store();
    decided(&mut s, "q", ask(&ENG, T1));
    let read = s.unsettled(&ENG).unwrap().remove(0).answer.unwrap();
    let newer = s
        .answer_ask("q", answer(Some("b"), "no, dark", T1))
        .unwrap();
    match s.settle(&ENG, "q", Some(read.version), None) {
        Err(Error::AnswerMoved { current, given, .. }) => {
            assert_eq!((*current, given), (newer, Some(1)));
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        s.settle(&ENG, "q", None, None),
        Err(Error::AnswerMoved { given: None, .. })
    ));
    s.settle(&ENG, "q", Some(2), None).unwrap();
}

#[test]
fn only_a_decision_can_be_settled() {
    let mut s = store();
    assert!(matches!(
        s.settle(&ENG, "q", None, None),
        Err(Error::NotFound(_))
    ));
    s.push(&ENG, "q", ask(&ENG, T1), None).unwrap();
    for given in [None, Some(1)] {
        assert!(matches!(
            s.settle(&ENG, "q", given, None),
            Err(Error::NotAnswered(_))
        ));
    }
    s.answer_ask("q", answer(Some("later"), "", T1)).unwrap();
    assert!(s.unsettled(&ENG).unwrap().is_empty());
    assert!(matches!(
        s.settle(&ENG, "q", Some(1), None),
        Err(Error::NotAnswered(_))
    ));
    s.answer_ask("q", answer(None, "my own words", T1)).unwrap();
    let too_long = "r".repeat(501);
    for record in ["", "  ", &too_long] {
        assert!(matches!(
            s.settle(&ENG, "q", Some(2), Some(record)),
            Err(Error::Invalid(_))
        ));
    }
    // Characters count, not bytes.
    let longest = "\u{1F5FA}".repeat(500);
    s.settle(&ENG, "q", Some(2), Some(&longest)).unwrap();
}

/// Two sessions of one role, each on its own connection as two processes have: one acts, one doesn't.
#[test]
fn of_two_sessions_that_settle_one_answer_only_the_first_succeeds() {
    let dir = blob_dir("race");
    let db = dir.join("board.db");
    let mut s = Store::open(&db).unwrap();
    for round in 0..20 {
        let id = format!("q{round}");
        decided(&mut s, &id, ask(&ENG, T1));
        let start = Barrier::new(2);
        let results: Vec<_> = std::thread::scope(|scope| {
            let session = |record: &'static str| {
                let (id, start, db) = (&id, &start, &db);
                move || {
                    let mut own = Store::open(db).unwrap();
                    start.wait();
                    own.settle(&ENG, id, Some(1), Some(record))
                }
            };
            let sessions = [scope.spawn(session("one")), scope.spawn(session("two"))];
            sessions.map(|s| s.join().unwrap()).into()
        });
        let winner = results.iter().flatten().next().unwrap();
        let winner = &winner.answer.as_ref().unwrap().doc["record"];
        let lost: Vec<_> = results.iter().filter_map(|r| r.as_ref().err()).collect();
        assert_eq!(lost.len(), 1, "both may act");
        // The loser learns whose it was, and after a lost reply that it was its own.
        assert!(
            matches!(lost[0], Error::AlreadySettled { record: Some(r), .. } if json!(r) == *winner),
            "{:?}",
            lost[0]
        );
    }
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_withdrawal_gives_its_reason_and_never_loses_an_answer() {
    let mut s = store();
    s.push(&ENG, "q", ask(&ENG, T1), None).unwrap();
    assert!(matches!(
        s.withdraw(&ENG, "q", 1, " "),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        s.withdraw(&ENG, "q", 2, "moot"),
        Err(Error::Conflict { current: 1, .. })
    ));
    let given = s.answer_ask("q", answer(Some("a"), "", T1)).unwrap();
    match s.withdraw(&ENG, "q", 1, "moot") {
        Err(Error::Answered { answer, .. }) => assert_eq!(*answer, given),
        other => panic!("{other:?}"),
    }
    // The owner puts it off instead. That is no decision, but the words must reach the agent.
    let put_off = s
        .answer_ask("q", answer(Some("later"), "ask Ann first", T1))
        .unwrap();
    let back = s.withdraw(&ENG, "q", 1, "the bug is gone").unwrap();
    assert_eq!(back.ask.doc["status"], "withdrawn");
    assert_eq!(back.ask.doc["withdrawReason"], "the bug is gone");
    assert_eq!(back.answer, Some(put_off));
    for refused in [
        s.withdraw(&ENG, "q", 2, "moot").map(drop),
        s.settle(&ENG, "q", Some(2), None).map(drop),
        s.reopen("q").map(drop),
        s.answer_ask("q", answer(Some("a"), "", T1)).map(drop),
        s.push(&ENG, "q", ask(&ENG, T1), None).map(drop),
    ] {
        assert!(
            matches!(&refused, Err(Error::NotOpen { status, .. }) if status == "withdrawn"),
            "{refused:?}"
        );
    }
}

/// The owner wants to change a settled answer. An agent that polls must not lock the ask again first.
#[test]
fn a_reopened_ask_is_unsettled_and_waits_for_a_new_answer() {
    let mut s = store();
    s.push(&ENG, "q", ask(&ENG, T1), None).unwrap();
    assert_eq!(
        s.reopen("q").unwrap().version,
        1,
        "an open ask stays as it is"
    );
    s.answer_ask("q", answer(Some("a"), "", T1)).unwrap();
    s.settle(&ENG, "q", Some(1), Some("docs/log.md")).unwrap();
    let open = s.reopen("q").unwrap();
    assert_eq!(open.doc, ask(&ENG, T1));
    let told = s.unsettled(&ENG).unwrap().remove(0);
    let old = told.answer.unwrap();
    assert_eq!(told.ask, open);
    assert_eq!(
        (&old.doc["choice"], &old.doc["record"]),
        (&json!("a"), &json!("docs/log.md"))
    );
    assert_eq!(old.doc["reopened"], true);
    assert!(matches!(
        s.settle(&ENG, "q", Some(1), None),
        Err(Error::NotAnswered(_))
    ));
    // Nor may the agent take away what the owner has just reopened, or free the lock with a correction.
    assert!(matches!(
        s.withdraw(&ENG, "q", open.version, "moot"),
        Err(Error::Answered { .. })
    ));
    let mut fixed = ask(&ENG, T1);
    fixed["title"] = json!("Another title");
    s.push(&ENG, "q", fixed, Some(open.version)).unwrap();
    assert!(matches!(
        s.settle(&ENG, "q", Some(1), None),
        Err(Error::NotAnswered(_))
    ));
    // The same choice again is a new answer, to the text as it is now.
    assert!(matches!(
        s.answer_ask("q", answer_seen(Some("a"), open.version)),
        Err(Error::AskCorrected { .. })
    ));
    let new = s.answer_ask("q", answer_seen(Some("a"), 4)).unwrap();
    assert_eq!((new.version, new.doc.get("reopened")), (2, None));
    s.settle(&ENG, "q", Some(2), None).unwrap();
}

/// One ask for each way to end, under the id that names it.
fn ended() -> Store {
    let mut s = store();
    decided(&mut s, "settled", ask(&ENG, T1));
    s.settle(&ENG, "settled", Some(1), None).unwrap();
    s.push(&ENG, "withdrawn", ask(&ENG, T1), None).unwrap();
    s.withdraw(&ENG, "withdrawn", 1, "moot").unwrap();
    s.push(&ENG, "removed", ask(&ENG, T1), None).unwrap();
    s.remove("removed", None).unwrap();
    s
}

const ENDED: [&str; 3] = ["settled", "withdrawn", "removed"];

#[test]
fn the_id_of_an_ended_ask_takes_no_push_not_even_the_same() {
    let mut s = ended();
    for (id, version) in ENDED.iter().flat_map(|id| [(id, None), (id, Some(2))]) {
        let again = s.push(&ENG, id, ask(&ENG, T1), version);
        assert!(
            matches!(again, Err(Error::NotOpen { .. } | Error::Removed(_))),
            "{id}: {again:?}"
        );
        assert!(matches!(
            s.push(&PROD, id, ask(&PROD, T1), version),
            Err(Error::WrongRole { .. })
        ));
    }
}

#[test]
fn an_id_is_refused_for_good_after_its_ask_has_left_the_board() {
    let mut s = ended();
    s.settle(&ENG, "removed", None, None).unwrap();
    for id in ENDED {
        s.delete_now(id).unwrap();
        assert!(matches!(s.delete_now(id), Err(Error::NotFound(_))));
    }
    assert!(s.list(None, None).unwrap().is_empty());
    for (id, role) in ENDED.iter().flat_map(|id| [(id, &*ENG), (id, &*PROD)]) {
        for version in [None, Some(3)] {
            let again = s.push(role, id, ask(role, T2), version);
            assert!(matches!(again, Err(Error::IdUsed(_))), "{id}: {again:?}");
        }
    }
}

/// A push whose reply was lost comes again, its files uploaded anew.
#[test]
fn the_same_content_under_a_live_id_succeeds_and_changes_nothing() {
    let mut s = store();
    let one = s.put_blob(b"picture", "image/png").unwrap();
    let mut doc = ask_showing(&one);
    doc["data"] = json!({ "map": one.id.url(), "ratio": 0.1 });
    let pushed = s.push(&ENG, "q", doc.clone(), None).unwrap();
    s.answer_ask("q", answer(Some("a"), "", T1)).unwrap();
    let events = s.cursor().unwrap();
    let again = |s: &mut Store, bytes: &[u8], ty: &str| {
        let url = s.put_blob(bytes, ty).unwrap().id.url();
        let mut again = doc.clone();
        again["files"][0]["url"] = json!(url);
        again["data"]["map"] = json!(url);
        s.push(&ENG, "q", again, None)
    };
    for version in [None, Some(1), Some(7)] {
        assert_eq!(s.push(&ENG, "q", doc.clone(), version).unwrap(), pushed);
    }
    assert_eq!(again(&mut s, b"picture", "image/png").unwrap(), pushed);
    for (bytes, ty) in [
        (&b"PICTURE"[..], "image/png"),
        (b"picture", "image/gif"),
        (b"picture!", "image/png"),
    ] {
        assert!(matches!(
            again(&mut s, bytes, ty),
            Err(Error::VersionRequired { .. })
        ));
    }
    let mut missing = doc.clone();
    missing["files"][0]["url"] = json!(format!("/_blob/{}", "0".repeat(32)));
    assert!(matches!(
        s.push(&ENG, "q", missing, None),
        Err(Error::VersionRequired { .. })
    ));
    let mut renamed = doc.clone();
    renamed["files"][0]["name"] = json!("another name");
    assert!(matches!(
        s.push(&ENG, "q", renamed, None),
        Err(Error::VersionRequired { .. })
    ));
    assert_eq!(s.cursor().unwrap(), events);
    assert_eq!(s.ask("q").unwrap().unwrap(), pushed.ask);
}

const DAY_0: &str = "2026-12-01T10:00:00.000Z";

#[test]
fn an_ended_ask_stays_seven_days_and_everything_else_as_long_as_it_takes() {
    let (mut s, set) = store_at(DAY_0);
    let shown = s.put_blob(b"shown", "image/png").unwrap();
    for id in [
        "settled",
        "withdrawn",
        "acknowledged",
        "removed",
        "answered",
        "waiting",
    ] {
        s.push(&ENG, id, ask_showing(&shown), None).unwrap();
    }
    let own = s.put_blob(b"own", "image/png").unwrap();
    decided(&mut s, "with-file", ask_showing(&own));
    for id in ["settled", "answered"] {
        s.answer_ask(id, answer(Some("a"), "", T1)).unwrap();
    }
    s.remove("removed", None).unwrap();
    s.remove("acknowledged", None).unwrap();
    s.settle(&ENG, "acknowledged", None, None).unwrap();
    s.settle(&ENG, "settled", Some(1), None).unwrap();
    s.settle(&ENG, "with-file", Some(1), None).unwrap();
    s.withdraw(&ENG, "withdrawn", 1, "moot").unwrap();

    set("2026-12-08T09:59:59.999Z");
    assert!(s.expire().unwrap().is_empty());
    assert_eq!(s.blob(own.id).unwrap().unwrap().bytes, b"own");
    assert_eq!(s.answer("settled").unwrap().unwrap().doc["choice"], "a");
    set("2026-12-08T10:00:00.000Z");
    let gone = s.expire().unwrap();
    assert_eq!(gone, ["settled", "withdrawn", "acknowledged", "with-file"]);
    for id in &gone {
        assert!(s.ask(id).unwrap().is_none());
        assert!(s.answer(id).unwrap().is_none());
    }
    // The file goes with the last ask that shows it, and this one is still shown.
    assert_eq!(ids(&s), [shown.id]);
    let last = s.events_since(0, 100).unwrap().pop().unwrap();
    assert_eq!((&*last.kind, &*last.actor), ("ask.expired", "@board"));

    set("2036-12-08T10:00:00.000Z");
    assert!(s.expire().unwrap().is_empty());
    let left: Vec<_> = s
        .list(None, None)
        .unwrap()
        .into_iter()
        .map(|a| a.id)
        .collect();
    assert_eq!(left, ["removed", "answered", "waiting"]);
}

/// As the plugin's hook puts it up for a message that ends with a question.
fn in_chat(session: &str) -> Value {
    let mut asked = ask(&ENG, T1);
    asked["refs"] = json!({ "session": session });
    asked
}

const IN_CHAT: &str = "claude-0123456789abcdef-1";

/// It may take a step elsewhere first, and only its session knows. So nobody's word is an answer to it here.
#[test]
fn what_waits_in_the_chat_of_its_session_is_neither_answered_nor_taken_here() {
    let mut s = store();
    let there = ["old", "new"];
    let (old, new) = (at(&ENG, "old", &there), at(&ENG, "new", &there));
    s.push(&old, IN_CHAT, in_chat("old"), None).unwrap();
    let mut dialog = in_chat("old");
    dialog["refs"]["call"] = "0123".into();
    s.push(&old, "claude-0123456789abcdee-1", dialog, None)
        .unwrap();
    let later = Relayed {
        later: true,
        ..relayed(IN_CHAT, None, "Tomorrow")
    };
    let given = |s: &mut Store, choice| s.answer_ask(IN_CHAT, answer(choice, "Blue", T1));
    for refused in [
        given(&mut s, Some("a")).map(drop),
        given(&mut s, Some("later")).map(drop),
        given(&mut s, None).map(drop),
        s.relay(&old, relayed(IN_CHAT, Some("a"), "Yes")).map(drop),
        s.relay(&old, later.clone()).map(drop),
        s.take(&new, Some(IN_CHAT)).map(drop),
    ] {
        assert!(matches!(refused, Err(Error::InChat(_))), "{refused:?}");
    }
    let all = s
        .answer_all(vec![(IN_CHAT.into(), answer(Some("a"), "", T1))])
        .unwrap();
    assert!(matches!(all[0].1, Err(Error::InChat(_))));
    assert!(s.answer(IN_CHAT).unwrap().is_none());
    let taken = s.take(&new, None).unwrap();
    assert_eq!(taken.len(), 1, "what a dialog asks is an ask");
    assert_eq!(s.whose(IN_CHAT).unwrap().unwrap().session.unwrap(), "old");
    // Nor does it come back with a "later" once it was taken off.
    s.withdraw(&old, IN_CHAT, 1, "over").unwrap();
    let back = s.relay(&old, later).unwrap_err();
    assert!(matches!(back, Error::InChat(_)), "{back}");
}

/// Else an agent could allow itself something here: the board asks for no key at home.
#[test]
fn a_permission_prompt_of_a_chat_is_neither_allowed_nor_denied_here_and_goes_after_three_days() {
    let (mut s, set) = store_at(DAY_0);
    let (old, new) = (at(&ENG, "old", &[]), at(&ENG, "new", &[]));
    let mut prompt = in_chat("old");
    prompt["refs"]["waits"] = "permission".into();
    prompt["refs"]["tool"] = "Bash".into();
    s.push(&old, IN_CHAT, prompt, None).unwrap();
    for refused in [
        s.answer_ask(IN_CHAT, answer(Some("a"), "", T1)).map(drop),
        s.relay(&old, relayed(IN_CHAT, Some("a"), "Yes")).map(drop),
        s.take(&new, Some(IN_CHAT)).map(drop),
    ] {
        assert!(matches!(refused, Err(Error::InChat(_))), "{refused:?}");
    }
    set("2026-12-04T10:00:00.000Z");
    s.give_up_old().unwrap();
    assert_eq!(s.list(None, Some("withdrawn")).unwrap().len(), 1);
}

#[test]
fn what_waits_in_the_chat_is_gone_at_once_if_the_owner_takes_it_off() {
    let mut s = store();
    let old = at(&ENG, "old", &["old"]);
    s.push(&old, IN_CHAT, in_chat("old"), None).unwrap();
    let cursor = s.owner_cursor(&old).unwrap();
    s.remove(IN_CHAT, None).unwrap();
    assert!(s.ask(IN_CHAT).unwrap().is_none());
    assert!(s.unsettled(&old).unwrap().is_empty());
    assert_eq!(s.owner_cursor(&old).unwrap(), cursor, "no news for anybody");
    let last = s.events_since(0, 100).unwrap().pop().unwrap();
    assert_eq!((&*last.kind, &*last.actor), ("ask.deleted", "owner"));
}

/// One that an older program had put off. The page has it as removed, and its session is to settle that.
#[test]
fn an_older_question_of_the_chat_that_the_owner_removes_is_removed_like_any_ask() {
    let mut s = store();
    let old = at(&ENG, "old", &["old"]);
    s.push(&old, IN_CHAT, ask(&ENG, T1), None).unwrap();
    s.answer_ask(IN_CHAT, answer(Some("later"), "", T1))
        .unwrap();
    s.push(&old, IN_CHAT, in_chat("old"), Some(1)).unwrap();
    s.remove(IN_CHAT, None).unwrap();
    // A second try, as after a lost reply.
    let removed = s.remove(IN_CHAT, None).unwrap();
    assert!(removed.doc["removedAt"].is_string());
    assert_eq!(s.unsettled(&old).unwrap().len(), 1);
    s.settle(&old, IN_CHAT, None, None).unwrap();
}

/// The days count from the last that anybody did to it. What the owner has put off or answered with an older program, and
/// what an agent has asked itself, never goes so. A correction only has the days begin anew.
#[test]
fn what_waits_in_the_chat_goes_after_three_days_and_no_ask_does() {
    let (mut s, set) = store_at(DAY_0);
    let id = |n: u8| format!("claude-0123456789abcd{n:02}-1");
    let [untouched, corrected, later, answered, dialog, bare] = [1, 2, 3, 4, 5, 6].map(id);
    let old = at(&ENG, "old", &[]);
    for id in [&untouched, &corrected] {
        s.push(&old, id, in_chat("old"), None).unwrap();
    }
    // Without its session it is an ask, and takes a "later".
    for id in [&later, &answered, &bare] {
        s.push(&old, id, ask(&ENG, T1), None).unwrap();
    }
    for id in [&later, &answered] {
        s.answer_ask(id, answer(Some("later"), "Hm", T1)).unwrap();
        s.push(&old, id, in_chat("old"), Some(1)).unwrap();
    }
    let input = AnswerIn {
        ask_version: 2,
        ..answer(Some("a"), "", T1)
    };
    s.answer_ask(&answered, input).unwrap();
    let mut asked = in_chat("old");
    asked["refs"]["call"] = "0123".into();
    s.push(&old, &dialog, asked, None).unwrap();
    s.push(&old, "own", in_chat("old"), None).unwrap();
    set("2026-12-02T10:00:00.000Z");
    let mut with_options = in_chat("old");
    with_options["refs"]["hookVersion"] = "2".into();
    s.push(&old, &corrected, with_options, Some(1)).unwrap();

    for (now, gone) in [
        ("2026-12-04T09:59:59.999Z", &[][..]),
        ("2026-12-04T10:00:00.000Z", &[&untouched]),
        ("2026-12-05T10:00:00.000Z", &[&untouched, &corrected]),
        ("2026-12-10T10:00:00.000Z", &[&untouched, &corrected]),
    ] {
        set(now);
        s.give_up_old().unwrap();
        let withdrawn = s.list(None, Some("withdrawn")).unwrap();
        let ids: Vec<_> = withdrawn.iter().map(|ask| &ask.id).collect();
        assert_eq!(ids, gone, "{now}");
    }
    let last = s.events_since(0, 100).unwrap().pop().unwrap();
    assert_eq!((&*last.kind, &*last.actor), ("ask.withdrawn", "@board"));
}

#[test]
fn a_reopen_stops_the_seven_days_and_the_next_settle_starts_new_ones() {
    let (mut s, set) = store_at(DAY_0);
    decided(&mut s, "q", ask(&ENG, T1));
    s.settle(&ENG, "q", Some(1), None).unwrap();
    set("2026-12-07T10:00:00.000Z");
    s.reopen("q").unwrap();
    set("2026-12-20T10:00:00.000Z");
    assert!(s.expire().unwrap().is_empty());
    s.answer_ask("q", answer(Some("b"), "", T1)).unwrap();
    s.settle(&ENG, "q", Some(2), None).unwrap();
    set("2026-12-26T10:00:00.000Z");
    assert!(s.expire().unwrap().is_empty());
    set("2026-12-27T10:00:00.000Z");
    assert_eq!(s.expire().unwrap(), ["q"]);
}

/// Uploaded long before the ask was settled: the week counts from the settle, for the file too.
#[test]
fn an_old_file_stays_as_long_as_its_settled_ask() {
    let (mut s, set) = store_at(DAY_0);
    let shown = s.put_blob(b"shown", "image/png").unwrap().id;
    let mut doc = ask(&ENG, T1);
    doc["files"] = json!([{ "name": "shot", "url": shown.url() }]);
    decided(&mut s, "q", doc);
    set("2026-12-06T10:00:00.000Z");
    s.settle(&ENG, "q", Some(1), None).unwrap();
    set("2026-12-13T09:59:59.999Z");
    s.expire().unwrap();
    assert_eq!(s.blob(shown).unwrap().unwrap().bytes, b"shown");
    set("2026-12-13T10:00:00.000Z");
    assert_eq!(s.expire().unwrap(), ["q"]);
    assert_eq!(s.blob(shown).unwrap(), None);
}

/// A clock set back, or one that says nothing SQLite can read, keeps what is there.
#[test]
fn a_clock_set_back_clears_nothing() {
    let (mut s, set) = store_at(DAY_0);
    decided(&mut s, "q", ask(&ENG, T1));
    s.settle(&ENG, "q", Some(1), None).unwrap();
    for wrong in [
        "1970-01-01T00:00:00.000Z",
        "2026-11-30T00:00:00.000Z",
        "soon",
    ] {
        set(wrong);
        assert!(s.expire().unwrap().is_empty(), "{wrong}");
    }
}

/// The last step of each write fails, as when the process dies there: nothing of it may stay.
#[test]
fn a_write_that_fails_halfway_leaves_the_board_as_it_was() {
    let dir = blob_dir("halfway");
    let db = dir.join("board.db");
    let mut s = Store::open(&db).unwrap();
    let shown = s.put_blob(b"shown", "image/png").unwrap();
    s.push(&ENG, "waiting", ask(&ENG, T1), None).unwrap();
    decided(&mut s, "answered", ask(&ENG, T1));
    decided(&mut s, "settled", ask_showing(&shown));
    s.settle(&ENG, "settled", Some(1), None).unwrap();
    decided(&mut s, "earlier", ask(&ENG, T1));
    s.settle(&ENG, "earlier", Some(1), None).unwrap();
    let conn = rusqlite::Connection::open(&db).unwrap();
    // Only the files' rows come after the event.
    for (table, when) in [("events", "insert"), ("blobs", "delete")] {
        let trigger = format!(
            "create trigger t before {when} on {table} begin select raise(abort, 'dies here'); end"
        );
        conn.execute_batch(&trigger).unwrap();
        let before = raw(&db);
        if table == "events" {
            assert!(s.settle(&ENG, "answered", Some(1), Some("x")).is_err());
            assert!(s.withdraw(&ENG, "waiting", 1, "moot").is_err());
            assert!(s.reopen("settled").is_err());
            assert!(s.relay(&ENG, relayed("waiting", Some("a"), "yes")).is_err());
        }
        assert!(s.delete_now("settled").is_err());
        // Two at once: the first is no more gone than the second.
        let ends = ["earlier", "settled"].map(|id| (id.to_owned(), ended_at(&s, id)));
        assert!(s.delete_seen(&ends.into()).is_err());
        assert_eq!(raw(&db), before, "{table}");
        assert_eq!(s.blob(shown.id).unwrap().unwrap().bytes, b"shown");
        conn.execute_batch("drop trigger t").unwrap();
    }
    // Everything is written, and the commit itself fails: the file must still be there.
    conn.execute_batch(
        "create table child(id references asks(id) deferrable initially deferred);
         insert into child values('settled');",
    )
    .unwrap();
    assert!(s.delete_now("settled").is_err());
    assert_eq!(s.blob(shown.id).unwrap().unwrap().bytes, b"shown");
    conn.execute_batch("drop table child").unwrap();
    s.delete_now("settled").unwrap();
    assert!(s.blobs().unwrap().is_empty());
    drop((s, conn));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The second of three answers can't be written, as on a full disk or when the process dies there. That says
/// nothing about this one answer, so none may stay: the page then sends all of them again.
#[test]
fn answers_sent_together_are_all_there_or_none() {
    let dir = blob_dir("together");
    let db = dir.join("board.db");
    let mut s = Store::open(&db).unwrap();
    let ids = ["one", "two", "three"];
    for id in ids {
        s.push(&ENG, id, ask(&ENG, T1), None).unwrap();
    }
    let sent = ids.map(|id| (id.to_owned(), answer(Some("a"), "", T1)));
    let conn = rusqlite::Connection::open(&db).unwrap();
    for (table, id) in [("answers", "id"), ("events", "subject")] {
        let trigger = format!(
            "create trigger t before insert on {table} when new.{id} = 'two'
             begin select raise(abort, 'dies here'); end"
        );
        conn.execute_batch(&trigger).unwrap();
        let before = raw(&db);
        assert!(s.answer_all(sent.to_vec()).is_err(), "{table}");
        assert_eq!(raw(&db), before, "{table}");
        conn.execute_batch("drop trigger t").unwrap();
    }
    assert!(s
        .answer_all(sent.to_vec())
        .unwrap()
        .iter()
        .all(|(_, o)| o.is_ok()));
    drop((s, conn));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The last thing a round of clearing deletes is an old file no ask names. When that fails, the asks
/// before it stay too, and the next round finds everything again.
#[test]
fn a_round_of_clearing_that_fails_halfway_clears_nothing() {
    let dir = blob_dir("round");
    let db = dir.join("board.db");
    let mut s = Store::open(&db)
        .unwrap()
        .with_clock(|| "2020-01-01T00:00:00.000Z".into());
    let loose = s.put_blob(b"loose", "image/png").unwrap();
    decided(&mut s, "q", ask(&ENG, T1));
    s.settle(&ENG, "q", Some(1), None).unwrap();
    s = s.with_clock(|| "2020-01-08T00:00:00.000Z".into());
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch(
        "create trigger t before delete on blobs begin select raise(abort, 'dies here'); end",
    )
    .unwrap();
    let before = raw(&db);
    assert!(s.expire().is_err());
    assert_eq!(raw(&db), before);
    assert_eq!(s.blob(loose.id).unwrap().unwrap().bytes, b"loose");
    conn.execute_batch("drop trigger t").unwrap();
    assert_eq!(s.expire().unwrap(), ["q"]);
    assert!(s.blobs().unwrap().is_empty());
    drop((s, conn));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The board's own directory, except that no file ever goes: what a kill before the deletion leaves.
struct Undeleting(DirVolume);

impl Volume for Undeleting {
    fn write(&mut self, id: BlobId, bytes: &[u8]) -> io::Result<()> {
        self.0.write(id, bytes)
    }
    fn read(&self, id: BlobId) -> io::Result<Option<Vec<u8>>> {
        self.0.read(id)
    }
    fn remove(&mut self, _: BlobId) -> io::Result<()> {
        Err(io::Error::other("killed"))
    }
    fn recover(&mut self) -> io::Result<Vec<BlobId>> {
        self.0.recover()
    }
}

#[test]
fn files_left_by_a_kill_after_the_deletion_go_at_the_next_start() {
    let dir = blob_dir("killed");
    let files = dir.join("blobs");
    let volume = Undeleting(DirVolume::open(&files).unwrap());
    let mut s = Store::open(dir.join("board.db")).unwrap();
    s = s.with_volume(volume).unwrap();
    let shown = s.put_blob(b"private", "image/png").unwrap();
    decided(&mut s, "q", ask_showing(&shown));
    s.settle(&ENG, "q", Some(1), None).unwrap();
    s.delete_now("q").unwrap();
    assert_eq!(s.blob(shown.id).unwrap(), None, "still served");
    assert!(files.join(shown.id.to_string()).exists());
    drop(s);
    let s = Store::open(dir.join("board.db")).unwrap();
    assert!(!files.join(shown.id.to_string()).exists());
    assert!(s.ask("q").unwrap().is_none());
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_open_ask_is_not_deleted_answered_or_not() {
    let mut s = store();
    s.push(&ENG, "waiting", ask(&ENG, T1), None).unwrap();
    decided(&mut s, "answered", ask(&ENG, T1));
    for id in ["waiting", "answered"] {
        assert!(matches!(
            s.delete_now(id),
            Err(Error::NotEnded { status, .. }) if status == "open"
        ));
        assert!(s.ask(id).unwrap().is_some());
    }
    assert!(s.answer("answered").unwrap().is_some());
}

/// What the owner's page says of its end.
fn ended_at(s: &Store, id: &str) -> String {
    let doc = s.ask(id).unwrap().unwrap().doc;
    let end = doc.get("settledAt").or(doc.get("withdrawnAt"));
    end.unwrap().as_str().unwrap().into()
}

/// The owner reopened it in another browser, answered anew, and the agent settled that: the page from
/// before names an end that is no more.
#[test]
fn an_end_the_owner_has_not_seen_is_neither_reopened_nor_deleted() {
    let (mut s, set) = store_at(DAY_0);
    decided(&mut s, "q", ask(&ENG, T1));
    s.settle(&ENG, "q", Some(1), None).unwrap();
    s.push(&ENG, "moot", ask(&ENG, T1), None).unwrap();
    s.withdraw(&ENG, "moot", 1, "moot").unwrap();
    let ends: HashMap<_, _> = ["q", "moot"]
        .map(|id| (id.to_owned(), ended_at(&s, id)))
        .into();
    s.reopen_seen("q", &ends["q"]).unwrap();
    assert_eq!(s.delete_seen(&ends).unwrap(), ["q"], "an open one");
    assert!(s.ask("moot").unwrap().is_none());
    set("2026-12-02T10:00:00.000Z");
    s.answer_ask("q", answer(Some("b"), "", T1)).unwrap();
    s.settle(&ENG, "q", Some(2), None).unwrap();
    assert!(matches!(
        s.reopen_seen("q", &ends["q"]),
        Err(Error::EndMoved { given, .. }) if given == ends["q"]
    ));
    assert_eq!(s.delete_seen(&ends).unwrap(), ["q"]);
    let left = s.answer("q").unwrap().unwrap().doc;
    assert_eq!(left["choice"], "b");
    let now = HashMap::from([("q".to_owned(), ended_at(&s, "q"))]);
    assert!(s.delete_seen(&now).unwrap().is_empty());
    assert!(matches!(
        s.push(&ENG, "q", ask(&ENG, T1), None),
        Err(Error::IdUsed(_))
    ));
}

/// One upload for two asks: neither the repeated push of the first nor a correction may take it away
/// before the second is pushed.
#[test]
fn a_push_never_deletes_a_file_the_next_one_may_name() {
    let mut s = store();
    let [before, again, moved] =
        [b"one", b"one", b"two"].map(|b| s.put_blob(b, "image/png").unwrap());
    let mut doc = ask_showing(&before);
    doc["data"] = json!({ "map": moved.id.url() });
    s.push(&ENG, "q", doc.clone(), None).unwrap();
    doc["files"][0]["url"] = json!(again.id.url());
    assert_eq!(s.push(&ENG, "q", doc, None).unwrap().ask.version, 1);
    s.push(&ENG, "q", ask_showing(&before), Some(1)).unwrap();
    for (id, file) in [("copy", &again), ("moved", &moved)] {
        s.push(&ENG, id, ask_showing(file), None).unwrap();
        assert!(s.blob(file.id).unwrap().is_some(), "{id}");
    }
}

/// A picture that showed too much and was replaced, or an upload whose push never came: rotation alone
/// would keep it for as long as there is room.
#[test]
fn a_file_no_ask_names_goes_after_seven_days() {
    let (mut s, set) = store_at(DAY_0);
    let [replaced, clean, never] =
        [b"one", b"two", b"few"].map(|b| s.put_blob(b, "image/png").unwrap().id);
    let showing = |id: BlobId| {
        let mut doc = ask(&ENG, T1);
        doc["files"] = json!([{ "name": "shot", "url": id.url() }]);
        doc
    };
    s.push(&ENG, "q", showing(replaced), None).unwrap();
    s.push(&ENG, "q", showing(clean), Some(1)).unwrap();
    set("2026-12-08T09:59:59.999Z");
    let recent = s.put_blob(b"new", "image/png").unwrap().id;
    s.expire().unwrap();
    assert_eq!(ids(&s), [replaced, clean, never, recent]);
    set("2026-12-08T10:00:00.000Z");
    s.expire().unwrap();
    assert_eq!(ids(&s), [clean, recent]);
    assert_eq!(s.blob(replaced).unwrap(), None);
}

/// "Delete now" is for private asks: nothing the agent or the owner wrote may stay anywhere, not in
/// the log and not in a freed page or the WAL.
#[test]
fn a_deleted_ask_leaves_no_text_in_any_file() {
    const SECRET: &str = "walrus-4711";
    let dir = blob_dir("secret");
    let db = dir.join("board.db");
    let mut s = Store::open(&db).unwrap();
    let mut doc = ask_showing(&s.put_blob(SECRET.as_bytes(), "image/png").unwrap());
    // Long enough to fill pages of its own.
    let long = format!("{SECRET} ").repeat(500);
    doc["title"] = json!(SECRET);
    doc["context"] = json!([long, long]);
    doc["data"] = json!({ "secret": SECRET });
    for id in ["settled", "withdrawn"] {
        s.push(&ENG, id, doc.clone(), None).unwrap();
        s.answer_ask(id, answer(Some("later"), &long, T1)).unwrap();
    }
    s.answer_ask("settled", answer(Some("a"), SECRET, T1))
        .unwrap();
    s.settle(&ENG, "settled", Some(2), Some(SECRET)).unwrap();
    s.withdraw(&ENG, "withdrawn", 1, SECRET).unwrap();
    let holding = || {
        let mut found = Vec::new();
        for place in [&dir, &dir.join("blobs")] {
            for entry in std::fs::read_dir(place).unwrap().map(Result::unwrap) {
                let bytes = std::fs::read(entry.path()).unwrap_or_default();
                if bytes.windows(SECRET.len()).any(|w| w == SECRET.as_bytes()) {
                    found.push(entry.file_name().into_string().unwrap());
                }
            }
        }
        found
    };
    assert!(holding().len() >= 2, "the search finds nothing");
    let log = serde_json::to_string(&s.events_since(0, 100).unwrap()).unwrap();
    assert!(!log.contains(SECRET), "{log}");
    s.delete_now("settled").unwrap();
    s.delete_now("withdrawn").unwrap();
    assert_eq!(holding(), Vec::<String>::new());
    let kinds: Vec<_> = s
        .events_since(0, 100)
        .unwrap()
        .into_iter()
        .map(|e| e.kind)
        .collect();
    assert_eq!(kinds.iter().filter(|k| *k == "ask.deleted").count(), 2);
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

// ---- databases from before ADR-0012 ----

fn schema_3_board(name: &str) -> std::path::PathBuf {
    let dir = blob_dir(name);
    common::schema_3_board(&dir);
    dir
}

/// Closed meant that the decision was still being written down, so the agent has to find it again; and
/// no ask may go at the first start, however long ago it was closed.
#[test]
fn a_schema_3_database_keeps_every_ask_and_opens_the_closed_ones() {
    let dir = schema_3_board("v3");
    let db = dir.join("board.db");
    let before = raw(&db);
    let mut s = Store::open(&db).unwrap();
    assert!(s.expire().unwrap().is_empty());
    let found: Vec<_> = s
        .list(None, None)
        .unwrap()
        .into_iter()
        .map(|a| {
            (
                a.id,
                a.version,
                a.doc["status"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    let want = [
        ("open", 1, "open"),
        ("closed", 2, "open"),
        ("moot", 2, "open"),
        ("removed", 2, "removed"),
        ("frozen", 3, "removed"),
        ("again", 1, "open"),
    ];
    assert_eq!(found, want.map(|(id, v, st)| (id.into(), v, st.into())));
    for ask in s.list(None, None).unwrap() {
        assert!(ask.doc.get("closedAt").is_none() && ask.doc.get("removedFrom").is_none());
        assert_eq!(
            ask.doc["question"],
            "Which \"style\" ships? \u{0} \\ \u{1F5FA} так"
        );
        assert_eq!(ask.doc["data"], json!({ "issue": 7, "ratio": 0.1 }));
    }
    let left: Vec<_> = s
        .unsettled(&ENG)
        .unwrap()
        .into_iter()
        .map(|u| u.ask.id)
        .collect();
    assert_eq!(left, ["open", "closed", "removed", "frozen"]);
    let events = |rows: &[Vec<rusqlite::types::Value>]| {
        let events = rows.iter().filter(|r| r.len() == 7);
        events.cloned().collect::<Vec<_>>()
    };
    assert_eq!(events(&raw(&db)), events(&before), "the log was rewritten");

    // Dropped by the old build: only the log still knows the id.
    assert!(matches!(
        s.push(&ENG, "dropped", ask(&ENG, T2), None),
        Err(Error::IdUsed(_))
    ));
    let closed = s.settle(&ENG, "closed", Some(1), None).unwrap();
    assert_eq!(closed.answer.unwrap().doc["choice"], "b");
    s.withdraw(&ENG, "moot", 2, "moot").unwrap();
    s.settle(&ENG, "frozen", None, None).unwrap();
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The closed asks are rewritten before the migration meets the broken one.
#[test]
fn a_schema_3_migration_that_fails_midway_changes_nothing() {
    let dir = schema_3_board("v3-fails");
    let db = dir.join("board.db");
    let sql = |sql: &str| {
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute_batch(sql).unwrap();
    };
    sql("update asks set doc = '{' || doc where id = 'frozen'");
    let before = raw(&db);
    for _ in 0..2 {
        assert!(matches!(Store::open(&db), Err(Error::Db(_))));
        assert_eq!(raw(&db), before);
    }
    sql("update asks set doc = substr(doc, 2) where id = 'frozen'");
    let s = Store::open(&db).unwrap();
    assert_eq!(s.list(None, Some("open")).unwrap().len(), 4);
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

// ---- the fields of #62 ----

#[test]
fn refs_come_back_with_the_answer() {
    let mut s = store();
    let mut doc = ask(&ENG, T1);
    doc["refs"] = json!({ "topic": "checkout", "issue": "118", "resume": "agent-7" });
    doc["why"] = json!("The spring sale starts in two weeks.");
    doc["blocks"] = json!("The new checkout page.");
    doc["sensitive"] = json!(false);
    s.push(&ENG, "q", doc.clone(), None).unwrap();
    s.answer_ask("q", answer(Some("a"), "", T1)).unwrap();
    let told = s.unsettled(&ENG).unwrap().remove(0);
    assert_eq!(told.ask.doc["refs"], doc["refs"]);
    assert_eq!(told.ask.doc, doc);
}

/// Where the schema has the cap of a text that an ask has at `field`.
fn schema_cap(field: &str) -> usize {
    let schema = include_str!("../schema/question.schema.json");
    let schema: Value = serde_json::from_str(schema).unwrap();
    let at = match field.split('/').collect::<Vec<_>>()[1..] {
        ["context", _] => "/properties/context/items".into(),
        ["options", _, name] => format!("/$defs/option/properties/{name}"),
        [list, _, name] => format!("/properties/{list}/items/properties/{name}"),
        ["refs", _] => "/properties/refs/additionalProperties".into(),
        _ => format!("/properties{field}"),
    };
    let cap = schema.pointer(&format!("{at}/maxLength"));
    usize::try_from(cap.unwrap().as_u64().unwrap()).unwrap()
}

/// In characters: each of these takes four bytes.
#[test]
fn a_long_text_is_accepted_with_a_warning_and_only_ten_times_that_is_refused() {
    for (field, comfortable, cap) in [
        ("/title", 90, 900),
        ("/question", 200, 2_000),
        ("/why", 300, 3_000),
        ("/blocks", 200, 2_000),
        ("/context/0", 600, 6_000),
        ("/options/1/label", 80, 800),
        ("/options/1/detail", 300, 3_000),
        ("/files/0/name", 100, 1_000),
        ("/refs/topic", 200, 200),
    ] {
        assert_eq!(schema_cap(field), cap, "{field}");
        let mut s = store();
        let file = s.put_blob(b"x", "image/png").unwrap();
        let mut push = |length: usize| {
            let mut doc = ask_showing(&file);
            for (field, was) in [("why", json!("w")), ("blocks", json!("b"))] {
                doc[field] = was;
            }
            doc["refs"] = json!({ "topic": "t" });
            doc["options"][1]["detail"] = json!("d");
            *doc.pointer_mut(field).unwrap() = json!("\u{1F5FA}".repeat(length));
            s.push(&ENG, &format!("q{length}"), doc, None)
        };
        let is_long = |length, limit| {
            let field = field.to_owned();
            vec![LongText {
                field,
                length,
                limit,
            }]
        };
        assert_eq!(push(comfortable).unwrap().long, [], "{field}");
        if cap > comfortable {
            for length in [comfortable + 1, cap] {
                assert_eq!(push(length).unwrap().long, is_long(length, comfortable));
            }
        }
        match push(cap + 1) {
            Err(Error::TooLong { texts, .. }) => assert_eq!(texts, is_long(cap + 1, cap)),
            other => panic!("{field}: {other:?}"),
        }
    }
}

#[test]
fn a_refusal_names_the_first_five_of_the_texts_that_are_too_long() {
    let mut doc = ask(&ENG, T1);
    let label = "x".repeat(801);
    let options = ["a", "b", "c", "d", "e", "f"].map(|key| json!({ "key": key, "label": label }));
    doc["options"] = json!(options);
    match store().push(&ENG, "q", doc, None) {
        Err(Error::TooLong { texts, .. }) => {
            let fields: Vec<_> = texts.into_iter().map(|t| t.field).collect();
            let first = [0, 1, 2, 3, 4].map(|n| format!("/options/{n}/label"));
            assert_eq!(fields, first);
        }
        other => panic!("{other:?}"),
    }
}

/// Until the passkey, no such ask may stand on the board looking as if it could be answered.
#[test]
fn a_sensitive_ask_is_refused_whole_while_there_is_no_passkey() {
    let dir = blob_dir("sensitive");
    let db = dir.join("board.db");
    let mut s = Store::open(&db).unwrap();
    s.push(&ENG, "open", ask(&ENG, T1), None).unwrap();
    let mut doc = ask(&ENG, T1);
    doc["sensitive"] = json!(true);
    let mut draft = doc.clone();
    draft["status"] = json!("draft");
    for (id, doc, version) in [
        ("q", &doc, None),
        ("q", &draft, None),
        ("open", &doc, Some(1)),
    ] {
        assert!(matches!(
            s.push(&ENG, id, doc.clone(), version),
            Err(Error::NeedsPasskey(_))
        ));
    }
    assert!(s.ask("q").unwrap().is_none());
    // One that came in by another way, such as an archive, still takes no answer.
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute(
        "update asks set doc = json_set(doc, '$.sensitive', json('true'))",
        [],
    )
    .unwrap();
    assert!(matches!(
        s.answer_ask("open", answer(Some("a"), "", T1)),
        Err(Error::NeedsPasskey(_))
    ));
    assert!(matches!(
        s.relay(&ENG, relayed("open", Some("a"), "yes")),
        Err(Error::NeedsPasskey(_))
    ));
    assert!(s.answer("open").unwrap().is_none());
    drop((s, conn));
    std::fs::remove_dir_all(&dir).unwrap();
}

// ---- replacing ----

fn replacing(older: &str) -> Value {
    let mut doc = ask(&ENG, T1);
    doc["title"] = json!("Pick the map style, with a third one");
    doc["replaces"] = json!(older);
    doc
}

#[test]
fn a_new_ask_withdraws_the_one_it_replaces_and_a_repeated_push_says_the_same() {
    let mut s = store();
    s.push(&ENG, "old", ask(&ENG, T1), None).unwrap();
    let put_off = s
        .answer_ask("old", answer(Some("later"), "show a third style", T1))
        .unwrap();
    let pushed = s.push(&ENG, "new", replacing("old"), None).unwrap();
    let replaced = pushed.replaced.clone().unwrap();
    assert_eq!(replaced.answer, Some(put_off), "the owner's words are lost");
    let older = s.ask("old").unwrap().unwrap();
    assert_eq!(replaced.ask, older);
    assert_eq!(
        (&older.doc["status"], &older.doc["replacedBy"]),
        (&json!("withdrawn"), &json!("new"))
    );
    assert!(older.doc["withdrawnAt"].is_string());
    let events = s.events_since(2, 10).unwrap();
    let events: Vec<_> = events
        .iter()
        .map(|e| (&*e.kind, e.subject.as_deref()))
        .collect();
    assert_eq!(
        events,
        [("ask.withdrawn", Some("old")), ("ask.pushed", Some("new"))]
    );
    assert_eq!(s.push(&ENG, "new", replacing("old"), None).unwrap(), pushed);
    assert_eq!(s.cursor().unwrap(), 4);

    // Its place was taken once: a correction can't take another's, or give this one up.
    s.push(&ENG, "other", ask(&ENG, T1), None).unwrap();
    for doc in [replacing("other"), ask(&ENG, T1)] {
        assert!(matches!(
            s.push(&ENG, "new", doc, Some(1)),
            Err(Error::ReplacesChanged(_))
        ));
    }
    assert_eq!(s.ask("other").unwrap().unwrap().doc["status"], "open");
    let mut fixed = replacing("old");
    fixed["title"] = json!("Another title");
    s.push(&ENG, "new", fixed, Some(1)).unwrap();
}

#[test]
fn an_answered_ask_is_not_replaced_and_its_answer_comes_with_the_refusal() {
    let mut s = store();
    decided(&mut s, "answered", ask(&ENG, T1));
    decided(&mut s, "reopened", ask(&ENG, T1));
    s.settle(&ENG, "reopened", Some(1), None).unwrap();
    s.reopen("reopened").unwrap();
    let before = (s.list(None, None).unwrap(), s.cursor().unwrap());
    for id in ["answered", "reopened"] {
        match s.push(&ENG, "new", replacing(id), None) {
            Err(Error::Answered { id: named, answer }) => {
                assert_eq!((&*named, &answer.doc["choice"]), (id, &json!("a")));
            }
            other => panic!("{id}: {other:?}"),
        }
    }
    assert_eq!((s.list(None, None).unwrap(), s.cursor().unwrap()), before);
}

#[test]
fn an_ask_that_is_not_the_roles_own_open_one_is_not_replaced() {
    let mut s = ended();
    s.push(&PROD, "foreign", ask(&PROD, T1), None).unwrap();
    s.push(&ENG, "draft", draft("a draft"), None).unwrap();
    s.push(&ENG, "gone", ask(&ENG, T1), None).unwrap();
    s.withdraw(&ENG, "gone", 1, "moot").unwrap();
    s.delete_now("gone").unwrap();
    let before = (s.list(None, None).unwrap(), s.cursor().unwrap());
    let said = [
        ("settled", "ask settled is settled"),
        ("withdrawn", "ask withdrawn is withdrawn"),
        ("draft", "ask draft is draft"),
        ("removed", "ask removed was removed by the owner"),
        ("foreign", "ask foreign belongs to product, not engineering"),
        ("gone", "no ask gone"),
        ("unknown", "no ask unknown"),
    ];
    for (id, why) in said {
        let refused = s.push(&ENG, "new", replacing(id), None).unwrap_err();
        assert_eq!(refused.to_string(), why);
    }
    assert_eq!((s.list(None, None).unwrap(), s.cursor().unwrap()), before);
}

/// Runs both at the same moment, each on a connection of its own as two processes have.
fn at_once<A: Send, B: Send>(
    db: &std::path::Path,
    a: impl FnOnce(&mut Store) -> A + Send,
    b: impl FnOnce(&mut Store) -> B + Send,
) -> (A, B) {
    let start = Barrier::new(2);
    let open = || {
        let store = Store::open(db).unwrap();
        start.wait();
        store
    };
    std::thread::scope(|scope| {
        let a = scope.spawn(|| a(&mut open()));
        let b = scope.spawn(|| b(&mut open()));
        (a.join().unwrap(), b.join().unwrap())
    })
}

/// Whoever is first wins, and the owner's answer is never on an ask that was taken away.
#[test]
fn an_answer_that_lands_while_its_ask_is_replaced_is_not_lost() {
    let dir = blob_dir("replace-race");
    let db = dir.join("board.db");
    let mut s = Store::open(&db).unwrap();
    for round in 0..20 {
        let (old, new) = (format!("old{round}"), format!("new{round}"));
        s.push(&ENG, &old, ask(&ENG, T1), None).unwrap();
        let (pushed, answered) = at_once(
            &db,
            |s| s.push(&ENG, &new, replacing(&old), None),
            |s| s.answer_ask(&old, answer(Some("b"), "", T1)),
        );
        let status = s.ask(&old).unwrap().unwrap().doc["status"].clone();
        match (pushed, answered) {
            (Ok(_), Err(Error::NotOpen { .. })) => assert_eq!(status, "withdrawn"),
            (Err(Error::Answered { answer, .. }), Ok(given)) => {
                assert_eq!((*answer, status), (given, json!("open")));
                assert!(s.ask(&new).unwrap().is_none());
            }
            other => panic!("{other:?}"),
        }
    }
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

// ---- drafts ----

fn draft(title: &str) -> Value {
    let mut doc = with_text("title", title);
    doc["status"] = json!("draft");
    doc
}

/// Also what the page never gets to hear: its cursor stays where it is.
#[test]
fn a_draft_is_for_agents_only() {
    let mut s = store();
    s.push(&ENG, "open", ask(&ENG, T1), None).unwrap();
    let pushed = s.push(&ENG, "q", draft("one"), None).unwrap();
    assert_eq!(s.push(&ENG, "q", draft("one"), None).unwrap(), pushed);
    assert_eq!((s.page_cursor().unwrap(), s.cursor().unwrap()), (1, 2));
    // Any role reads it by its id, which is all a reviewer needs.
    assert_eq!(s.draft("q").unwrap(), pushed.ask);
    assert_eq!(s.list(Some(&ENG), Some("draft")).unwrap(), [pushed.ask]);
    assert!(matches!(
        s.draft("open"),
        Err(Error::NotDraft { status, .. }) if status == "open"
    ));
    for refused in [
        s.answer_ask("q", answer(Some("a"), "", T1)).err(),
        s.remove("q", None).err(),
        s.reopen("q").err(),
        s.delete_now("q").err(),
        s.draft("unknown").err(),
    ] {
        assert!(matches!(refused, Some(Error::NotFound(_))), "{refused:?}");
    }
    assert!(matches!(
        s.settle(&ENG, "q", None, None),
        Err(Error::NotOpen { status, .. }) if status == "draft"
    ));
}

#[test]
fn a_published_draft_reaches_the_owner_after_what_was_asked_meanwhile() {
    let mut s = store();
    s.push(&ENG, "q", draft("one"), None).unwrap();
    s.push(&PROD, "meanwhile", ask(&PROD, T1), None).unwrap();
    let up = s.publish(&ENG, "q", 1).unwrap();
    let open = with_text("title", "one");
    assert_eq!((up.ask.version, &up.ask.doc), (1, &open));
    assert_eq!(s.ask("q").unwrap().unwrap(), up.ask);
    let listed = s.list(None, Some("open")).unwrap();
    let listed: Vec<_> = listed.iter().map(|a| &*a.id).collect();
    assert_eq!(listed, ["meanwhile", "q"]);
    let last = s.events_since(2, 10).unwrap().pop().unwrap();
    assert_eq!(
        (&*last.kind, last.subject.as_deref()),
        ("ask.pushed", Some("q"))
    );
    assert_eq!(s.page_cursor().unwrap(), last.seq);
    assert_eq!(s.publish(&ENG, "q", 1).unwrap(), up, "a repeated call");
    assert_eq!(s.cursor().unwrap(), last.seq);
    s.answer_ask("q", answer(Some("a"), "", T1)).unwrap();
}

#[test]
fn only_the_version_that_was_reviewed_is_published_and_only_by_its_role() {
    let mut s = store();
    s.push(&ENG, "q", draft("one"), None).unwrap();
    let read = s.draft("q").unwrap().version;
    s.push(&ENG, "q", draft("two"), Some(1)).unwrap();
    let conflict = |r: Result<Pushed, Error>, at| matches!(r, Err(Error::Conflict { current, .. }) if current == at);
    assert!(conflict(s.publish(&ENG, "q", read), 2));
    for refused in [
        s.publish(&PROD, "q", 2).err(),
        s.withdraw(&PROD, "q", 2, "moot").err(),
        s.push(&PROD, "q", with_role(draft("x")), Some(2)).err(),
    ] {
        assert!(matches!(refused, Some(Error::WrongRole { .. })));
    }
    assert_eq!(s.draft("q").unwrap().doc, draft("two"));
    s.publish(&ENG, "q", 2).unwrap();
    // An old review publishes nothing more.
    let fixed = with_text("title", "two, corrected");
    s.push(&ENG, "q", fixed, Some(2)).unwrap();
    assert!(conflict(s.publish(&ENG, "q", 2), 3));
    s.withdraw(&ENG, "q", 3, "moot").unwrap();
    let ended = s.publish(&ENG, "q", 4);
    assert!(matches!(ended, Err(Error::NotOpen { .. })));
}

/// A push that also publishes could change the text as it goes up. And what the owner has seen can't be
/// hidden again.
#[test]
fn no_push_turns_a_draft_into_an_open_ask_or_back() {
    let mut s = store();
    s.push(&ENG, "q", draft("one"), None).unwrap();
    assert!(matches!(
        s.push(&ENG, "q", draft("two"), None),
        Err(Error::VersionRequired { current: 1, .. })
    ));
    for version in [None, Some(1)] {
        assert!(matches!(
            s.push(&ENG, "q", with_text("title", "one"), version),
            Err(Error::NotOpen { status, .. }) if status == "draft"
        ));
    }
    s.publish(&ENG, "q", 1).unwrap();
    for version in [None, Some(1)] {
        assert!(matches!(
            s.push(&ENG, "q", draft("one"), version),
            Err(Error::NotDraft { .. })
        ));
    }
    assert_eq!(s.ask("q").unwrap().unwrap().doc["status"], "open");
}

fn with_role(mut doc: Value) -> Value {
    doc["role"] = json!(PROD.as_str());
    doc
}

/// Another session of the same role changes the draft at the moment it is published.
#[test]
fn a_draft_changed_while_it_is_published_never_goes_up_changed() {
    let dir = blob_dir("publish-race");
    let db = dir.join("board.db");
    let mut s = Store::open(&db).unwrap();
    for round in 0..20 {
        let id = format!("q{round}");
        s.push(&ENG, &id, draft("read"), None).unwrap();
        let (published, changed) = at_once(
            &db,
            |s| s.publish(&ENG, &id, 1),
            |s| s.push(&ENG, &id, draft("changed"), Some(1)),
        );
        let now = s.ask(&id).unwrap().unwrap().doc;
        let is = (now["status"].as_str(), now["title"].as_str());
        match (published, changed) {
            (Ok(_), Err(Error::NotDraft { .. })) => assert_eq!(is, (Some("open"), Some("read"))),
            (Err(Error::Conflict { .. }), Ok(_)) => {
                assert_eq!(is, (Some("draft"), Some("changed")));
            }
            other => panic!("{other:?}"),
        }
    }
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// One session withdraws a draft while another publishes it and the owner answers. As a draft it goes
/// without a trace; once the owner has it, it doesn't, and an answer stays.
#[test]
fn a_draft_withdrawn_while_it_is_published_takes_no_answer_with_it() {
    let dir = blob_dir("withdraw-race");
    let db = dir.join("board.db");
    let mut s = Store::open(&db).unwrap();
    for round in 0..20 {
        let id = format!("q{round}");
        s.push(&ENG, &id, draft("one"), None).unwrap();
        let publish_and_answer = |s: &mut Store| {
            s.publish(&ENG, &id, 1)?;
            s.answer_ask(&id, answer(Some("a"), "", T1))
        };
        let (answered, withdrawn) = at_once(&db, publish_and_answer, |s| {
            s.withdraw(&ENG, &id, 1, "moot")
        });
        let left = s.ask(&id).unwrap().map(|ask| ask.doc["status"].clone());
        match (answered, withdrawn) {
            (Err(Error::NotFound(_)), Ok(_)) => assert_eq!(left, None),
            (Err(Error::NotOpen { .. }), Ok(_)) => assert_eq!(left, Some(json!("withdrawn"))),
            (Ok(given), Err(Error::Answered { .. })) => {
                assert_eq!(s.answer(&id).unwrap(), Some(given));
            }
            other => panic!("{other:?}"),
        }
    }
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The older ask stays with the owner for as long as the new one is only a draft.
#[test]
fn a_draft_replaces_the_older_ask_when_it_is_published() {
    let mut s = store();
    s.push(&ENG, "old", ask(&ENG, T1), None).unwrap();
    let mut doc = replacing("nothing-yet");
    doc["status"] = json!("draft");
    s.push(&ENG, "new", doc.clone(), None).unwrap();
    doc["replaces"] = json!("old");
    let pushed = s.push(&ENG, "new", doc, Some(1)).unwrap();
    assert_eq!(pushed.replaced, None);
    s.answer_ask("old", answer(Some("a"), "", T1)).unwrap();
    assert!(matches!(
        s.publish(&ENG, "new", 2),
        Err(Error::Answered { .. })
    ));
    assert!(s.draft("new").is_ok());
    s.answer_ask("old", answer(Some("later"), "", T1)).unwrap();
    let up = s.publish(&ENG, "new", 2).unwrap();
    let older = up.replaced.clone().unwrap();
    assert_eq!(older.ask.doc["status"], "withdrawn");
    assert_eq!(older.answer.unwrap().doc["choice"], "later");
    assert_eq!(s.publish(&ENG, "new", 2).unwrap(), up);
}

#[test]
fn a_withdrawn_draft_goes_at_once_with_its_files_and_its_id_stays_used() {
    let mut s = store();
    let shown = s.put_blob(b"shown", "image/png").unwrap();
    let mut doc = ask_showing(&shown);
    doc["status"] = json!("draft");
    let Pushed { ask: pushed, .. } = s.push(&ENG, "q", doc.clone(), None).unwrap();
    assert!(matches!(
        s.withdraw(&ENG, "q", 7, "moot"),
        Err(Error::Conflict { current: 1, .. })
    ));
    let back = s.withdraw(&ENG, "q", 1, "moot").unwrap();
    assert_eq!((back.ask, back.answer), (pushed, None));
    assert!(s.ask("q").unwrap().is_none());
    assert!(s.blobs().unwrap().is_empty());
    assert!(matches!(
        s.push(&ENG, "q", doc, None),
        Err(Error::IdUsed(_))
    ));
    let kinds: Vec<_> = s.events_since(0, 10).unwrap();
    let kinds: Vec<_> = kinds.iter().map(|e| &*e.kind).collect();
    assert_eq!(kinds, ["draft.pushed", "draft.withdrawn"]);
    assert_eq!(s.page_cursor().unwrap(), 0);
}

#[test]
fn a_forgotten_draft_goes_seven_days_after_its_last_push_and_keeps_its_files_until_then() {
    let (s, set) = store_at(DAY_0);
    let mut s = s.with_blob_quota(5);
    let shown = s.put_blob(b"shown", "image/png").unwrap();
    let mut doc = ask_showing(&shown);
    doc["status"] = json!("draft");
    s.push(&ENG, "q", doc.clone(), None).unwrap();
    // A full quota takes no picture from under a draft.
    assert!(matches!(
        s.put_blob(b"x", "image/png"),
        Err(Error::BlobQuota { .. })
    ));
    set("2026-12-05T10:00:00.000Z");
    doc["title"] = json!("Changed");
    s.push(&ENG, "q", doc, Some(1)).unwrap();
    set("2026-12-12T09:59:59.999Z");
    assert!(s.expire().unwrap().is_empty());
    assert!(s.blob(shown.id).unwrap().is_some());
    set("2026-12-12T10:00:00.000Z");
    assert_eq!(s.expire().unwrap(), ["q"]);
    assert!(s.blobs().unwrap().is_empty());
    let last = s.events_since(0, 10).unwrap().pop().unwrap();
    assert_eq!((&*last.kind, &*last.actor), ("draft.expired", "@board"));
    assert_eq!(s.page_cursor().unwrap(), 0);
}

/// The process dies when the older ask is already withdrawn and the new one not yet logged.
#[test]
fn a_replacement_that_fails_halfway_leaves_both_asks_as_they_were() {
    let dir = blob_dir("replace-halfway");
    let db = dir.join("board.db");
    let mut s = Store::open(&db).unwrap();
    s.push(&ENG, "old", ask(&ENG, T1), None).unwrap();
    let mut doc = replacing("old");
    doc["status"] = json!("draft");
    s.push(&ENG, "drafted", doc, None).unwrap();
    s.push(&ENG, "dropped", draft("x"), None).unwrap();
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch(
        "create trigger t before insert on events when new.kind in ('ask.pushed', 'draft.withdrawn')
         begin select raise(abort, 'dies here'); end",
    )
    .unwrap();
    let before = raw(&db);
    assert!(s.push(&ENG, "new", replacing("old"), None).is_err());
    assert!(s.publish(&ENG, "drafted", 1).is_err());
    assert!(s.withdraw(&ENG, "dropped", 1, "moot").is_err());
    assert_eq!(raw(&db), before);
    conn.execute_batch("drop trigger t").unwrap();
    s.publish(&ENG, "drafted", 1).unwrap();
    assert_eq!(s.ask("old").unwrap().unwrap().doc["replacedBy"], "drafted");
    drop((s, conn));
    std::fs::remove_dir_all(&dir).unwrap();
}

// ---- databases from before #62 ----

/// Schema 5 differs from 4 in nothing but its number. Before it, a paragraph could be of any length.
#[test]
fn a_schema_4_ask_longer_than_the_caps_lives_on() {
    let dir = blob_dir("v4");
    let db = dir.join("board.db");
    let mut s = Store::open(&db).unwrap();
    decided(&mut s, "q", ask(&ENG, T1));
    drop(s);
    let conn = rusqlite::Connection::open(&db).unwrap();
    let long = "x".repeat(20_000);
    conn.execute(
        "update asks set doc = json_set(doc, '$.context[0]', ?1)",
        [&long],
    )
    .unwrap();
    conn.execute_batch(
        "drop table problems; drop table templates; drop table projects; drop table proposals; drop table rules;
         alter table asks drop column session; alter table asks drop column no_role;
         alter table asks drop column who; pragma user_version = 4;",
    )
    .unwrap();
    drop(conn);
    let mut s = Store::open(&db).unwrap();
    s.settle(&ENG, "q", Some(1), None).unwrap();
    let open = s.reopen("q").unwrap();
    assert_eq!(open.doc["context"][0], long);
    // A correction is a push, so it has to shorten the text; the old build's push repeated is one too.
    let mut fixed = open.doc.clone();
    fixed["title"] = json!("Another title");
    for doc in [fixed, open.doc] {
        assert!(matches!(
            s.push(&ENG, "q", doc, Some(open.version)),
            Err(Error::TooLong { .. })
        ));
    }
    s.answer_ask("q", answer(Some("b"), "", T1)).unwrap();
    s.settle(&ENG, "q", Some(2), None).unwrap();
    drop(s);
    let version = |db| rusqlite::Connection::open(db).unwrap();
    let version: i64 = version(&db)
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(version, 12, "an older build would open it");
    std::fs::remove_dir_all(&dir).unwrap();
}

// ---- what a role may name and read (ADR-0014) ----

#[test]
fn an_ask_names_only_files_the_board_has_and_none_of_another_roles() {
    let mut s = store();
    let put = |s: &mut Store, b: &[u8]| s.put_blob(b, "image/png").unwrap();
    let [theirs, own, fresh] = [b"theirs", b"mine!!", b"fresh!"].map(|b| put(&mut s, b));
    let mut foreign = ask_showing(&theirs);
    foreign["role"] = json!(PROD.as_str());
    s.push(&PROD, "theirs", foreign, None).unwrap();
    s.push(&ENG, "mine", ask_showing(&own), None).unwrap();
    let events = s.cursor().unwrap();
    let never = format!("/_blob/{}", "0".repeat(32));
    let refused =
        |s: &mut Store, id: &str, doc: Value, version| match s.push(&ENG, id, doc, version) {
            Err(Error::UnknownFile { field, .. }) => field,
            other => panic!("{other:?}"),
        };
    for url in [theirs.id.url(), never] {
        let mut doc = ask_showing(&fresh);
        let more = json!({ "name": "n", "url": url });
        doc["files"].as_array_mut().unwrap().push(more);
        assert_eq!(refused(&mut s, "q", doc.clone(), None), "/files/1/url");
        assert_eq!(refused(&mut s, "mine", doc, Some(1)), "/files/1/url");
        let mut doc = ask_showing(&fresh);
        doc["data"] = json!({ "deep": [{ "map": url }] });
        assert_eq!(refused(&mut s, "q", doc.clone(), None), "/data");
        doc["status"] = json!("draft");
        assert_eq!(refused(&mut s, "q", doc, None), "/data");
    }
    assert_eq!(s.cursor().unwrap(), events);
    // One of its own asks may be the only one that has it, and a file no ask names yet is nobody's.
    s.push(&ENG, "q", ask_showing(&own), None).unwrap();
    s.push(&ENG, "q2", ask_showing(&fresh), None).unwrap();
}

#[test]
fn a_role_reads_its_own_asks_and_the_drafts_of_others() {
    let mut s = store();
    s.push(&ENG, "open", ask(&ENG, T1), None).unwrap();
    s.push(&ENG, "draft", draft("t"), None).unwrap();
    assert_eq!(s.readable(&PROD, "draft").unwrap().ask.id, "draft");
    assert!(matches!(
        s.readable(&PROD, "open"),
        Err(Error::WrongRole { .. })
    ));
    assert!(matches!(s.readable(&PROD, "none"), Err(Error::NotFound(_))));
    s.answer_ask("open", answer(Some("a"), "", T1)).unwrap();
    assert_eq!(s.readable(&ENG, "open").unwrap().answer.unwrap().version, 1);
    s.publish(&ENG, "draft", 1).unwrap();
    assert!(matches!(
        s.readable(&PROD, "draft"),
        Err(Error::WrongRole { .. })
    ));
}

#[test]
fn a_roles_cursor_moves_with_what_the_owner_does_to_its_asks_and_with_nothing_else() {
    let mut s = store();
    for (role, id) in [(&ENG, "q"), (&PROD, "p")] {
        s.push(role, id, ask(role, T1), None).unwrap();
    }
    let mut last = 0;
    let mut moved = |s: &Store| {
        let now = s.owner_cursor(&ENG).unwrap();
        std::mem::replace(&mut last, now) != now
    };
    assert!(!moved(&s), "a push");
    s.answer_ask("p", answer(Some("a"), "", T1)).unwrap();
    assert!(!moved(&s), "another role's answer");
    s.answer_ask("q", answer(Some("a"), "", T1)).unwrap();
    assert!(moved(&s), "an answer");
    s.settle(&ENG, "q", Some(1), None).unwrap();
    assert!(!moved(&s), "its own settle");
    s.reopen("q").unwrap();
    assert!(moved(&s), "a reopening");
    s.answer_ask("q", answer(Some("a"), "", T1)).unwrap();
    assert!(moved(&s), "a new answer");
    s.settle(&ENG, "q", Some(2), None).unwrap();
    s.delete_now("q").unwrap();
    assert!(!moved(&s), "a deletion, which leaves nothing to do");
    s.push(&ENG, "r", ask(&ENG, T1), None).unwrap();
    s.remove("r", None).unwrap();
    assert!(moved(&s), "a removal");
}

// ---- several options in one answer (ADR-0008) ----

fn several() -> Value {
    let mut ask = ask(&ENG, T1);
    ask["options"] = json!([
        { "key": "a", "label": "Light" }, { "key": "b", "label": "Dark" }, { "key": "c", "label": "Both, by the hour" }
    ]);
    ask["several"] = json!(true);
    ask
}

fn choosing(choices: &[&str], note: &str) -> AnswerIn {
    AnswerIn {
        choices: Some(choices.iter().copied().map(Into::into).collect()),
        ..answer(None, note, T1)
    }
}

#[test]
fn an_ask_that_takes_several_gets_a_list_and_none_of_them_is_an_answer() {
    let mut s = store();
    s.push(&ENG, "q", several(), None).unwrap();
    let saved = s.answer_ask("q", choosing(&["c", "a"], "")).unwrap();
    assert_eq!(
        saved.doc,
        json!({
            "choice": null, "choices": ["a", "c"], "note": "", "at": saved.doc["at"], "for": T1, "askVersion": 1
        })
    );
    // The same boxes in another order are the same answer.
    let again = s.answer_ask("q", choosing(&["a", "c"], "")).unwrap();
    assert_eq!((again.version, s.cursor().unwrap()), (1, 2));
    let none = s.answer_ask("q", choosing(&[], "")).unwrap();
    assert_eq!((none.version, &none.doc["choices"]), (2, &json!([])));
    // Neither of these says anything about the options.
    for other in [answer(Some("later"), "", T1), answer(None, "All of it", T1)] {
        let saved = s.answer_ask("q", other).unwrap();
        assert_eq!(saved.doc.get("choices"), None);
    }
    assert!(matches!(
        s.answer_ask("q", answer(None, "", T1)),
        Err(Error::Invalid(_))
    ));

    // Reopened, the same answer counts anew.
    s.answer_ask("q", choosing(&["b"], "")).unwrap();
    s.settle(&ENG, "q", Some(5), None).unwrap();
    s.reopen("q").unwrap();
    assert_eq!(s.answer("q").unwrap().unwrap().doc["choices"], json!(["b"]));
    let ask_version = pushed_version(&s, "q");
    let same = AnswerIn {
        ask_version,
        ..choosing(&["b"], "")
    };
    let anew = s.answer_ask("q", same).unwrap();
    assert_eq!(anew.doc.get("reopened"), None);
    s.settle(&ENG, "q", Some(anew.version), None).unwrap();
}

#[test]
fn choices_that_do_not_fit_the_ask_are_refused_and_write_nothing() {
    let mut s = store();
    s.push(&ENG, "one", ask(&ENG, T1), None).unwrap();
    s.push(&ENG, "many", several(), None).unwrap();
    let before = s.cursor().unwrap();
    let both = AnswerIn {
        choice: Some("later".into()),
        ..choosing(&["a"], "")
    };
    for (id, given) in [
        ("one", choosing(&["a"], "")),
        ("one", choosing(&[], "")),
        // What a page or a client from before this sends.
        ("many", answer(Some("a"), "", T1)),
        ("many", choosing(&["a", "z"], "")),
        ("many", choosing(&["a", "a"], "")),
        ("many", choosing(&["later"], "")),
        ("many", both),
    ] {
        let told = format!("{id} {given:?}");
        let refused = s.answer_ask(id, given.clone());
        assert!(matches!(refused, Err(Error::Invalid(_))), "{told}");
        let relayed = Relayed {
            choices: given.choices,
            ..relayed(id, given.choice.as_deref(), "so I said")
        };
        let refused = s.relay(&ENG, relayed);
        assert!(matches!(refused, Err(Error::Invalid(_))), "relayed: {told}");
    }
    let mut bare = several();
    bare.as_object_mut().unwrap().remove("options");
    let mut empty = several();
    (empty["options"], empty["recommended"]) = (json!([]), Value::Null);
    let mut odd = several();
    odd["several"] = json!("yes");
    for doc in [bare, empty, odd] {
        assert!(matches!(
            s.push(&ENG, "q", doc, None),
            Err(Error::Invalid(_))
        ));
    }
    assert_eq!(s.cursor().unwrap(), before);
    // `false` is the ask as it always was.
    let mut plain = ask(&ENG, T1);
    plain["several"] = json!(false);
    s.push(&ENG, "plain", plain, None).unwrap();
    s.answer_ask("plain", answer(Some("a"), "", T1)).unwrap();
}

#[test]
fn several_options_are_relayed_with_their_evidence() {
    let mut s = store();
    for id in ["q", "none"] {
        s.push(&ENG, id, several(), None).unwrap();
    }
    let given = |id: &str, choices: &[&str]| Relayed {
        choices: choosing(choices, "").choices,
        ..relayed(id, None, "these")
    };
    let bare = Relayed {
        quote: None,
        ..given("q", &["a"])
    };
    assert!(matches!(s.relay(&ENG, bare), Err(Error::NoEvidence)));
    let done = s.relay(&ENG, given("q", &["b", "a"])).unwrap();
    let kept = done.answer.unwrap().doc;
    assert_eq!(
        (&kept["choice"], &kept["choices"], &kept["auth"]),
        (&Value::Null, &json!(["a", "b"]), &json!("relayed"))
    );
    // A place is evidence too, and none of them needs no words.
    let none = Relayed {
        quote: None,
        link: Some("the chat".into()),
        ..given("none", &[])
    };
    let kept = s.relay(&ENG, none).unwrap().answer.unwrap().doc;
    assert_eq!(kept["choices"], json!([]));
}

/// A build from before `choices` would drop them without a word, so it has to refuse the database.
#[test]
fn a_schema_7_board_keeps_all_it_has_and_shuts_out_the_build_before() {
    let dir = blob_dir("v7");
    common::schema_7_board(&dir);
    let db = dir.join("board.db");
    let rows = |sql: &str| -> Vec<String> {
        let conn = rusqlite::Connection::open(&db).unwrap();
        let mut stmt = conn.prepare(sql).unwrap();
        let rows = stmt.query_map([], |r| r.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    };
    let all = || {
        [
            "select id || version || status || doc from asks order by id",
            "select id || version || doc from answers order by id",
            "select seq || at || actor || kind || payload from events order by seq",
        ]
        .map(rows)
    };
    let before = all();
    assert!(before.iter().all(|rows| !rows.is_empty()));
    drop(Store::open(&db).unwrap());
    assert_eq!(all(), before);
    let number = "select cast(user_version as text) from pragma_user_version";
    assert_eq!(rows(number), ["12"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

// ---- several projects on one board (ADR-0025) ----

fn of(project: &str) -> Role {
    ENG.clone().of(Some(ProjectKey::new(project).unwrap()))
}

fn ask_about(topic: &str) -> Value {
    let mut ask = ask(&ENG, T1);
    ask["refs"] = json!({ "topic": topic });
    ask
}

/// Every way to an ask, with the id that another project's agents use for theirs, and with the whole one.
#[test]
fn the_same_role_and_id_in_two_projects_are_two_and_neither_reaches_the_other() {
    let mut s = store();
    let (shop, cafe) = (of("shop"), of("cafe"));
    // The board's own project is a third one.
    for role in [&shop, &cafe, &ENG] {
        let pushed = s.push(role, "q1", ask_about("Colours"), None).unwrap();
        assert_eq!(pushed.ask.version, 1, "it is new in {}", role.key());
    }
    s.answer_ask("shop:q1", answer(Some("a"), "", T1)).unwrap();
    for role in [&cafe, &ENG] {
        assert_eq!(s.unsettled(role).unwrap().len(), 0);
        assert_eq!(s.owner_cursor(role).unwrap(), 0, "it wakes for nothing");
        assert_eq!(s.list(Some(role), None).unwrap().len(), 1);
        assert!(s.readable(role, "q1").unwrap().answer.is_none());
        let settled = s.settle(role, "q1", Some(1), None);
        assert!(matches!(settled, Err(Error::NotAnswered(_))));
        for id in ["shop:q1", "nobody:q1", ":q1", "shop:shop:q1"] {
            let missing = |refused: Result<(), Error>| {
                assert!(
                    matches!(refused, Err(Error::NotFound(_))),
                    "{id}: {refused:?}"
                );
            };
            missing(s.readable(role, id).map(drop));
            missing(s.settle(role, id, Some(1), None).map(drop));
            missing(s.withdraw(role, id, 1, "moot").map(drop));
            missing(s.publish(role, id, 1).map(drop));
            missing(s.relay(role, relayed(id, Some("a"), "yes")).map(drop));
            missing(s.push(role, id, ask(&ENG, T1), Some(1)).map(drop));
        }
        // Nor does a new ask take the place of another project's.
        let mut taking = ask(&ENG, T1);
        taking["replaces"] = "shop:q1".into();
        assert!(s.push(role, "q2", taking, None).is_err());
    }
    let mine = s.unsettled(&shop).unwrap();
    assert_eq!((mine.len(), &*mine[0].ask.id), (1, "shop:q1"));
    // As it stands in the link to the page.
    s.settle(&shop, "shop:q1", Some(1), None).unwrap();
    for id in ["cafe:q1", "q1"] {
        assert_eq!(s.ask(id).unwrap().unwrap().doc["status"], "open");
    }
}

#[test]
fn an_ask_takes_the_place_of_one_of_its_own_project_and_ids_are_used_up_for_each() {
    let mut s = store();
    let (shop, cafe) = (of("shop"), of("cafe"));
    for role in [&shop, &cafe] {
        s.push(role, "old", ask(&ENG, T1), None).unwrap();
    }
    let mut newer = ask(&ENG, T1);
    newer["replaces"] = "old".into();
    for _ in 0..2 {
        let pushed = s.push(&shop, "new", newer.clone(), None).unwrap();
        assert_eq!(pushed.replaced.unwrap().ask.id, "shop:old");
    }
    assert_eq!(s.ask("shop:old").unwrap().unwrap().doc["replacedBy"], "new");
    assert_eq!(s.ask("cafe:old").unwrap().unwrap().doc["status"], "open");
    s.delete_now("shop:old").unwrap();
    let used = s.push(&shop, "old", ask(&ENG, T1), None);
    assert!(matches!(used, Err(Error::IdUsed(_))));
    s.push(&ENG, "old", ask(&ENG, T1), None).unwrap();
}

#[test]
fn a_file_of_another_project_can_not_be_named() {
    let mut s = store();
    let file = s.put_blob(b"plan", "image/png").unwrap().id;
    let mut showing = ask(&ENG, T1);
    showing["files"] = json!([{ "name": "plan.png", "url": file.url() }]);
    s.push(&of("shop"), "q", showing.clone(), None).unwrap();
    for role in [of("cafe"), ENG.clone()] {
        let refused = s.push(&role, "q", showing.clone(), None);
        assert!(matches!(refused, Err(Error::UnknownFile { .. })), "{role}");
        assert!(s.readable_file(&role, "shop:q", file).is_err());
    }
}

#[test]
fn a_project_says_its_name_and_only_a_new_one_is_written_down() {
    let mut s = store();
    let links = [("pr".to_owned(), "https://a.example/{}".to_owned())].into();
    for _ in 0..2 {
        s.name_project(&of("shop"), " Garden Shop ", &links)
            .unwrap();
    }
    let known = s.projects().unwrap();
    assert_eq!(
        (known.len(), known[0].name.as_deref()),
        (1, Some("Garden Shop"))
    );
    assert_eq!(known[0].ref_links, links);
    assert_eq!(s.events_since(0, 10).unwrap().len(), 1);
    for bad in ["", "  ", &"x".repeat(81)] {
        assert!(s.name_project(&of("shop"), bad, &links).is_err());
    }
    // The board's own has its name from the board's settings.
    s.name_project(&ENG, "Mine", &links).unwrap();
    assert_eq!(s.projects().unwrap().len(), 1);
}

/// By key, in the order of the board.
fn marks(s: &Store) -> Vec<(String, String)> {
    let known = s.projects().unwrap();
    assert!(known
        .iter()
        .zip(0..)
        .all(|(project, at)| project.seen == at));
    let mark = |project: keelboard::model::ProjectInfo| (project.key.to_string(), project.letters);
    known.into_iter().map(mark).collect()
}

/// What tells the projects apart on the page.
#[test]
fn a_project_gets_letters_of_its_own_when_the_board_first_sees_it_and_keeps_them() {
    let mut s = store();
    let mark = |key: &str, letters: &str| (key.to_owned(), letters.to_owned());
    s.meet_own("Guest Shop").unwrap();
    // One by its ask alone, one by its name alone.
    s.push(&of("garden-shop"), "q", ask(&ENG, T1), None)
        .unwrap();
    s.name_project(&of("kk"), "Kitchen Kit", &[].into())
        .unwrap();
    // Cyrillic, and to the eye the same two letters.
    s.name_project(&of("project-0a"), "Квіткова крамниця", &[].into())
        .unwrap();
    let given = [
        mark("guest-shop", "GS"),
        mark("garden-shop", "GA"),
        mark("kk", "KK"),
        mark("project-0a", "КВ"),
    ];
    assert_eq!(marks(&s), given);
    // A name that comes later, or changes, moves no mark.
    s.name_project(&of("garden-shop"), "Zoo", &[].into())
        .unwrap();
    s.push(&of("kk"), "q", ask(&ENG, T1), None).unwrap();
    s.meet_own("Guest Shop").unwrap();
    assert_eq!(marks(&s), given);
    // A push that is refused leaves no project behind.
    let refused = s.push(&of("cafe"), "q", json!({ "title": 1 }), None);
    assert!(refused.is_err());
    assert_eq!(marks(&s), given);
}

#[test]
fn a_hundred_projects_of_one_name_all_have_other_letters() {
    let mut s = store();
    for n in 0..120 {
        s.name_project(&of(&format!("p{n}")), "Shop", &[].into())
            .unwrap();
    }
    let given = marks(&s);
    let letters: BTreeSet<_> = given.iter().map(|(_, letters)| letters).collect();
    assert_eq!(letters.len(), 120);
}

#[test]
fn a_board_that_gets_another_name_keeps_no_empty_project_of_the_old_one() {
    let mut s = store();
    s.meet_own("Shop").unwrap();
    s.push(&of("cafe"), "q", ask(&ENG, T1), None).unwrap();
    s.meet_own("Garden").unwrap();
    let keys: Vec<_> = s.projects().unwrap().into_iter().map(|p| p.key).collect();
    assert_eq!(
        keys.iter().map(|key| key.as_str()).collect::<Vec<_>>(),
        ["cafe", "garden"]
    );
}

// ---- an answer from elsewhere (ADR-0021) ----

fn relayed(id: &str, choice: Option<&str>, quote: &str) -> Relayed {
    Relayed {
        id: id.into(),
        version: 1,
        choice: choice.map(Into::into),
        quote: Some(quote.into()),
        ..Relayed::default()
    }
}

#[test]
fn a_relayed_answer_is_settled_at_once_and_is_never_the_owners_own() {
    let mut s = store();
    s.push(&ENG, "q", ask(&ENG, T1), None).unwrap();
    // Putting it off is no decision, and the owner has gone on since.
    s.answer_ask("q", answer(Some("later"), "", T1)).unwrap();
    let cursor = s.owner_cursor(&ENG).unwrap();
    let given = Relayed {
        link: Some("https://chat.example/walrus".into()),
        record: Some(" docs/log.md ".into()),
        ..relayed("q", Some("a"), " Light, but only by day ")
    };
    let done = s.relay(&ENG, given).unwrap();
    assert_eq!(
        (&done.ask.doc["status"], done.ask.version),
        (&json!("settled"), 2)
    );
    let kept = done.answer.unwrap();
    assert_eq!(
        kept.doc,
        json!({
            "choice": "a", "note": "Light, but only by day", "at": done.ask.doc["settledAt"], "for": T1,
            "askVersion": 1, "record": "docs/log.md", "auth": "relayed",
            "via": { "kind": "relayed", "role": "engineering", "link": "https://chat.example/walrus" }
        })
    );
    assert_eq!(
        (kept.version, s.answer("q").unwrap().as_ref()),
        (2, Some(&kept))
    );
    assert!(s.unsettled(&ENG).unwrap().is_empty());
    assert_eq!(
        s.owner_cursor(&ENG).unwrap(),
        cursor,
        "the owner did nothing here"
    );
    let last = s.events_since(0, 100).unwrap().pop().unwrap();
    assert_eq!((&*last.kind, &*last.actor), ("ask.relayed", "engineering"));
    assert_eq!(
        last.payload,
        json!({ "version": 2, "answer": 2 }),
        "the log keeps no text"
    );

    // Without an option the owner's words are the answer.
    s.push(&ENG, "words", ask(&ENG, T1), None).unwrap();
    let kept = s.relay(&ENG, relayed("words", None, "Neither")).unwrap();
    let kept = kept.answer.unwrap().doc;
    assert_eq!(
        (&kept["choice"], &kept["note"]),
        (&Value::Null, &json!("Neither"))
    );
}

#[test]
fn a_relayed_answer_without_evidence_is_refused_and_writes_nothing() {
    let mut s = store();
    s.push(&ENG, "q", ask(&ENG, T1), None).unwrap();
    let before = s.cursor().unwrap();
    let bare = |choice: Option<&str>, link: Option<&str>| Relayed {
        quote: None,
        link: link.map(Into::into),
        ..relayed("q", choice, "")
    };
    assert!(matches!(
        s.relay(&ENG, bare(Some("a"), None)),
        Err(Error::NoEvidence)
    ));
    let beside = |link: Option<&str>, record: Option<&str>| Relayed {
        link: link.map(Into::into),
        record: record.map(Into::into),
        ..relayed("q", Some("a"), "yes")
    };
    let (long_quote, long_link) = ("q".repeat(MAX_WORDS_CHARS + 1), "l".repeat(501));
    for given in [
        relayed("q", Some("a"), ""),
        relayed("q", Some("a"), " \n"),
        relayed("q", Some("a"), &long_quote),
        bare(Some("a"), Some(" ")),
        bare(Some("a"), Some(&long_link)),
        // An empty text beside good evidence is a mistake too.
        beside(Some(""), None),
        beside(None, Some("")),
        relayed("q", Some("c"), "yes"),
        relayed("q", Some("later"), "not now"),
        // Nobody could say what the answer is.
        bare(None, Some("https://chat.example/1")),
    ] {
        let told = format!("{given:?}");
        assert!(
            matches!(s.relay(&ENG, given), Err(Error::Invalid(_))),
            "{told}"
        );
    }
    assert_eq!(s.cursor().unwrap(), before);
    assert!(s.answer("q").unwrap().is_none());
}

#[test]
fn an_answer_is_relayed_only_to_an_open_ask_of_the_role_at_its_version() {
    let mut s = store();
    s.push(&PROD, "theirs", ask(&PROD, T1), None).unwrap();
    for id in ["corrected", "removed", "acknowledged", "withdrawn"] {
        s.push(&ENG, id, ask(&ENG, T1), None).unwrap();
    }
    let mut other = ask(&ENG, T1);
    other["options"][0]["label"] = json!("Something else");
    s.push(&ENG, "corrected", other, Some(1)).unwrap();
    s.push(&ENG, "draft", draft("d"), None).unwrap();
    s.remove("removed", None).unwrap();
    s.remove("acknowledged", None).unwrap();
    s.settle(&ENG, "acknowledged", None, None).unwrap();
    s.withdraw(&ENG, "withdrawn", 1, "moot").unwrap();
    let before = s.cursor().unwrap();
    for (id, why) in [
        ("theirs", "WrongRole"),
        ("corrected", "Conflict"),
        ("draft", "NotOpen"),
        ("removed", "Removed"),
        ("acknowledged", "Removed"),
        ("withdrawn", "NotOpen"),
        ("nowhere", "NotFound"),
    ] {
        let refused = s.relay(&ENG, relayed(id, Some("a"), "yes")).unwrap_err();
        let refused = format!("{refused:?}");
        assert!(refused.starts_with(why), "{id}: {refused}");
    }
    assert_eq!(s.cursor().unwrap(), before);
}

/// What the owner says here counts, and one press of theirs undoes a relaying for good.
#[test]
fn an_answer_of_the_owners_own_wins_over_a_relayed_one() {
    let mut s = store();
    decided(&mut s, "q", ask(&ENG, T1));
    let own = s.answer("q").unwrap().unwrap();
    match s.relay(&ENG, relayed("q", Some("b"), "dark")) {
        Err(Error::Answered { answer, .. }) => assert_eq!(*answer, own),
        other => panic!("{other:?}"),
    }
    s.settle(&ENG, "q", Some(1), Some("docs/log.md")).unwrap();
    assert!(matches!(
        s.relay(&ENG, relayed("q", Some("b"), "dark")),
        Err(Error::AlreadySettled { record: Some(r), .. }) if r == "docs/log.md"
    ));

    s.push(&ENG, "undone", ask(&ENG, T1), None).unwrap();
    s.relay(&ENG, relayed("undone", Some("a"), "light"))
        .unwrap();
    let cursor = s.owner_cursor(&ENG).unwrap();
    let open = s.reopen("undone").unwrap();
    assert!(
        s.owner_cursor(&ENG).unwrap() > cursor,
        "the agent isn't told"
    );
    let told = s.unsettled(&ENG).unwrap().pop().unwrap().answer.unwrap();
    assert_eq!(
        (&told.doc["reopened"], &told.doc["auth"]),
        (&json!(true), &json!("relayed"))
    );
    let again = Relayed {
        version: open.version,
        ..relayed("undone", Some("a"), "light")
    };
    assert!(matches!(s.relay(&ENG, again), Err(Error::Answered { .. })));
    // Putting it off isn't giving in: the reopening is remembered.
    let later = answer(Some("later"), "", T1);
    s.answer_ask("undone", later).unwrap();
    let again = Relayed {
        version: open.version,
        ..relayed("undone", Some("a"), "light")
    };
    assert!(matches!(s.relay(&ENG, again), Err(Error::Answered { .. })));
    // The same answer, now from the owner, is another one.
    let own = s
        .answer_ask("undone", answer(Some("a"), "light", T1))
        .unwrap();
    assert_eq!(
        (own.version, own.doc.get("auth"), own.doc.get("via")),
        (3, None, None)
    );
}

/// "Later" is in no inbox, so the role may not have read what came with it.
#[test]
fn a_relayed_answer_keeps_what_the_owner_wrote_here_with_later() {
    let mut s = store();
    s.push(&ENG, "q", ask(&ENG, T1), None).unwrap();
    let mut later = answer(Some("later"), "not before the sale", T1);
    later.prepared = with_data(json!({ "marks": [3] })).map(|made| Prepared {
        words_for: Some("b".into()),
        ..made
    });
    let later = s.answer_ask("q", later).unwrap();
    s.relay(&ENG, relayed("q", Some("a"), "light")).unwrap();
    let kept = s.answer("q").unwrap().unwrap().doc["later"].clone();
    assert_eq!(
        (&kept["note"], &kept["wordsFor"]),
        (&json!("not before the sale"), &json!("b"))
    );
    assert_eq!(kept, later.doc);
}

/// The owner presses "Send" while an agent relays, and two sessions of a role relay the same.
#[test]
fn of_an_answer_and_two_relayings_at_once_the_first_stands() {
    let dir = blob_dir("relay-race");
    let db = dir.join("board.db");
    let mut s = Store::open(&db).unwrap();
    for round in 0..20 {
        let (one, two) = (format!("one{round}"), format!("two{round}"));
        for id in [&one, &two] {
            s.push(&ENG, id, ask(&ENG, T1), None).unwrap();
        }
        let (put, own) = at_once(
            &db,
            |s| s.relay(&ENG, relayed(&one, Some("a"), "light")),
            |s| s.answer_ask(&one, answer(Some("b"), "", T1)),
        );
        let choice = s.answer(&one).unwrap().unwrap().doc["choice"].clone();
        match (put, own) {
            (Ok(_), Err(Error::NotOpen { .. })) => assert_eq!(choice, "a"),
            (Err(Error::Answered { .. }), Ok(_)) => assert_eq!(choice, "b"),
            other => panic!("{other:?}"),
        }
        let session = |record: &str| {
            let given = Relayed {
                record: Some(record.into()),
                ..relayed(&two, Some("a"), "light")
            };
            move |s: &mut Store| s.relay(&ENG, given)
        };
        let (first, second) = at_once(&db, session("first"), session("second"));
        let ((Ok(won), Err(lost)) | (Err(lost), Ok(won))) = (first, second) else {
            panic!("both may act");
        };
        let won = won.answer.unwrap().doc["record"].clone();
        assert!(
            matches!(&lost, Error::AlreadySettled { record: Some(r), .. } if json!(r) == won),
            "{lost:?}"
        );
    }
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The owner has put it off, says the agent, in these words.
fn later(id: &str, version: i64, quote: &str) -> Relayed {
    Relayed {
        version,
        later: true,
        ..relayed(id, None, quote)
    }
}

#[test]
fn a_later_from_elsewhere_puts_the_ask_off_and_settles_nothing() {
    let mut s = store();
    s.push(&ENG, "q", ask(&ENG, T1), None).unwrap();
    let cursor = s.owner_cursor(&ENG).unwrap();
    let given = Relayed {
        link: Some("https://chat.example/walrus".into()),
        ..later("q", 1, " Tomorrow ")
    };
    let done = s.relay(&ENG, given.clone()).unwrap();
    assert_eq!((&done.ask.doc, done.ask.version), (&ask(&ENG, T1), 1));
    let kept = done.answer.clone().unwrap();
    assert_eq!(
        kept.doc,
        json!({
            "choice": "later", "note": "Tomorrow", "at": kept.doc["at"], "for": T1, "askVersion": 1,
            "auth": "relayed",
            "via": { "kind": "relayed", "role": "engineering", "link": "https://chat.example/walrus" }
        })
    );
    assert_eq!(s.owner_cursor(&ENG).unwrap(), cursor, "it wakes somebody");
    let last = s.events_since(0, 100).unwrap().pop().unwrap();
    assert_eq!((&*last.kind, &*last.actor), ("ask.relayed", "engineering"));
    assert_eq!(
        last.payload,
        json!({ "version": 1, "answer": 1, "later": true }),
        "the log keeps no text"
    );
    let settled = s.settle(&ENG, "q", Some(1), None);
    assert!(matches!(settled, Err(Error::NotAnswered(_))), "{settled:?}");

    // Its reply was lost.
    let before = s.cursor().unwrap();
    assert_eq!(s.relay(&ENG, given).unwrap(), done);
    assert_eq!(s.cursor().unwrap(), before);
    // They have said something else since.
    let next = s.relay(&ENG, later("q", 1, "On Friday")).unwrap();
    let next = next.answer.unwrap();
    assert_eq!((next.version, &next.doc["note"]), (2, &json!("On Friday")));

    // An agent's quote never comes back as what the owner wrote here.
    let done = s.relay(&ENG, relayed("q", Some("a"), "light")).unwrap();
    assert_eq!(done.answer.unwrap().doc.get("later"), None);

    s.push(&ENG, "own", ask(&ENG, T1), None).unwrap();
    s.relay(&ENG, later("own", 1, "Tomorrow")).unwrap();
    let own = s.answer_ask("own", answer(Some("b"), "", T1)).unwrap();
    assert_eq!((own.version, own.doc.get("auth")), (2, None));
    assert_eq!(s.unsettled(&ENG).unwrap().len(), 1);
    s.settle(&ENG, "own", Some(2), None).unwrap();
}

/// A hook takes a question of the chat off the board before the agent can read what the owner has written.
#[test]
fn an_ask_that_was_taken_back_comes_back_put_off_in_one_write() {
    let mut s = store();
    s.push(&ENG, "q", ask(&ENG, T1), None).unwrap();
    s.withdraw(&ENG, "q", 1, "You went on in the chat.")
        .unwrap();
    let old = s.relay(&ENG, later("q", 1, "Tomorrow"));
    assert!(matches!(old, Err(Error::Conflict { current: 2, .. })));
    let before = s.cursor().unwrap();
    let done = s.relay(&ENG, later("q", 2, "Tomorrow")).unwrap();
    assert_eq!(s.cursor().unwrap(), before + 1);
    assert_eq!((&done.ask.doc, done.ask.version), (&ask(&ENG, T1), 3));
    let kept = done.answer.clone().unwrap();
    assert_eq!(
        (&kept.doc["choice"], &kept.doc["askVersion"]),
        (&json!("later"), &json!(3))
    );
    assert_eq!(s.relay(&ENG, later("q", 2, "Tomorrow")).unwrap(), done);
    // The owner's page has the text of the push.
    let own = s.answer_ask("q", answer(Some("a"), "", T1)).unwrap();
    assert_eq!(own.version, 2);
    s.settle(&ENG, "q", Some(2), None).unwrap();

    // Put off by the owner here before the agent took it back: that is what stands.
    s.push(&ENG, "theirs", ask(&ENG, T1), None).unwrap();
    let own = s
        .answer_ask("theirs", answer(Some("later"), "not before the sale", T1))
        .unwrap();
    let before = s.cursor().unwrap();
    let same = s.relay(&ENG, later("theirs", 1, "Tomorrow")).unwrap();
    assert_eq!(
        (same.answer.as_ref(), s.cursor().unwrap()),
        (Some(&own), before)
    );
    s.withdraw(&ENG, "theirs", 1, "moot").unwrap();
    let back = s.relay(&ENG, later("theirs", 2, "Tomorrow")).unwrap();
    assert_eq!(
        (&back.ask.doc["status"], back.answer),
        (&json!("open"), Some(own))
    );
}

#[test]
fn a_later_from_elsewhere_undoes_nothing_that_the_owner_or_another_session_did() {
    let mut s = store();
    s.push(&PROD, "theirs", ask(&PROD, T1), None).unwrap();
    s.push(&ENG, "draft", draft("d"), None).unwrap();
    for id in ["answered", "settled", "relayed", "reopened"] {
        s.push(&ENG, id, ask(&ENG, T1), None).unwrap();
    }
    for id in ["answered", "settled", "reopened"] {
        s.answer_ask(id, answer(Some("a"), "", T1)).unwrap();
    }
    s.settle(&ENG, "settled", Some(1), None).unwrap();
    s.relay(&ENG, relayed("relayed", Some("a"), "light"))
        .unwrap();
    s.settle(&ENG, "reopened", Some(1), None).unwrap();
    s.reopen("reopened").unwrap();
    for id in ["removed", "acknowledged", "replaced", "deleted"] {
        s.push(&ENG, id, ask(&ENG, T1), None).unwrap();
    }
    s.remove("removed", None).unwrap();
    s.remove("acknowledged", None).unwrap();
    s.settle(&ENG, "acknowledged", None, None).unwrap();
    let mut newer = ask(&ENG, T1);
    newer["replaces"] = "replaced".into();
    s.push(&ENG, "newer", newer, None).unwrap();
    s.withdraw(&ENG, "deleted", 1, "moot").unwrap();
    s.delete_now("deleted").unwrap();
    let before = s.cursor().unwrap();
    for (id, version, why) in [
        ("theirs", 1, "WrongRole"),
        ("draft", 1, "NotOpen"),
        ("answered", 1, "Answered"),
        ("settled", 2, "AlreadySettled"),
        ("relayed", 2, "AlreadySettled"),
        ("reopened", 3, "Answered"),
        ("removed", 2, "Removed"),
        ("acknowledged", 3, "Removed"),
        ("replaced", 2, "NotOpen"),
        ("deleted", 2, "NotFound"),
        ("nowhere", 1, "NotFound"),
    ] {
        let refused = s.relay(&ENG, later(id, version, "Tomorrow")).unwrap_err();
        let refused = format!("{refused:?}");
        assert!(refused.starts_with(why), "{id}: {refused}");
    }
    assert_eq!(s.cursor().unwrap(), before);

    // Once reopened it waits for the owner, also if they put it off themselves then.
    s.answer_ask("reopened", answer(Some("later"), "", T1))
        .unwrap();
    let again = s.relay(&ENG, later("reopened", 3, "Tomorrow"));
    assert!(matches!(again, Err(Error::Answered { .. })), "{again:?}");
}

#[test]
fn a_later_from_elsewhere_is_for_the_session_that_asked_and_says_nothing_else() {
    let mut s = store();
    let both = ["one", "two"];
    let (one, two) = (at(&ENG, "one", &both), at(&ENG, "two", &both));
    for id in ["ones", "ones-back"] {
        s.push(&one, id, ask(&ENG, T1), None).unwrap();
    }
    s.withdraw(&one, "ones-back", 1, "You went on in the chat.")
        .unwrap();
    let before = s.cursor().unwrap();
    // That the other session has ended changes nothing. A caller without a session would take it away from that one.
    let (alone, nobody) = (at(&ENG, "two", &["two"]), Asker::from(&ENG));
    for (by, id, version) in [
        (&two, "ones", 1),
        (&two, "ones-back", 2),
        (&alone, "ones-back", 2),
        (&nobody, "ones", 1),
    ] {
        let refused = s.relay(by, later(id, version, "Tomorrow"));
        assert!(
            matches!(refused, Err(Error::OtherSession(_))),
            "{refused:?}"
        );
    }
    let old = s.relay(&one, later("ones", 2, "Tomorrow"));
    assert!(matches!(old, Err(Error::Conflict { .. })), "{old:?}");
    for given in [
        relayed("ones", Some("a"), "Tomorrow"),
        Relayed {
            choices: Some(Vec::new()),
            ..relayed("ones", None, "Tomorrow")
        },
        Relayed {
            record: Some("docs/12.md".into()),
            ..relayed("ones", None, "Tomorrow")
        },
        relayed("ones", None, " "),
    ] {
        let given = Relayed {
            later: true,
            ..given
        };
        let refused = s.relay(&one, given);
        assert!(matches!(refused, Err(Error::Invalid(_))), "{refused:?}");
    }
    let bare = Relayed {
        quote: None,
        ..later("ones", 1, "")
    };
    assert!(matches!(s.relay(&one, bare), Err(Error::NoEvidence)));
    assert_eq!(s.cursor().unwrap(), before);
    s.relay(&one, later("ones", 1, "Tomorrow")).unwrap();
    s.relay(&one, later("ones-back", 2, "Tomorrow")).unwrap();
}

/// The owner presses "Send" while an agent puts the ask off.
#[test]
fn of_an_answer_and_a_later_from_elsewhere_at_once_the_answer_stands() {
    let dir = blob_dir("later-race");
    let db = dir.join("board.db");
    let mut s = Store::open(&db).unwrap();
    for round in 0..20 {
        let id = format!("q{round}");
        s.push(&ENG, &id, ask(&ENG, T1), None).unwrap();
        let (put, own) = at_once(
            &db,
            |s| s.relay(&ENG, later(&id, 1, "Tomorrow")),
            |s| s.answer_ask(&id, answer(Some("b"), "", T1)),
        );
        own.unwrap();
        assert!(
            matches!(put, Ok(_) | Err(Error::Answered { .. })),
            "{put:?}"
        );
        assert_eq!(s.answer(&id).unwrap().unwrap().doc["choice"], "b");
    }
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

// ---- files that come with a push (ADR-0014) ----

fn upload(byte: u8, size: usize) -> Upload {
    Upload::new("image/png", vec![byte; size])
}

/// An ask that shows the first `n` files of its push.
fn bringing(n: usize) -> Value {
    let mut doc = ask(&ENG, T1);
    let files = (0..n).map(|n| json!({ "name": "shot", "url": format!("upload:{n}") }));
    doc["files"] = files.collect();
    doc
}

#[test]
fn a_push_names_every_file_it_brings_and_none_that_did_not_come() {
    let mut s = store();
    let one = [upload(1, 9)];
    let in_data = |value: &str| {
        let mut doc = bringing(1);
        doc["data"] = json!({ "map": value });
        doc
    };
    for (doc, field) in [
        (bringing(2), "/files/1/url"),
        (in_data("upload:1"), "/data"),
        (in_data("upload:99999999999999999999999"), "/data"),
    ] {
        match s.push_with_files(&ENG, "q", doc, None, &one) {
            Err(Error::UnknownFile { field: named, .. }) => assert_eq!(named, field),
            other => panic!("{other:?}"),
        }
    }
    let two = [upload(1, 9), upload(2, 9)];
    match s.push_with_files(&ENG, "q", in_data("see upload:1"), None, &two) {
        Err(Error::Invalid(told)) => assert!(told.contains("upload:1"), "{told}"),
        other => panic!("{other:?}"),
    }
    assert_eq!((s.cursor().unwrap(), ids(&s).len()), (0, 0));
    // A push that brings none has nothing to put there: in `data` it is the project's own text.
    let mut own = ask(&ENG, T1);
    own["data"] = json!({ "slot": "upload:3" });
    let pushed = s.push(&ENG, "own", own.clone(), None).unwrap();
    assert_eq!(pushed.ask.doc, own);
    assert!(matches!(
        s.push(&ENG, "q", bringing(1), None),
        Err(Error::Invalid(_))
    ));
}

/// A reviewer has seen the id of the file in a draft. The reason for a withdrawal is the one text of an ask
/// that comes after the check of its files.
#[test]
fn a_reason_for_a_withdrawal_opens_no_file_of_another_role() {
    let mut s = store();
    let mut theirs = bringing(1);
    theirs["status"] = json!("draft");
    s.push_with_files(&ENG, "theirs", theirs, None, &[upload(1, 9)])
        .unwrap();
    let file = ids(&s)[0];
    assert!(s.readable_file(&PROD, "theirs", file).unwrap().is_some());
    s.publish(&ENG, "theirs", 1).unwrap();
    s.push(&PROD, "own", ask(&PROD, T1), None).unwrap();
    s.withdraw(&PROD, "own", 1, &file.url()).unwrap();
    assert_eq!(s.readable_file(&PROD, "own", file).unwrap(), None);
    let mut showing = ask(&PROD, T1);
    showing["files"] = json!([{ "name": "shot", "url": file.url() }]);
    assert!(matches!(
        s.push(&PROD, "next", showing, None),
        Err(Error::UnknownFile { .. })
    ));
    // Nor does it keep the file from going with the ask that shows it.
    s.withdraw(&ENG, "theirs", 1, "moot").unwrap();
    s.delete_now("theirs").unwrap();
    assert!(ids(&s).is_empty());
}

/// The names in the blob directory of `dir`.
fn on_disk(dir: &std::path::Path) -> Vec<String> {
    let files = std::fs::read_dir(dir.join("blobs")).unwrap();
    let mut names: Vec<_> = files
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// A board whose quota is taken: `ended` shows a file that can go. The push of two more files, which also
/// replaces `older`, is refused by `fault`, and then the board has to be as it was.
fn refused_push(name: &str, fault: impl Fn(&rusqlite::Connection)) {
    let dir = blob_dir(name);
    let db = dir.join("board.db");
    let mut s = Store::open(&db).unwrap().with_blob_quota(100);
    s.push_with_files(&ENG, "ended", bringing(1), None, &[upload(1, 60)])
        .unwrap();
    s.withdraw(&ENG, "ended", 1, "moot").unwrap();
    s.push(&ENG, "older", ask(&ENG, T1), None).unwrap();
    let (rows, files) = (raw(&db), on_disk(&dir));
    let conn = rusqlite::Connection::open(&db).unwrap();
    fault(&conn);
    let mut doc = bringing(2);
    doc["replaces"] = json!("older");
    // One comes by each way: written ahead, or by the push itself.
    let mut new = [upload(2, 40), upload(3, 40)];
    new[0].stage(&s.staging().unwrap()).unwrap();
    assert!(s
        .push_with_files(&ENG, "q", doc.clone(), None, &new)
        .is_err());
    conn.execute_batch("drop trigger if exists t; drop table if exists child;")
        .unwrap();
    assert_eq!(raw(&db), rows, "{name}");
    let mut left = on_disk(&dir);
    left.retain(|name| !name.ends_with(".tmp"));
    assert_eq!(left, files, "{name}");
    // The same call again, as when the database was busy: nothing else was in its way, and now the old file
    // makes room.
    s.push_with_files(&ENG, "q", doc, None, &new).unwrap();
    drop(new);
    assert_eq!(on_disk(&dir).len(), 2);
    let sizes = s.blobs().unwrap();
    for (blob, byte) in sizes.iter().zip([2, 3]) {
        assert_eq!(s.blob(blob.id).unwrap().unwrap().bytes, [byte; 40]);
    }
    assert_eq!(s.ask("older").unwrap().unwrap().doc["replacedBy"], "q");
    drop((s, conn));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_push_that_fails_at_any_step_leaves_no_file_and_evicts_none() {
    let trigger = |when: &'static str| {
        move |conn: &rusqlite::Connection| {
            let sql =
                format!("create trigger t {when} begin select raise(abort, 'dies here'); end");
            conn.execute_batch(&sql).unwrap();
        }
    };
    refused_push("push-event", trigger("before insert on events"));
    refused_push("push-eviction", trigger("before delete on blobs"));
    refused_push("push-row", trigger("before insert on blobs"));
    // Both files are written, and the commit itself fails.
    refused_push("push-commit", |conn| {
        conn.execute_batch(
            "create table child(id references asks(id) deferrable initially deferred);
             create trigger t after insert on blobs begin insert into child values('nobody'); end",
        )
        .unwrap();
    });
}

/// The same with a volume that can't take a file back: what a kill between the files and the commit leaves.
#[test]
fn files_of_a_push_that_was_killed_before_its_commit_go_at_the_next_start() {
    let dir = blob_dir("push-kill");
    let db = dir.join("board.db");
    let volume = || Undeleting(DirVolume::open(dir.join("blobs")).unwrap());
    let mut s = Store::open(&db).unwrap().with_volume(volume()).unwrap();
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch(
        "create table child(id references asks(id) deferrable initially deferred);
         create trigger t after insert on blobs begin insert into child values('nobody'); end",
    )
    .unwrap();
    let new = [upload(1, 9), upload(2, 9)];
    assert!(s
        .push_with_files(&ENG, "q", bringing(2), None, &new)
        .is_err());
    // Another one was only written ahead.
    let mut ahead = upload(3, 9);
    ahead.stage(&dir.join("blobs")).unwrap();
    std::mem::forget(ahead);
    assert_eq!(on_disk(&dir).len(), 3, "nothing to clean up");
    conn.execute_batch("drop trigger t; drop table child")
        .unwrap();
    drop((s, conn));
    let mut s = Store::open(&db).unwrap();
    assert!(on_disk(&dir).is_empty());
    assert_eq!((s.ask("q").unwrap(), s.cursor().unwrap()), (None, 0));
    s.push_with_files(&ENG, "q", bringing(2), None, &new)
        .unwrap();
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A volume with room for so many more files.
struct Narrow {
    inner: MemVolume,
    left: Arc<AtomicU64>,
    held: Arc<AtomicU64>,
}

impl Volume for Narrow {
    fn write(&mut self, id: BlobId, bytes: &[u8]) -> io::Result<()> {
        let left = self.left.load(Ordering::SeqCst);
        if left == 0 {
            return Err(io::Error::from(io::ErrorKind::StorageFull));
        }
        self.left.store(left - 1, Ordering::SeqCst);
        self.held.fetch_add(1, Ordering::SeqCst);
        self.inner.write(id, bytes)
    }
    fn read(&self, id: BlobId) -> io::Result<Option<Vec<u8>>> {
        self.inner.read(id)
    }
    fn remove(&mut self, id: BlobId) -> io::Result<()> {
        if self.inner.read(id)?.is_some() {
            self.held.fetch_sub(1, Ordering::SeqCst);
        }
        self.inner.remove(id)
    }
    fn recover(&mut self) -> io::Result<Vec<BlobId>> {
        self.inner.recover()
    }
}

#[test]
fn a_disk_that_fills_up_in_the_middle_of_a_push_keeps_none_of_its_files() {
    let [left, held] = [2, 0].map(|n| Arc::new(AtomicU64::new(n)));
    let volume = Narrow {
        inner: MemVolume::default(),
        left: Arc::clone(&left),
        held: Arc::clone(&held),
    };
    let mut s = store().with_volume(volume).unwrap();
    let new = [1, 2, 3].map(|b| upload(b, 9));
    assert!(matches!(
        s.push_with_files(&ENG, "q", bringing(3), None, &new),
        Err(Error::DiskFull(_))
    ));
    assert_eq!(held.load(Ordering::SeqCst), 0, "files left behind");
    assert_eq!((s.ask("q").unwrap(), s.cursor().unwrap()), (None, 0));
    assert!(ids(&s).is_empty());
    left.store(3, Ordering::SeqCst);
    s.push_with_files(&ENG, "q", bringing(3), None, &new)
        .unwrap();
    assert_eq!(held.load(Ordering::SeqCst), 3);
}

#[test]
fn a_push_makes_room_for_its_files_but_never_at_the_cost_of_one_it_names() {
    let mut s = store().with_blob_quota(100);
    for (id, byte) in [("first", 1), ("second", 2)] {
        s.push_with_files(&ENG, id, bringing(1), None, &[upload(byte, 40)])
            .unwrap();
        s.withdraw(&ENG, id, 1, "moot").unwrap();
    }
    let [first, second] = ids(&s)[..] else {
        panic!("two files")
    };
    // The first would go first, but the new ask shows it again.
    let mut doc = bringing(1);
    doc["data"] = json!({ "before": first.url() });
    s.push_with_files(&ENG, "q", doc, None, &[upload(3, 60)])
        .unwrap();
    assert!(s.blob(first).unwrap().is_some());
    assert_eq!(s.blob(second).unwrap(), None);
    // One file fits what is left without the other, and together they don't.
    let held = ids(&s);
    let two = [upload(4, 40), upload(5, 40)];
    s.withdraw(&ENG, "q", 1, "moot").unwrap();
    s.push(
        &ENG,
        "pins",
        ask_showing(&s.blob(first).unwrap().unwrap().meta),
        None,
    )
    .unwrap();
    assert!(matches!(
        s.push_with_files(&ENG, "two", bringing(2), None, &two),
        Err(Error::BlobQuota { size: 80, room: 60 })
    ));
    assert_eq!(ids(&s), held, "a refused push evicted a file");
}

/// The owner has lowered the quota. A push without files needs no room and must not be refused for it.
#[test]
fn a_push_without_files_goes_up_on_a_board_over_its_quota() {
    let mut s = store();
    s.push_with_files(&ENG, "shown", bringing(1), None, &[upload(1, 60)])
        .unwrap();
    s.put_blob(&[2; 60], "image/png").unwrap();
    let held = ids(&s);
    let mut s = s.with_blob_quota(50);
    s.push(&ENG, "q", ask(&ENG, T1), None).unwrap();
    assert_eq!(ids(&s), held);
}

// ---- templates and what they add to an answer (ADR-0017) ----

/// A store that has the template `beds`.
fn store_with_beds() -> Store {
    let example =
        json!({ "beds": [{ "name": "North", "bulbs": 40, "photo?": { "path": "a.png" } }] });
    store().with_templates(one_template("beds", &example))
}

fn beds_ask() -> Value {
    let mut doc = ask(&ENG, T1);
    doc["template"] = json!("beds");
    doc["data"] = json!({ "beds": [{ "name": "North" }, { "name": "South", "bulbs": 12 }] });
    doc
}

/// What the template made for option `b`.
fn made() -> Prepared {
    Prepared {
        words: "Daffodils in the south bed.".into(),
        data: json!({ "south": "daffodils" }).as_object().unwrap().clone(),
        words_for: Some("b".into()),
        template: Some("beds".into()),
        made_for: None,
    }
}

fn made_answer(choice: Option<&str>, prepared: Prepared) -> AnswerIn {
    AnswerIn {
        prepared: Some(prepared),
        ..answer(choice, "", T1)
    }
}

#[test]
fn a_push_names_a_template_the_board_has_and_an_ask_that_is_up_keeps_its_own() {
    let mut s = store();
    match s.push(&ENG, "q", beds_ask(), None) {
        Err(Error::UnknownTemplate { name, known, .. }) => {
            assert_eq!(name, "beds");
            assert_eq!(known, ["compare", "gallery", "table"]);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(s.cursor().unwrap(), 0);
    let mut s = store_with_beds();
    for name in ["", "Beds", "../beds", &"b".repeat(65)] {
        let mut doc = beds_ask();
        doc["template"] = json!(name);
        assert!(matches!(
            s.push(&ENG, "q", doc, None),
            Err(Error::Invalid(_))
        ));
    }
    let up = s.push(&ENG, "q", beds_ask(), None).unwrap().ask;
    assert_eq!(up.doc, beds_ask());
    assert_eq!(s.data_lacks(&up).unwrap(), ["beds[].bulbs: 1 of 2"]);

    // The template is gone. The ask stays, a push that is sent again still succeeds, and the owner answers.
    let mut s = s.with_templates(Templates::default());
    assert_eq!(s.push(&ENG, "q", beds_ask(), None).unwrap().ask.version, 1);
    let mut corrected = beds_ask();
    corrected["question"] = json!("Which bulbs?");
    assert!(matches!(
        s.push(&ENG, "q", corrected, Some(1)),
        Err(Error::UnknownTemplate { .. })
    ));
    s.answer_ask("q", made_answer(Some("b"), made())).unwrap();
}

#[test]
fn an_answer_keeps_what_the_template_made_and_whom_it_was_for() {
    let mut s = store_with_beds();
    s.push(&ENG, "q", beds_ask(), None).unwrap();
    let saved = s.answer_ask("q", made_answer(Some("b"), made())).unwrap();
    let want = json!({
        "choice": "b", "note": "", "at": saved.doc["at"], "for": T1, "askVersion": 1,
        "words": "Daffodils in the south bed.", "data": { "south": "daffodils" }, "wordsFor": "b",
        "template": { "name": "beds" }
    });
    assert_eq!(saved.doc, want);
    assert_eq!(s.answer("q").unwrap().unwrap(), saved);

    // The next answer replaces words and data together, also with none.
    let plain = s.answer_ask("q", answer(Some("a"), "", T1)).unwrap();
    for field in ["words", "data", "wordsFor", "template", "madeFor"] {
        assert!(plain.doc.get(field).is_none(), "{field}");
    }
    // With "later" they wait for their option. Alone, words or data are an answer.
    let later = s.answer_ask("q", made_answer(Some("later"), made()));
    assert_eq!(later.unwrap().doc["wordsFor"], "b");
    for (words, data) in [("Only words.", json!({})), (" ", json!({ "x": 1 }))] {
        let alone = Prepared {
            words: words.into(),
            data: data.as_object().unwrap().clone(),
            ..Prepared::default()
        };
        s.answer_ask("q", made_answer(None, alone)).unwrap();
    }

    // Kept through a correction: the agent learns for which version it was made.
    let mut corrected = beds_ask();
    corrected["question"] = json!("Which bulbs?");
    s.push(&ENG, "q", corrected, Some(1)).unwrap();
    for (made_for, kept) in [(1, json!(1)), (2, Value::Null)] {
        let prepared = Prepared {
            made_for: Some(made_for),
            ..made()
        };
        let given = AnswerIn {
            ask_version: 2,
            ..made_answer(Some("b"), prepared)
        };
        assert_eq!(s.answer_ask("q", given).unwrap().doc["madeFor"], kept);
    }
}

#[test]
fn an_answer_over_a_limit_or_with_words_for_another_option_is_refused_whole() {
    let mut s = store_with_beds();
    s.push(&ENG, "q", beds_ask(), None).unwrap();
    // In characters and in bytes: a Cyrillic letter takes two of these.
    let words = |n| Prepared {
        words: "я".repeat(n),
        ..made()
    };
    let data = |n: usize| Prepared {
        data: json!({ "x": "y".repeat(n - 8) })
            .as_object()
            .unwrap()
            .clone(),
        ..made()
    };
    let most = Prepared {
        data: data(MAX_ANSWER_DATA_BYTES).data,
        ..words(MAX_WORDS_CHARS)
    };
    let full = s.answer_ask("q", made_answer(Some("b"), most)).unwrap();
    assert_eq!(full.doc["data"].to_string().len(), MAX_ANSWER_DATA_BYTES);

    let long = s.answer_ask("q", made_answer(Some("b"), words(MAX_WORDS_CHARS + 1)));
    match long {
        Err(Error::TooLong { texts, .. }) => assert_eq!(
            (&*texts[0].field, texts[0].length, texts[0].limit),
            ("/words", MAX_WORDS_CHARS + 1, MAX_WORDS_CHARS)
        ),
        other => panic!("{other:?}"),
    }
    let big = s.answer_ask("q", made_answer(Some("b"), data(MAX_ANSWER_DATA_BYTES + 1)));
    assert!(
        matches!(big, Err(Error::AnswerDataTooBig { size, .. }) if size == MAX_ANSWER_DATA_BYTES + 1)
    );

    let with = |change: fn(&mut Prepared)| {
        let mut prepared = made();
        change(&mut prepared);
        prepared
    };
    for (choice, prepared) in [
        (Some("a"), made()),
        (None, made()),
        (Some("later"), with(|p| p.words_for = Some("z".into()))),
        (Some("b"), with(|p| p.template = Some("Not a name".into()))),
        (Some("b"), with(|p| p.made_for = Some(0))),
        (Some("b"), with(|p| p.made_for = Some(2))),
        (
            Some("b"),
            with(|p| (p.words, p.data) = (" ".into(), serde_json::Map::new())),
        ),
    ] {
        let case = format!("{choice:?} {prepared:?}");
        let refused = s.answer_ask("q", made_answer(choice, prepared));
        assert!(matches!(refused, Err(Error::Invalid(_))), "{case}");
    }
    assert_eq!(s.answer("q").unwrap().unwrap(), full);
    assert_eq!(s.cursor().unwrap(), 2);
}

fn problem(what: &str) -> Problem {
    Problem {
        what: what.into(),
        line: Some(4),
        when: ProblemWhen::Loading,
    }
}

#[test]
fn a_problem_counts_only_for_the_ask_as_it_stands() {
    let mut s = store_with_beds();
    s.push(&ENG, "q", beds_ask(), None).unwrap();
    s.push(&ENG, "plain", ask(&ENG, T1), None).unwrap();
    let quiet = s.owner_cursor(&ENG).unwrap();
    // The ask of the page is another one by now, or has no template.
    s.note_problem("q", T2, 1, problem("x")).unwrap();
    s.note_problem("q", T1, 2, problem("x")).unwrap();
    s.note_problem("plain", T1, 1, problem("x")).unwrap();
    assert!(matches!(
        s.note_problem("gone", T1, 1, problem("x")),
        Err(Error::NotFound(_))
    ));
    assert!(matches!(
        s.note_problem("q", T1, 1, problem(" ")),
        Err(Error::Invalid(_))
    ));
    assert_eq!(s.owner_cursor(&ENG).unwrap(), quiet);
    assert!(s.unsettled(&ENG).unwrap().is_empty());
}

#[test]
fn a_problem_told_twice_is_one_and_a_loop_of_them_ends() {
    let mut s = store_with_beds();
    s.push(&ENG, "q", beds_ask(), None).unwrap();
    let quiet = s.owner_cursor(&ENG).unwrap();
    s.note_problem("q", T1, 1, problem(&"ї".repeat(400)))
        .unwrap();
    let woken = s.owner_cursor(&ENG).unwrap();
    assert!(woken > quiet);
    s.note_problem("q", T1, 1, problem(&"ї".repeat(400)))
        .unwrap();
    assert_eq!(s.owner_cursor(&ENG).unwrap(), woken);
    for n in 0..20 {
        s.note_problem("q", T1, 1, problem(&format!("no. {n}")))
            .unwrap();
    }
    let known = s.problems("q").unwrap().unwrap();
    assert_eq!((known.ask_version, known.seen.len()), (1, 5));
    assert_eq!(known.seen[0], problem(&"ї".repeat(300)));
    assert_eq!(s.cursor().unwrap(), 1 + 5);
    let told = s.unsettled(&ENG).unwrap().remove(0);
    assert_eq!((&*told.ask.id, told.answer), ("q", None));
    let log = s.events_since(0, 100).unwrap();
    assert!(log.iter().all(|e| !e.payload.to_string().contains("no.")));
}

#[test]
fn a_problem_goes_with_its_version_and_with_its_ask() {
    let mut s = store_with_beds();
    s.push(&ENG, "q", beds_ask(), None).unwrap();
    s.note_problem("q", T1, 1, problem("x")).unwrap();
    // The same push again is no new version. A correction is one.
    s.push(&ENG, "q", beds_ask(), None).unwrap();
    assert!(s.problems("q").unwrap().is_some());
    let mut corrected = beds_ask();
    corrected["question"] = json!("Which bulbs?");
    s.push(&ENG, "q", corrected, Some(1)).unwrap();
    // The page still shows version 1: that problem is the old text's.
    let cursor = s.owner_cursor(&ENG).unwrap();
    s.note_problem("q", T1, 1, problem("late")).unwrap();
    assert_eq!(s.owner_cursor(&ENG).unwrap(), cursor);
    assert!(s.problems("q").unwrap().is_none());
    s.note_problem("q", T1, 2, problem("again")).unwrap();
    assert_eq!(s.problems("q").unwrap().unwrap().ask_version, 2);
    // The owner's removal is all there is to say then.
    s.remove("q", None).unwrap();
    assert!(s.problems("q").unwrap().is_none());

    s.push(&ENG, "settled", beds_ask(), None).unwrap();
    s.note_problem("settled", T1, 1, problem("x")).unwrap();
    s.answer_ask("settled", answer(Some("a"), "", T1)).unwrap();
    s.settle(&ENG, "settled", Some(1), None).unwrap();
    s.note_problem("settled", T1, 1, problem("too late"))
        .unwrap();
    assert_eq!(s.problems("settled").unwrap().unwrap().seen.len(), 1);
    s.delete_now("settled").unwrap();
    assert!(s.problems("settled").unwrap().is_none());
}

/// `project` becomes `data`, and nothing else moves.
#[test]
fn a_schema_5_database_keeps_every_ask_and_answer_with_its_data() {
    let dir = blob_dir("v5");
    common::schema_5_board(&dir);
    let db = dir.join("board.db");
    let docs = |table: &str| -> Vec<(String, i64, Value)> {
        let conn = rusqlite::Connection::open(&db).unwrap();
        let sql = format!("select id, version, doc from {table} order by rowid");
        let mut stmt = conn.prepare(&sql).unwrap();
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)));
        rows.unwrap()
            .map(|row| row.unwrap())
            .map(|(id, version, doc)| (id, version, serde_json::from_str(&doc).unwrap()))
            .collect()
    };
    let renamed = |table: &str| -> Vec<_> {
        let mut rows = docs(table);
        for (_, _, doc) in &mut rows {
            let fields = doc.as_object_mut().unwrap();
            if let Some(project) = fields.remove("project") {
                assert!(fields.insert("data".into(), project).is_none());
            }
        }
        rows
    };
    let (asks, answers) = (renamed("asks"), renamed("answers"));
    let with_data = |rows: &[(String, i64, Value)]| {
        let rows = rows.iter().filter(|(_, _, doc)| doc.get("data").is_some());
        rows.count()
    };
    assert_eq!((asks.len(), with_data(&asks)), (9, 8));
    assert_eq!((answers.len(), with_data(&answers)), (5, 4));

    let mut s = Store::open(&db).unwrap();
    assert_eq!((docs("asks"), docs("answers")), (asks, answers));
    assert_eq!(s.cursor().unwrap(), 19);
    let marks =
        json!({ "marks": { "m1": { "choice": "a", "note": "too близько" } }, "project": 2 });
    let taken = s.settle(&ENG, "answered", Some(1), None).unwrap();
    assert_eq!(taken.answer.unwrap().doc["data"], marks);
    // A file that only the data names stays with its ask.
    let open = s.ask("open").unwrap().unwrap().doc;
    let map = BlobId::from_url(open["data"]["map"].as_str().unwrap()).unwrap();
    assert!(s.blob(map).unwrap().is_some());
    // The client's push, sent again after the upgrade under the new name, is the same one.
    assert_eq!(s.push(&ENG, "open", open, None).unwrap().ask.version, 1);
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The asks are rewritten before the migration meets the broken answer.
#[test]
fn a_schema_5_migration_that_fails_midway_changes_nothing() {
    let dir = blob_dir("v5-fails");
    common::schema_5_board(&dir);
    let db = dir.join("board.db");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch("update answers set doc = '{' || doc where id = 'plain'")
        .unwrap();
    let before = raw(&db);
    assert!(matches!(Store::open(&db), Err(Error::Db(_))));
    assert_eq!(raw(&db), before);
    conn.execute_batch("update answers set doc = substr(doc, 2) where id = 'plain'")
        .unwrap();
    drop(conn);
    let s = Store::open(&db).unwrap();
    assert!(s.ask("open").unwrap().unwrap().doc.get("project").is_none());
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

// ---- templates that agents save (ADR-0017) ----

/// The file of the template `seats`, another one for each `title`.
fn seats(title: &str) -> String {
    template_file(title, &json!({ "rows": [{ "name": "Row 1" }] }))
}

/// An ask that names `seats`.
fn seats_ask(question: &str) -> Value {
    let mut doc = ask(&ENG, T1);
    doc["question"] = json!(question);
    doc["template"] = json!("seats");
    doc["data"] = json!({ "rows": [{ "name": "Row 1" }, {}] });
    doc
}

/// The owner's answer with what `seats` made, for the ask at `version`.
fn seats_answer(version: i64, made_for: Option<i64>) -> AnswerIn {
    let prepared = Prepared {
        template: Some("seats".into()),
        made_for,
        ..made()
    };
    AnswerIn {
        ask_version: version,
        ..made_answer(Some("b"), prepared)
    }
}

fn versions(s: &Store, name: &str) -> Vec<i64> {
    let known = (1..20).filter(|n| s.template(&ENG, name, Some(*n)).is_ok());
    known.collect()
}

fn kept(s: &Store, id: &str) -> Value {
    s.ask(id).unwrap().unwrap().doc["templateVersion"].clone()
}

#[test]
fn a_template_that_nobody_could_use_is_refused_in_its_own_words() {
    let mut s = store();
    let words =
        |s: &mut Store, name: &str, html: &str| match save_template(s, &ENG, name, html, None) {
            Err(Error::Invalid(words)) => words,
            other => panic!("{name}: {other:?}"),
        };
    for name in ["", "Seats", "-a", "a b", "../a", &"a".repeat(65)] {
        assert!(words(&mut s, name, &seats("x")).contains("name"), "{name}");
    }
    let whole = seats("x");
    let untitled = whole.replace("title>", "b>");
    assert!(words(&mut s, "seats", &untitled).contains("no <title>"));
    let plain = whole.replace("id=\"example\"", "id=\"sample\"");
    assert!(words(&mut s, "seats", &plain).contains("no example"));

    // With the line that the board writes, so that the file it gives back can be saved again.
    let line = "<meta name=\"keelboard\" content=\"1\">";
    let room = MAX_TEMPLATE_BYTES - whole.len() - line.len();
    let most = whole.clone() + &" ".repeat(room);
    match save_template(&mut s, &ENG, "seats", &(most.clone() + " "), None) {
        Err(Error::TemplateTooBig { size, limit, .. }) => {
            assert_eq!((size, limit), (MAX_TEMPLATE_BYTES + 1, MAX_TEMPLATE_BYTES));
        }
        other => panic!("{other:?}"),
    }
    let newer = whole.replace(
        "</title>",
        "</title><meta name=\"keelboard\" content=\"2\">",
    );
    assert!(matches!(
        save_template(&mut s, &ENG, "seats", &newer, None),
        Err(Error::NewerInterface {
            wanted: 2,
            known: 1,
            ..
        })
    ));
    assert_eq!(s.cursor().unwrap(), 0);
    assert_eq!(
        save_template(&mut s, &ENG, "seats", &most, None).unwrap(),
        1
    );
    let kept = s.template(&ENG, "seats", None).unwrap().html;
    assert_eq!(kept.len(), MAX_TEMPLATE_BYTES);
    assert_eq!(
        save_template(&mut s, &ENG, "seats", &kept, None).unwrap(),
        1
    );
}

/// The board's line would have gone into the example, and no list or import could have read it again.
#[test]
fn a_title_in_the_example_or_a_script_is_text() {
    let mut s = store();
    let example = json!({ "icon": "<title>a</title>", "note": "</p><!--" });
    let html = format!(
        "<script type=\"application/json\" id=\"example\">{example}</script>\n\
         <script>document.body.innerHTML = '<title>' + 1 + '</title>';</script>\n<title>Icons</title>"
    );
    save_template(&mut s, &ENG, "icons", &html, None).unwrap();
    let mut ask = ask(&ENG, T1);
    ask["template"] = json!("icons");
    ask["data"] = json!({ "icon": "x" });
    let pushed = s.push(&ENG, "q", ask, None).unwrap().ask;
    assert_eq!(s.data_lacks(&pushed).unwrap(), ["note"]);
    let listed = s.templates(&ENG).unwrap().pop().unwrap();
    assert_eq!((&*listed.about, listed.example), ("Icons", Some(example)));
    let kept = s.template(&ENG, "icons", None).unwrap().html;
    assert_eq!(
        kept.replace("<meta name=\"keelboard\" content=\"1\">", ""),
        html
    );
}

#[test]
fn a_list_keeps_little_of_a_long_title_and_a_large_example() {
    let mut s = store();
    let example = json!({ "rows": "x".repeat(3_000) });
    let html = template_file(&"ї".repeat(100_000), &example);
    save_template(&mut s, &ENG, "long", &html, None).unwrap();
    let listed = s.templates(&ENG).unwrap().pop().unwrap();
    assert_eq!(listed.about, "ї".repeat(300) + "…");
    assert!(listed.about.capacity() < 2_000);
    assert_eq!((listed.example, listed.example_bytes), (None, 3_011));
}

/// As a file that an earlier version took for one.
#[test]
fn a_template_that_cant_be_read_takes_no_other_out_of_the_list() {
    let name = format!("keelboard-unreadable-{}", std::process::id());
    let dir = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("board.db");
    let mut s = Store::open(path.to_str().unwrap()).unwrap();
    for name in ["bad", "good"] {
        save_template(&mut s, &ENG, name, &seats(name), None).unwrap();
    }
    let conn = rusqlite::Connection::open(&path).unwrap();
    let broken = "update templates set html = '<title>x</title>' where name = 'bad'";
    assert_eq!(conn.execute(broken, []).unwrap(), 1);
    let listed = s.templates(&ENG).unwrap();
    assert_eq!(listed.len(), 5);
    let about = |name: &str| {
        let found = listed.iter().find(|listed| listed.name == name).unwrap();
        found.about.clone()
    };
    assert!(about("bad").starts_with("Can't be read: "));
    assert_eq!(about("good"), "good");

    let mut ask = ask(&ENG, T1);
    ask["template"] = json!("bad");
    let pushed = s.push(&ENG, "q", ask, None).unwrap().ask;
    assert_eq!(s.data_lacks(&pushed).unwrap(), Vec::<String>::new());
    drop((s, conn));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_same_template_again_changes_nothing() {
    let mut s = store();
    assert_eq!(
        save_template(&mut s, &ENG, "seats", &seats("A"), None).unwrap(),
        1
    );
    let before = s.cursor().unwrap();
    let read = s.template(&ENG, "seats", None).unwrap();
    assert!(read
        .html
        .contains("</title><meta name=\"keelboard\" content=\"1\">\n"));
    // As it was sent and as it was read, whoever sends it and whatever version they name.
    for (html, version) in [
        (&seats("A"), None),
        (&read.html, None),
        (&read.html, Some(7)),
    ] {
        assert_eq!(
            save_template(&mut s, &PROD, "seats", html, version).unwrap(),
            1
        );
    }
    // Nor does it ask the owner again.
    assert_eq!(s.cursor().unwrap(), before);
}

#[test]
fn another_template_under_a_used_name_names_the_version() {
    let mut s = store();
    save_template(&mut s, &ENG, "seats", &seats("A"), None).unwrap();
    assert!(matches!(
        save_template(&mut s, &PROD, "seats", &seats("B"), None),
        Err(Error::TemplateExists { current: 1, .. })
    ));
    assert!(matches!(
        save_template(&mut s, &PROD, "seats", &seats("B"), Some(2)),
        Err(Error::TemplateMoved {
            current: 1,
            given: 2,
            ..
        })
    ));
    assert!(matches!(
        save_template(&mut s, &PROD, "saets", &seats("B"), Some(1)),
        Err(Error::NoTemplate { .. })
    ));
    // Any role may, and a reply that was lost can be asked for again.
    for _ in 0..2 {
        assert_eq!(
            save_template(&mut s, &PROD, "seats", &seats("B"), Some(1)).unwrap(),
            2
        );
    }
    assert!(s
        .template(&ENG, "seats", None)
        .unwrap()
        .html
        .contains("<title>B"));
    assert!(matches!(
        s.template(&ENG, "seats", Some(1)),
        Err(Error::NoTemplate {
            version: Some(1),
            ..
        })
    ));
}

/// Two agents pick one name by chance, at the same moment and through connections of their own.
#[test]
fn of_proposals_for_one_name_at_once_each_role_has_one_before_the_owner() {
    let dir = blob_dir("two-save");
    let db = dir.join("board.db");
    drop(Store::open(&db).unwrap());
    let start = Barrier::new(4);
    let save = |n: usize| {
        let mut s = Store::open(&db).unwrap();
        start.wait();
        let role = if n.is_multiple_of(2) { &ENG } else { &PROD };
        propose(&mut s, role, "seats", &seats(&n.to_string()), None).unwrap()
    };
    let proposed: Vec<_> = std::thread::scope(|threads| {
        let agents: Vec<_> = (0..4).map(|n| threads.spawn(move || save(n))).collect();
        let agents = agents.into_iter();
        agents.map(|agent| agent.join().unwrap()).collect()
    });
    let mut versions: Vec<_> = proposed.iter().map(|one| one.version).collect();
    versions.sort_unstable();
    assert_eq!(versions, [1, 2, 3, 4]);
    let mut s = Store::open(&db).unwrap();
    let open = s.list(None, Some("open")).unwrap();
    let mut roles: Vec<_> = open.iter().map(|ask| &ask.doc["role"]).collect();
    roles.sort_by_key(|role| role.to_string());
    assert_eq!(roles, ["engineering", "product"]);
    // The owner's last yes counts, and the other one is still there to come back to.
    for ask in &open {
        s.answer_ask(&ask.id, from_page(&s, &ask.id, "a")).unwrap();
    }
    let in_set = |s: &Store| s.template(&ENG, "seats", None).map(|file| file.version);
    let of = |n: usize| open[n].doc["templateVersion"].as_i64().unwrap();
    assert_eq!(in_set(&s).unwrap(), of(1));
    // A no to the first one takes nothing from the second, and what that gives way to is no longer the first.
    s.answer_ask(&open[0].id, from_page(&s, &open[0].id, "b"))
        .unwrap();
    assert_eq!(in_set(&s).unwrap(), of(1));
    s.answer_ask(&open[1].id, from_page(&s, &open[1].id, "b"))
        .unwrap();
    assert!(matches!(in_set(&s), Err(Error::NoTemplate { .. })));
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_ask_keeps_its_template_through_a_change_and_a_removal() {
    let mut s = store();
    save_template(&mut s, &ENG, "seats", &seats("A"), None).unwrap();
    for id in ["open", "answered", "corrected"] {
        let up = s.push(&ENG, id, seats_ask("One?"), None).unwrap().ask;
        assert_eq!(up.doc["templateVersion"], 1);
    }
    s.answer_ask("answered", seats_answer(1, None)).unwrap();
    save_template(&mut s, &PROD, "seats", &seats("B"), Some(1)).unwrap();
    s.push(&ENG, "corrected", seats_ask("Two?"), Some(1))
        .unwrap();
    s.push(&ENG, "new", seats_ask("One?"), None).unwrap();
    // One more that nobody ever used.
    save_template(&mut s, &PROD, "seats", &seats("C"), Some(2)).unwrap();
    remove_template(&mut s, &PROD, "seats", 3).unwrap();

    let held = ["open", "answered", "corrected", "new"].map(|id| kept(&s, id));
    assert_eq!(held, [1, 1, 2, 2]);
    assert_eq!(versions(&s, "seats"), [1, 2]);
    let shows = |id: &str, version, title: &str| {
        let (_, html) = s.framed(id, T1, version).unwrap();
        assert!(html.contains(&format!("<title>{title}</title>")), "{id}");
    };
    shows("open", 1, "A");
    shows("answered", 1, "A");
    shows("corrected", 2, "B");
    let up = s.ask("open").unwrap().unwrap();
    assert_eq!(s.data_lacks(&up).unwrap(), ["rows[].name: 1 of 2"]);

    // A push that is sent again finds its ask, and a new one finds no template.
    assert_eq!(
        s.push(&ENG, "open", seats_ask("One?"), None)
            .unwrap()
            .ask
            .version,
        1
    );
    for (id, version) in [("another", None), ("open", Some(1))] {
        match s.push(&ENG, id, seats_ask("Three?"), version) {
            Err(Error::UnknownTemplate { known, .. }) => {
                assert_eq!(known, ["compare", "gallery", "table"]);
            }
            other => panic!("{other:?}"),
        }
    }
    assert!(matches!(
        s.template(&ENG, "seats", None),
        Err(Error::NoTemplate { .. })
    ));
}

#[test]
fn an_older_version_goes_with_the_last_that_needs_it() {
    let mut s = store();
    let replaced = |s: &mut Store, title: &str| {
        let current = s.template(&ENG, "seats", None).unwrap().version;
        save_template(s, &ENG, "seats", &seats(title), Some(current)).unwrap();
    };
    save_template(&mut s, &ENG, "seats", &seats("1"), None).unwrap();
    s.push(&ENG, "q", seats_ask("One?"), None).unwrap();
    s.answer_ask("q", seats_answer(1, None)).unwrap();
    replaced(&mut s, "2");
    // The ask moves on, and the answer is still from version 1.
    s.push(&ENG, "q", seats_ask("Two?"), Some(1)).unwrap();
    assert_eq!(versions(&s, "seats"), [1, 2]);
    let template = |s: &Store| s.answer("q").unwrap().unwrap().doc["template"].clone();
    assert_eq!(template(&s), json!({ "name": "seats", "version": 1 }));
    // Kept through the correction, it is still the one that made it.
    s.answer_ask("q", seats_answer(2, Some(1))).unwrap();
    assert_eq!(template(&s), json!({ "name": "seats", "version": 1 }));
    s.answer_ask("q", seats_answer(2, Some(2))).unwrap();
    assert_eq!(template(&s), json!({ "name": "seats", "version": 2 }));
    assert_eq!(versions(&s, "seats"), [2]);

    replaced(&mut s, "3");
    s.settle(&ENG, "q", Some(3), None).unwrap();
    assert_eq!(versions(&s, "seats"), [2, 3]);
    s.delete_now("q").unwrap();
    assert_eq!(versions(&s, "seats"), [3]);

    // The owner removes one, and that ask stays until its role has seen it.
    s.push(&ENG, "gone", seats_ask("One?"), None).unwrap();
    replaced(&mut s, "4");
    s.remove("gone", None).unwrap();
    assert_eq!(versions(&s, "seats"), [3, 4]);
    let mut draft = seats_ask("Draft?");
    draft["status"] = json!("draft");
    s.push(&ENG, "draft", draft, None).unwrap();
    replaced(&mut s, "5");
    // What was reviewed goes up, the template too.
    s.publish(&ENG, "draft", 1).unwrap();
    assert_eq!(kept(&s, "draft"), 4);
    s.answer_ask("draft", seats_answer(1, None)).unwrap();
    assert_eq!(
        s.answer("draft").unwrap().unwrap().doc["template"]["version"],
        4
    );
    let mut s = s.with_clock(|| "2027-12-08T10:00:00.000Z".into());
    s.settle(&ENG, "draft", Some(1), None).unwrap();
    s.settle(&ENG, "gone", None, None).unwrap();
    let mut s = s.with_clock(|| "2027-12-16T10:00:00.000Z".into());
    assert_eq!(s.expire().unwrap().len(), 2);
    assert_eq!(versions(&s, "seats"), [5]);
}

/// The owner's marks from version 1 are kept beside the relayed answer, and come back with a reopening.
#[test]
fn a_version_stays_for_the_later_that_a_relayed_answer_took_the_place_of() {
    let mut s = store();
    save_template(&mut s, &ENG, "seats", &seats("1"), None).unwrap();
    s.push(&ENG, "q", seats_ask("One?"), None).unwrap();
    let mut later = seats_answer(1, None);
    later.choice = Some("later".into());
    s.answer_ask("q", later).unwrap();
    save_template(&mut s, &ENG, "seats", &seats("2"), Some(1)).unwrap();
    s.push(&ENG, "q", seats_ask("Two?"), Some(1)).unwrap();
    let given = Relayed {
        version: 2,
        ..relayed("q", Some("a"), "light")
    };
    s.relay(&ENG, given).unwrap();
    assert_eq!(versions(&s, "seats"), [1, 2]);
    s.delete_now("q").unwrap();
    assert_eq!(versions(&s, "seats"), [2]);
}

/// Its agent has mended the template of an ask that is up, and has nothing to change in the ask.
#[test]
fn the_same_ask_at_its_version_takes_the_mended_template() {
    let mut s = store();
    save_template(&mut s, &ENG, "seats", &seats("Broken"), None).unwrap();
    s.push(&ENG, "q", seats_ask("One?"), None).unwrap();
    s.note_problem("q", T1, 1, problem("x is not a function"))
        .unwrap();
    save_template(&mut s, &ENG, "seats", &seats("Mended"), Some(1)).unwrap();
    // Without a version it is the first push, sent again.
    assert_eq!(
        s.push(&ENG, "q", seats_ask("One?"), None)
            .unwrap()
            .ask
            .version,
        1
    );
    // The reply may get lost.
    for _ in 0..2 {
        let up = s.push(&ENG, "q", seats_ask("One?"), Some(1)).unwrap().ask;
        assert_eq!((up.version, &up.doc["templateVersion"]), (2, &json!(2)));
    }
    assert!(s.problems("q").unwrap().is_none());
    // With the current one there is nothing to take.
    assert_eq!(
        s.push(&ENG, "q", seats_ask("One?"), Some(2))
            .unwrap()
            .ask
            .version,
        2
    );
    let mut forged = seats_ask("Forged?");
    forged["templateVersion"] = json!(1);
    let refused = s.push(&ENG, "q", forged, Some(2)).unwrap_err().to_string();
    assert!(
        refused.contains("only the board writes templateVersion"),
        "{refused}"
    );
}

#[test]
fn a_removal_names_the_version_and_a_number_never_comes_twice() {
    let mut s = store();
    save_template(&mut s, &ENG, "seats", &seats("A"), None).unwrap();
    assert!(matches!(
        remove_template(&mut s, &ENG, "seats", 2),
        Err(Error::TemplateMoved {
            current: 1,
            given: 2,
            ..
        })
    ));
    for _ in 0..2 {
        remove_template(&mut s, &PROD, "seats", 1).unwrap();
    }
    assert!(matches!(
        remove_template(&mut s, &ENG, "seats", 2),
        Err(Error::NoTemplate { .. })
    ));
    assert!(matches!(
        remove_template(&mut s, &ENG, "saets", 1),
        Err(Error::NoTemplate { .. })
    ));
    // The file is the one of version 1, which is gone.
    assert_eq!(
        save_template(&mut s, &ENG, "seats", &seats("A"), None).unwrap(),
        2
    );
    assert!(matches!(
        remove_template(&mut s, &ENG, "seats", 1),
        Err(Error::TemplateMoved { current: 2, .. })
    ));
    let log = s.events_since(0, 100).unwrap().into_iter();
    let log: Vec<_> = log
        .filter(|e| e.kind.starts_with("template."))
        .map(|e| (e.actor, e.kind, e.subject, e.payload["version"].clone()))
        .collect();
    let line = |actor: &str, kind: &str, version: i64| {
        (actor.to_owned(), kind.to_owned(), None, json!(version))
    };
    let want = [
        line("engineering", "template.proposed", 1),
        line("owner", "template.set", 1),
        line("product", "template.proposed", 0),
        line("owner", "template.set", 0),
        line("engineering", "template.proposed", 2),
        line("owner", "template.set", 2),
    ];
    assert_eq!(log, want);
    // It takes no ask its id.
    s.push(&ENG, "seats", seats_ask("One?"), None).unwrap();
}

#[test]
fn a_file_under_one_of_our_names_is_not_ours_and_goes_again() {
    let mut s = store();
    let mut doc = seats_ask("One?");
    doc["template"] = json!("table");
    s.push(&ENG, "before", doc.clone(), None).unwrap();
    let own = s.template(&ENG, "table", None).unwrap();
    assert_eq!(own.version, 0);
    // To start from ours it is read, and sent back as it is it stays ours.
    assert_eq!(
        save_template(&mut s, &ENG, "table", &own.html, None).unwrap(),
        0
    );
    assert!(matches!(
        save_template(&mut s, &ENG, "table", &seats("T"), None),
        Err(Error::TemplateExists { current: 0, .. })
    ));
    assert_eq!(
        save_template(&mut s, &ENG, "table", &seats("T"), Some(0)).unwrap(),
        1
    );
    s.push(&ENG, "after", doc.clone(), None).unwrap();
    let is_ours = |s: &Store, id: &str| {
        let (ask, _) = s.framed(id, T1, 1).unwrap();
        s.is_framed_by_ours(&ask, false)
    };
    assert_eq!((is_ours(&s, "before"), is_ours(&s, "after")), (true, false));
    assert_eq!(
        (kept(&s, "before"), kept(&s, "after")),
        (Value::Null, json!(1))
    );
    let listed = |s: &Store| -> Vec<_> {
        let all = s.templates(&ENG).unwrap().into_iter();
        all.map(|one| (one.name, one.version)).collect()
    };
    let named = |name: &str, version| (name.to_owned(), version);
    assert_eq!(
        listed(&s),
        [named("compare", 0), named("gallery", 0), named("table", 1)]
    );

    remove_template(&mut s, &ENG, "table", 1).unwrap();
    assert_eq!(s.template(&ENG, "table", None).unwrap(), own);
    assert!(!is_ours(&s, "after"));
    s.push(&ENG, "again", doc, None).unwrap();
    assert!(is_ours(&s, "again"));
    // The removal is done; ours can't go.
    remove_template(&mut s, &ENG, "table", 1).unwrap();
    for (name, version) in [("table", 0), ("gallery", 0)] {
        let refused = remove_template(&mut s, &ENG, name, version);
        assert!(
            matches!(refused, Err(Error::Invalid(_))),
            "{name}: {refused:?}"
        );
    }
}

// ---- the owner's yes to a template (ADR-0017) ----

fn in_set(s: &Store, role: &Role, name: &str) -> Option<i64> {
    let all = s.templates(role).unwrap().into_iter();
    all.map(|one| (one.name, one.version))
        .collect::<HashMap<_, _>>()
        .remove(name)
}

fn says(s: &mut Store, id: &str, choice: &str) {
    let answer = from_page(s, id, choice);
    s.answer_ask(id, answer).unwrap();
}

#[test]
fn a_proposed_template_can_be_used_from_the_owners_yes_and_not_before() {
    let mut s = store();
    let proposed = propose(&mut s, &ENG, "seats", &seats("A"), None).unwrap();
    let ask = proposed.ask.unwrap().ask;
    assert_eq!((&*ask.id, proposed.version), ("template-seats-1", 1));
    let push = |s: &mut Store, id: &str| s.push(&ENG, id, seats_ask("One?"), None);
    let is_unknown = |pushed: keelboard::Result<Pushed>| matches!(pushed, Err(Error::UnknownTemplate { known, .. }) if known.len() == 3);
    assert!(is_unknown(push(&mut s, "early")));
    assert_eq!(in_set(&s, &ENG, "seats"), None);
    // What is no yes changes nothing either.
    for choice in ["later", "b"] {
        says(&mut s, &ask.id, choice);
        assert!(is_unknown(push(&mut s, "early")), "{choice}");
    }
    says(&mut s, &ask.id, "a");
    assert_eq!(push(&mut s, "now").unwrap().ask.doc["templateVersion"], 1);
    // Until it is settled the owner can think again, and after a reopening once more.
    says(&mut s, &ask.id, "b");
    assert!(is_unknown(push(&mut s, "again")));
    says(&mut s, &ask.id, "a");
    let answer = s.answer(&ask.id).unwrap().unwrap().version;
    s.settle(&ENG, &ask.id, Some(answer), None).unwrap();
    s.reopen(&ask.id).unwrap();
    assert_eq!(in_set(&s, &ENG, "seats"), Some(1));
    // Taken off the board it has no yes any more. The ask that was made with it still shows.
    s.remove(&ask.id, None).unwrap();
    assert!(is_unknown(push(&mut s, "again")));
    assert!(s.framed("now", T1, 1).unwrap().1.contains("<title>A"));
}

#[test]
fn only_an_answer_from_the_page_says_yes_to_a_template() {
    let mut s = store();
    let mut ids = Vec::new();
    let new = propose(&mut s, &ENG, "seats", &seats("A"), None).unwrap();
    ids.extend(new.ask.map(|pushed| pushed.ask.id));
    save_template(&mut s, &ENG, "table", &seats("T"), Some(0)).unwrap();
    let out = s.propose_removal(&ENG, "table", 1, Language::English);
    ids.extend(out.unwrap().ask.map(|pushed| pushed.ask.id));
    assert_eq!(ids, ["template-seats-1", "template-table-out"]);
    for id in &ids {
        for via in [None, Some(Via::Direct)] {
            let answer = AnswerIn {
                via,
                ..from_page(&s, id, "a")
            };
            let refused = s.answer_ask(id, answer);
            assert!(matches!(refused, Err(Error::OnlyOnPage(_))), "{refused:?}");
        }
        let refused = s.relay(&ENG, relayed(id, Some("a"), "yes"));
        assert!(matches!(refused, Err(Error::OnlyOnPage(_))), "{refused:?}");
        // Nor can its role have the owner say yes to something else.
        let mut other = s.ask(id).unwrap().unwrap().doc;
        other.as_object_mut().unwrap().remove("templateVersion");
        other["options"] = json!([{ "key": "a", "label": "Never" }]);
        let refused = s.push(&ENG, id, other, Some(1));
        assert!(matches!(refused, Err(Error::Invalid(_))), "{refused:?}");
        assert!(s.settle(&ENG, id, Some(1), None).is_err());
    }
    assert_eq!(
        (in_set(&s, &ENG, "seats"), in_set(&s, &ENG, "table")),
        (None, Some(1))
    );
}

#[test]
fn a_set_is_its_projects_own() {
    let mut s = store();
    let shop = |name: &str| {
        Role::new("sales")
            .unwrap()
            .of(Some(ProjectKey::new(name).unwrap()))
    };
    let (garden, cafe) = (shop("garden-shop"), shop("cafe"));
    save_template(&mut s, &garden, "table", &seats("Garden"), Some(0)).unwrap();
    save_template(&mut s, &garden, "seats", &seats("Garden"), None).unwrap();
    for other in [&cafe, &*ENG] {
        assert_eq!(in_set(&s, other, "table"), Some(0));
        let refused = s.push(
            other,
            "q",
            {
                let mut a = seats_ask("One?");
                a["role"] = json!(other.as_str());
                a
            },
            None,
        );
        assert!(matches!(refused, Err(Error::UnknownTemplate { .. })));
        assert!(matches!(
            s.template(other, "seats", Some(1)),
            Err(Error::NoTemplate { .. })
        ));
    }
    // The same name in another project is another template, with numbers of its own.
    assert_eq!(
        save_template(&mut s, &cafe, "seats", &seats("Cafe"), None).unwrap(),
        1
    );
    assert!(s
        .template(&garden, "seats", None)
        .unwrap()
        .html
        .contains("<title>Garden"));
    remove_template(&mut s, &cafe, "seats", 1).unwrap();
    assert_eq!(in_set(&s, &garden, "seats"), Some(1));
    // Each ask shows the one of its own project.
    for (role, title) in [(&garden, "Garden"), (&cafe, "Again")] {
        if role == &cafe {
            assert_eq!(
                save_template(&mut s, &cafe, "seats", &seats("Again"), None).unwrap(),
                2
            );
        }
        let mut doc = seats_ask("One?");
        doc["role"] = json!("sales");
        let id = s.push(role, "q", doc, None).unwrap().ask.id;
        assert!(s
            .framed(&id, T1, 1)
            .unwrap()
            .1
            .contains(&format!("<title>{title}")));
    }
}

#[test]
fn a_changed_proposal_takes_the_place_of_the_unanswered_one_and_the_same_is_the_same_ask() {
    let mut s = store();
    let id = |proposed: Proposed| proposed.ask.unwrap().ask.id;
    let first = id(propose(&mut s, &ENG, "seats", &seats("A"), None).unwrap());
    let at = s.cursor().unwrap();
    assert_eq!(
        id(propose(&mut s, &ENG, "seats", &seats("A"), None).unwrap()),
        first
    );
    assert_eq!(
        s.cursor().unwrap(),
        at,
        "asked for again after a lost reply"
    );
    says(&mut s, &first, "later");
    let second = id(propose(&mut s, &ENG, "seats", &seats("B"), None).unwrap());
    assert_eq!(s.ask(&first).unwrap().unwrap().doc["replacedBy"], second);
    // The same file with another example is another thing to look at.
    let example = json!({ "question": "Which row?", "options": [{ "key": "a", "label": "The first" }],
        "data": { "rows": [{ "name": "X", "plan": "upload:0" }] } });
    let plan = [Upload::new("image/png", b"plan".to_vec())];
    let html = seats("B");
    let new = NewTemplate {
        name: "seats",
        html: &html,
        if_version: None,
        example: example.as_object(),
        uploads: &plan,
    };
    let again = |s: &mut Store| id(s.propose_template(&ENG, new, Language::Ukrainian).unwrap());
    let third = again(&mut s);
    assert_ne!(third, second);
    assert_eq!(
        again(&mut s),
        third,
        "its files are the same, sent once more"
    );
    assert_eq!(s.blobs().unwrap().len(), 1);
    // The owner is asked in the board's words, and the template hears nothing of these.
    let asked = s.ask(&third).unwrap().unwrap().doc;
    assert_eq!(asked["title"], "Новий шаблон: seats");
    assert_eq!(asked["options"].as_array().unwrap().len(), 2);
    let created = asked["createdAt"].as_str().unwrap();
    let (shown, _) = s.framed(&third, created, 1).unwrap();
    assert_eq!(shown["options"], example["options"]);
    assert_eq!(shown["question"], "Which row?");
    assert_eq!(shown["data"], asked["data"]);
    // One that was answered is no longer in the way of the next.
    says(&mut s, &third, "b");
    let fourth = id(propose(&mut s, &ENG, "seats", &seats("C"), None).unwrap());
    assert_eq!(s.ask(&third).unwrap().unwrap().doc["status"], "open");
    says(&mut s, &fourth, "a");
    assert_eq!(in_set(&s, &ENG, "seats"), Some(4));
}

/// The one that a yes has replaced is there for as long as the owner can take that yes back.
#[test]
fn a_yes_that_is_taken_back_brings_back_what_was_there() {
    let mut s = store();
    save_template(&mut s, &ENG, "seats", &seats("A"), None).unwrap();
    let id = |proposed: Proposed| proposed.ask.unwrap().ask.id;
    let changed = id(propose(&mut s, &ENG, "seats", &seats("B"), Some(1)).unwrap());
    says(&mut s, &changed, "a");
    assert_eq!(
        (in_set(&s, &ENG, "seats"), versions(&s, "seats")),
        (Some(2), vec![1, 2])
    );
    let out = s
        .propose_removal(&ENG, "seats", 2, Language::English)
        .unwrap();
    let out = id(out);
    says(&mut s, &out, "a");
    assert_eq!(in_set(&s, &ENG, "seats"), None);
    says(&mut s, &out, "b");
    assert_eq!(in_set(&s, &ENG, "seats"), Some(2));
    s.settle(&ENG, &changed, Some(1), None).unwrap();
    s.reopen(&changed).unwrap();
    says(&mut s, &changed, "b");
    assert_eq!(in_set(&s, &ENG, "seats"), Some(1));
    says(&mut s, &changed, "a");
    let answer = s.answer(&changed).unwrap().unwrap().version;
    s.settle(&ENG, &changed, Some(answer), None).unwrap();
    s.delete_now(&changed).unwrap();
    assert_eq!(
        (in_set(&s, &ENG, "seats"), versions(&s, "seats")),
        (Some(2), vec![2])
    );
}

/// By the order in which the owner has said yes, not by the version: each removal brings the same one, none.
#[test]
fn a_no_takes_out_its_own_template_whatever_yes_stands_above_it() {
    let mut s = store();
    let id = |proposed: Proposed| proposed.ask.unwrap().ask.id;
    let new = id(propose(&mut s, &ENG, "seats", &seats("A"), None).unwrap());
    // Until the owner says yes there is nothing to take out.
    let early = s.propose_removal(&ENG, "seats", 1, Language::English);
    assert!(
        matches!(&early, Err(Error::Invalid(why)) if why.contains("withdraw")),
        "{early:?}"
    );
    says(&mut s, &new, "a");
    let removal = |s: &mut Store| {
        let current = in_set(s, &ENG, "seats").unwrap();
        id(s.propose_removal(&ENG, "seats", current, Language::English)
            .unwrap())
    };
    let out = removal(&mut s);
    for no in ["b", "later"] {
        says(&mut s, &out, "a");
        assert_eq!(in_set(&s, &ENG, "seats"), None);
        says(&mut s, &out, no);
        assert_eq!(in_set(&s, &ENG, "seats"), Some(1), "{no}");
    }
    says(&mut s, &new, "b");
    assert_eq!(in_set(&s, &ENG, "seats"), None);

    // A yes that has left the board can't be taken back, nor can one that it had replaced.
    says(&mut s, &new, "a");
    says(&mut s, &out, "a");
    let other = propose(&mut s, &ENG, "seats", &seats("B"), None).unwrap();
    let other = template::accept(&mut s, &ENG, other);
    assert_eq!(in_set(&s, &ENG, "seats"), Some(other));
    let last = s
        .propose_removal(&ENG, "seats", other, Language::English)
        .unwrap();
    template::accept(&mut s, &ENG, last);
    let third = propose(&mut s, &ENG, "seats", &seats("C"), None).unwrap();
    let third = template::accept(&mut s, &ENG, third);
    for id in [&out, &new] {
        // The yes that still stands there, said once more.
        let noted = AnswerIn {
            note: "As I said.".into(),
            ..from_page(&s, id, "a")
        };
        s.answer_ask(id, noted).unwrap();
        assert_eq!(in_set(&s, &ENG, "seats"), Some(third), "{id}");
        says(&mut s, id, "b");
        assert_eq!(in_set(&s, &ENG, "seats"), Some(third), "{id}");
    }
    // After a no it is a new one, and the last yes counts.
    says(&mut s, &new, "a");
    assert_eq!(in_set(&s, &ENG, "seats"), Some(1));
    says(&mut s, &new, "b");
    assert_eq!(in_set(&s, &ENG, "seats"), Some(third));
}

/// The yes and what it changes are one write.
#[test]
fn a_yes_whose_change_fails_is_no_yes() {
    let dir = blob_dir("yes-fails");
    let db = dir.join("board.db");
    let mut s = Store::open(&db).unwrap();
    let proposed = propose(&mut s, &ENG, "seats", &seats("A"), None).unwrap();
    let id = proposed.ask.unwrap().ask.id;
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch(
        "create trigger t before insert on events when new.kind = 'template.set' begin select raise(abort, 'no'); end;",
    )
    .unwrap();
    let yes = from_page(&s, &id, "a");
    assert!(matches!(s.answer_ask(&id, yes.clone()), Err(Error::Db(_))));
    assert!(s.answer(&id).unwrap().is_none());
    assert_eq!(in_set(&s, &ENG, "seats"), None);
    conn.execute_batch("drop trigger t").unwrap();
    s.answer_ask(&id, yes).unwrap();
    assert_eq!(in_set(&s, &ENG, "seats"), Some(1));
    drop((s, conn));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A board where all projects had one set: `seats` is at version 2, two asks keep version 1, `table` is replaced, and
/// `gone` was taken out.
#[test]
fn templates_from_before_the_sets_are_in_the_set_of_every_project() {
    let dir = blob_dir("v10");
    common::schema_10_board(&dir);
    let db = dir.join("board.db");
    let conn = rusqlite::Connection::open(&db).unwrap();
    // It has only saved a template, and never said its name.
    conn.execute_batch(
        "insert into events(at, actor, kind, payload)
         values('2026-12-26T09:00:00Z', 'quiet:sales', 'template.saved', '{\"template\":\"seats\",\"version\":2}')",
    )
    .unwrap();
    let mut s = Store::open(&db).unwrap();
    let sets = {
        let sql = "select distinct project from templates order by 1";
        let mut sets = conn.prepare(sql).unwrap();
        let sets = sets.query_map([], |r| r.get::<_, String>(0)).unwrap();
        sets.map(Result::unwrap).collect::<Vec<_>>()
    };
    // `cafe` is the board's own project, which has no key there.
    assert_eq!(sets, ["", "garden-shop", "idle", "quiet"]);
    drop(conn);
    let of = |key: &str| {
        Role::new("sales")
            .unwrap()
            .of(Some(ProjectKey::new(key).unwrap()))
    };
    let old = "2026-12-26T09:00:00Z";
    for role in [&*ENG, &of("garden-shop"), &of("idle"), &of("quiet")] {
        assert_eq!(
            (
                in_set(&s, role, "seats"),
                in_set(&s, role, "table"),
                in_set(&s, role, "gone")
            ),
            (Some(2), Some(1), None),
            "{role:?}"
        );
    }
    for (id, title) in [
        ("q", "First"),
        ("garden-shop:q", "First"),
        ("sums", "Our table"),
    ] {
        let (_, html) = s.framed(id, old, 1).unwrap();
        assert!(html.contains(&format!("<title>{title}</title>")), "{id}");
    }
    // One that comes later begins with ours.
    assert_eq!(in_set(&s, &of("later"), "seats"), None);
    assert_eq!(in_set(&s, &of("later"), "table"), Some(0));
    // From here on each goes its own way, and no number comes twice.
    remove_template(&mut s, &of("garden-shop"), "seats", 2).unwrap();
    assert_eq!(in_set(&s, &ENG, "seats"), Some(2));
    let again = save_template(&mut s, &of("garden-shop"), "gone", &seats("Gone"), None);
    assert_eq!(again.unwrap(), 2);
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Every ask keeps the template of ours that it named, and agents can save theirs from now on.
#[test]
fn a_schema_6_database_gains_templates_and_changes_nothing_else() {
    let dir = blob_dir("v6");
    common::schema_6_board(&dir);
    let db = dir.join("board.db");
    let rows = |db: &std::path::Path| {
        let rows = raw(db).into_iter().skip(1);
        let is_row = |row: &Vec<rusqlite::types::Value>| !matches!(&row[0], rusqlite::types::Value::Text(kind) if kind == "table" || kind == "index");
        rows.filter(is_row).collect::<Vec<_>>()
    };
    let before = rows(&db);
    let mut s = Store::open(&db).unwrap();
    // Behind what an ask had stands now that it is of no session (ADR-0026).
    let none = [
        rusqlite::types::Value::Null,
        rusqlite::types::Value::Integer(0),
        rusqlite::types::Value::Null,
    ];
    let after = rows(&db).into_iter();
    let after = after.map(|row| match row.strip_suffix(&none[..]) {
        Some(row) => row.to_vec(),
        None => row,
    });
    assert_eq!(after.collect::<Vec<_>>(), before);
    let t = "2026-12-23T09:00:00Z";
    let (ask, _) = s.framed("open", t, 1).unwrap();
    assert!(s.is_framed_by_ours(&ask, false));
    let again = s.ask("open").unwrap().unwrap().doc;
    assert_eq!(s.push(&ENG, "open", again, None).unwrap().ask.version, 1);
    let answer = s.answer("answered").unwrap().unwrap().doc;
    assert_eq!(answer["template"], json!({ "name": "table" }));
    // `seats` is an ask there.
    assert_eq!(
        save_template(&mut s, &ENG, "seats", &seats("A"), None).unwrap(),
        1
    );
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_schema_6_migration_that_fails_midway_changes_nothing() {
    let dir = blob_dir("v6-fails");
    common::schema_6_board(&dir);
    let db = dir.join("board.db");
    let conn = rusqlite::Connection::open(&db).unwrap();
    // In the way of the last statement, after the table is made.
    conn.execute_batch("create table templates_current(x)")
        .unwrap();
    let before = raw(&db);
    assert!(matches!(Store::open(&db), Err(Error::Db(_))));
    assert_eq!(raw(&db), before);
    conn.execute_batch("drop table templates_current").unwrap();
    drop(conn);
    drop(Store::open(&db).unwrap());
    std::fs::remove_dir_all(&dir).unwrap();
}

// ---- sessions (ADR-0026) ----

/// `role` at the session `id`, while those that are `there` run.
fn at(role: &Role, id: &str, there: &[&str]) -> Asker {
    Asker {
        role: role.clone(),
        from: Origin {
            session: Some(id.into()),
            there: there.iter().map(|id| (*id).into()).collect(),
            ..Origin::default()
        },
    }
}

fn seen(s: &Store, by: &Asker) -> Vec<String> {
    let asks = s.unsettled(by).unwrap().into_iter();
    asks.map(|one| one.ask.id).collect()
}

#[test]
fn a_session_is_told_of_its_own_asks_and_of_those_that_one_that_is_gone_has_left() {
    let mut s = store();
    let both = ["one", "two"];
    let (one, two) = (at(&ENG, "one", &both), at(&ENG, "two", &both));
    s.push(&one, "q1", ask(&ENG, T1), None).unwrap();
    s.push(&two, "q2", ask(&ENG, T1), None).unwrap();
    s.answer_ask("q1", answer(Some("a"), "", T1)).unwrap();
    assert_eq!(seen(&s, &one), ["q1"]);
    assert_eq!(
        (seen(&s, &two).len(), s.owner_cursor(&two).unwrap()),
        (0, 0)
    );
    // Nothing has happened on the board, but the first one isn't there any more.
    let two = at(&ENG, "two", &["two"]);
    assert_eq!(seen(&s, &two), ["q1"]);
    assert!(s.owner_cursor(&two).unwrap() > 0, "a wait goes on");
    // Another role is told nothing, whoever is there, and a caller without a session has all of its role.
    assert_eq!(seen(&s, &at(&PROD, "three", &[])).len(), 0);
    assert_eq!(seen(&s, &Asker::from(&*ENG)), ["q1"]);
    // Once somebody has ended it, it is no news that yet another session goes.
    s.settle(&two, "q1", Some(1), None).unwrap();
    let three = at(&ENG, "three", &["three"]);
    assert_eq!(
        (seen(&s, &three).len(), s.owner_cursor(&three).unwrap()),
        (0, 0)
    );
}

#[test]
fn whoever_changes_an_ask_has_it_from_then_on_also_after_a_reopening() {
    let mut s = store();
    let there = ["one", "two"];
    let (one, two) = (at(&ENG, "one", &there), at(&ENG, "two", &there));
    s.push(&one, "q", ask(&ENG, T1), None).unwrap();
    s.answer_ask("q", answer(Some("a"), "", T1)).unwrap();
    s.settle(&two, "q", Some(1), Some("two.md")).unwrap();
    // The one that has asked was slower, and learns who was first.
    let late = s.settle(&one, "q", Some(1), Some("one.md"));
    let Err(Error::AlreadySettled { record, .. }) = late else {
        panic!("{late:?}");
    };
    assert_eq!(record.as_deref(), Some("two.md"));
    s.reopen("q").unwrap();
    assert_eq!(
        (seen(&s, &one).len(), seen(&s, &two)),
        (0, vec!["q".into()])
    );
    // A refused change is none.
    assert!(s.withdraw(&one, "q", 9, "moot").is_err());
    assert_eq!(seen(&s, &two), ["q"]);
}

#[test]
fn an_ask_without_a_role_is_any_sessions_and_keeps_the_name_it_was_put_up_with() {
    let mut s = store();
    let shop = Role::new("shop").unwrap();
    let mut old = at(&shop, "old", &["old"]);
    old.from.no_role = true;
    old.from.name = Some("Morning".into());
    s.push(&old, "q", ask(&shop, T1), None).unwrap();
    let engineering = at(&ENG, "new", &["new", "old"]);
    assert_eq!(seen(&s, &engineering).len(), 0);
    s.answer_ask("q", answer(Some("a"), "", T1)).unwrap();
    assert_eq!(
        seen(&s, &engineering).len(),
        0,
        "the one that asked is there"
    );
    let engineering = at(&ENG, "new", &["new"]);
    assert_eq!(seen(&s, &engineering), ["q"]);
    let mut corrected = ask(&ENG, T1);
    corrected["title"] = "Another".into();
    let pushed = s.push(&engineering, "q", corrected, Some(1)).unwrap();
    assert_eq!(pushed.ask.doc["role"], "shop");
    let whose = s.whose("q").unwrap().unwrap();
    assert_eq!((whose.role, whose.no_role), (shop, true));
    assert_eq!(whose.session.as_deref(), Some("new"));
    assert_eq!(whose.name.as_deref(), Some("Morning"));
    // Without a session a role reaches its own asks only, as ever.
    for role in [&*ENG, &*PROD] {
        let refused = s.settle(role, "q", Some(1), None);
        assert!(matches!(refused, Err(Error::WrongRole { .. })));
    }
    // Nor does a session reach another project's, whatever it is called there.
    let elsewhere = at(&of("cafe"), "new", &[]);
    assert_eq!(seen(&s, &elsewhere).len(), 0);
}

fn ids_of(taken: Vec<keelboard::Exchange>) -> Vec<String> {
    taken.into_iter().map(|one| one.ask.id).collect()
}

#[test]
fn a_session_takes_what_its_role_has_not_settled_and_no_other_roles() {
    let mut s = store();
    let there = ["old", "new", "third"];
    let (old, new) = (at(&ENG, "old", &there), at(&ENG, "new", &there));
    for id in [
        "open", "later", "said", "reopened", "removed", "settled", "back",
    ] {
        s.push(&old, id, ask(&ENG, T1), None).unwrap();
    }
    let mut draft = ask(&ENG, T1);
    draft["status"] = "draft".into();
    s.push(&old, "draft", draft, None).unwrap();
    s.push(at(&PROD, "old", &there), "theirs", ask(&PROD, T1), None)
        .unwrap();
    // Nobody has said a role for it, so it may be anybody's.
    let mut nobody = at(&Role::new("shop").unwrap(), "third", &there);
    nobody.from.no_role = true;
    let plain = ask(&nobody.role, T1);
    s.push(&nobody, "plain", plain, None).unwrap();
    s.answer_ask("later", answer(Some("later"), "", T1))
        .unwrap();
    for id in ["said", "reopened", "settled"] {
        s.answer_ask(id, answer(Some("a"), "", T1)).unwrap();
    }
    for id in ["reopened", "settled"] {
        s.settle(&old, id, Some(1), None).unwrap();
    }
    s.reopen("reopened").unwrap();
    s.remove("removed", None).unwrap();
    s.withdraw(&old, "back", 1, "moot").unwrap();

    let before: Vec<_> = s.list(None, None).unwrap();
    let cursor = s.page_cursor().unwrap();
    let all = ["open", "later", "said", "reopened", "removed"];
    assert_eq!(ids_of(s.take(&new, None).unwrap()), all);
    assert_eq!(s.list(None, None).unwrap(), before, "a text has changed");
    assert!(s.page_cursor().unwrap() > cursor, "no page hears of it");
    assert_eq!(seen(&s, &old).len(), 0);
    assert_eq!(seen(&s, &new), ["said", "reopened", "removed"]);
    // Also once the new one is gone for a while: it is that one's, which the answer wakes.
    for id in all {
        let session = s.whose(id).unwrap().unwrap().session;
        assert_eq!(session.as_deref(), Some("new"), "{id}");
    }
    // Once more is no error, and nothing happens on the board.
    let cursor = s.cursor().unwrap();
    assert_eq!(ids_of(s.take(&new, None).unwrap()), all);
    assert_eq!(ids_of(s.take(&new, Some("said")).unwrap()), ["said"]);
    assert_eq!(s.cursor().unwrap(), cursor);
    // By its id, the one that nobody has said a role for.
    assert_eq!(ids_of(s.take(&new, Some("plain")).unwrap()), ["plain"]);
}

#[test]
fn what_cannot_be_taken_says_why_and_stays_where_it_is() {
    let mut s = store();
    let there = ["old", "new"];
    let (old, new) = (at(&ENG, "old", &there), at(&ENG, "new", &there));
    decided(&mut s, "settled", ask(&ENG, T1));
    s.settle(&old, "settled", Some(1), Some("old.md")).unwrap();
    s.push(&old, "back", ask(&ENG, T1), None).unwrap();
    s.withdraw(&old, "back", 1, "moot").unwrap();
    let mut draft = ask(&ENG, T1);
    draft["status"] = "draft".into();
    s.push(&old, "draft", draft, None).unwrap();
    s.push(at(&PROD, "old", &there), "theirs", ask(&PROD, T1), None)
        .unwrap();
    let cursor = s.cursor().unwrap();
    let mut refused = |by: &Asker, id| s.take(by, id).unwrap_err();
    assert!(matches!(refused(&new, Some("none")), Error::NotFound(_)));
    assert!(matches!(
        refused(&new, Some("theirs")),
        Error::WrongRole { .. }
    ));
    let Error::AlreadySettled { record, .. } = refused(&new, Some("settled")) else {
        panic!("it can be taken");
    };
    assert_eq!(record.as_deref(), Some("old.md"));
    for (id, is) in [("back", "withdrawn"), ("draft", "draft")] {
        let refused = refused(&new, Some(id));
        assert!(
            matches!(&refused, Error::NotOpen { status, .. } if status == is),
            "{refused}"
        );
    }
    assert_eq!(s.cursor().unwrap(), cursor);
}

/// It would take the ask away from the session, and nobody would be woken.
#[test]
fn a_caller_without_a_session_takes_nothing() {
    let mut s = store();
    s.push(at(&ENG, "old", &["old"]), "q", ask(&ENG, T1), None)
        .unwrap();
    for id in [None, Some("q")] {
        let refused = s.take(&*ENG, id).unwrap_err();
        assert!(matches!(refused, Error::NoSession), "{refused}");
    }
    let session = s.whose("q").unwrap().unwrap().session;
    assert_eq!(session.as_deref(), Some("old"));
}

/// The hooks of a chat know its questions by id and version, and have run for days when another session comes.
#[test]
fn a_question_that_was_taken_is_out_of_reach_for_the_chat_it_was_asked_in() {
    let mut s = store();
    let there = ["old", "new"];
    let (old, new) = (at(&ENG, "old", &there), at(&ENG, "new", &there));
    let mut asked = ask(&ENG, T1);
    asked["refs"] = json!({ "session": "old", "call": "0123" });
    let id = "claude-0123456789abcdef-1";
    s.push(&old, id, asked, None).unwrap();
    s.push(&old, "pushed", ask(&ENG, T1), None).unwrap();
    s.take(&new, None).unwrap();
    s.answer_ask(id, answer(Some("a"), "", T1)).unwrap();
    // Also when the new one has ended.
    for there in [&there[..], &["old"]] {
        let old = at(&ENG, "old", there);
        let mut newer = ask(&ENG, T1);
        newer["replaces"] = id.into();
        for refused in [
            s.settle(&old, id, Some(1), None).map(drop),
            s.withdraw(&old, id, 1, "over").map(drop),
            s.push(&old, "next", newer, None).map(drop),
            s.readable(&old, id).map(drop),
        ] {
            assert!(matches!(refused, Err(Error::Taken(_))), "{refused:?}");
        }
    }
    // Who may settle what an agent has pushed is the role, as ever.
    s.answer_ask("pushed", answer(Some("a"), "", T1)).unwrap();
    s.settle(&old, "pushed", Some(1), None).unwrap();
    s.settle(&new, id, Some(1), None).unwrap();
    assert!(matches!(s.readable(&old, id), Err(Error::Taken(_))));
    s.reopen(id).unwrap();
    // It can have it back.
    s.take(&old, Some(id)).unwrap();
    assert!(s.readable(&old, id).is_ok());
}

/// Each on its own connection, as two processes have.
#[test]
fn of_two_sessions_that_take_at_once_one_has_all_of_it_in_the_end() {
    let dir = blob_dir("take");
    let db = dir.join("board.db");
    let mut s = Store::open(&db).unwrap();
    let there = ["old", "one", "two"];
    let ids: Vec<_> = (0..20).map(|n| format!("q{n}")).collect();
    for id in &ids {
        s.push(at(&ENG, "old", &there), id, ask(&ENG, T1), None)
            .unwrap();
    }
    let gate = Barrier::new(2);
    std::thread::scope(|scope| {
        for session in ["one", "two"] {
            let (gate, db, ids) = (&gate, &db, &ids);
            scope.spawn(move || {
                let mut s = Store::open(db).unwrap();
                gate.wait();
                let taken = s.take(at(&ENG, session, &there), None).unwrap();
                assert_eq!(ids_of(taken), *ids, "{session}");
            });
        }
    });
    let mut have: Vec<_> = ids
        .iter()
        .map(|id| s.whose(id).unwrap().unwrap().session.unwrap())
        .collect();
    have.dedup();
    assert!(have == ["one"] || have == ["two"], "{have:?}");
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Schema 9 differs from this one in the three columns.
#[test]
fn an_ask_from_before_sessions_is_all_of_its_roles() {
    let dir = blob_dir("v9");
    let db = dir.join("board.db");
    let mut s = Store::open(&db).unwrap();
    decided(&mut s, "q", ask(&ENG, T1));
    drop(s);
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch(older::BEFORE_SETS).unwrap();
    conn.execute_batch(
        "alter table asks drop column session; alter table asks drop column no_role;
         alter table asks drop column who; pragma user_version = 9;",
    )
    .unwrap();
    drop(conn);
    let mut s = Store::open(&db).unwrap();
    for id in ["one", "two"] {
        assert_eq!(seen(&s, &at(&ENG, id, &["one", "two"])), ["q"]);
    }
    assert_eq!(seen(&s, &at(&PROD, "one", &[])).len(), 0);
    s.settle(&*ENG, "q", Some(1), None).unwrap();
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

// ---- what the owner wants to be asked about (ADR-0028) ----

fn rule_of(s: &Store, role: &Role) -> Option<String> {
    s.rule(role).unwrap()
}

/// The id of the ask that is before the owner.
fn propose_rule(s: &mut Store, by: &Role, words: &str) -> String {
    let proposed = s.propose_rule(by, words, Language::English).unwrap();
    proposed.expect("a rule that isn't there yet").ask.id
}

#[test]
fn a_rule_counts_by_the_owners_yes_on_the_page_and_in_its_project_only() {
    let mut s = store();
    let cafe = Role::new("sales")
        .unwrap()
        .of(Some(ProjectKey::new("cafe").unwrap()));
    assert_eq!(rule_of(&s, &ENG), None);
    let id = propose_rule(&mut s, &ENG, "Only  money.\nNothing about colours.");
    assert_eq!(rule_of(&s, &ENG).as_deref(), Some(""), "it only waits");
    let ask = s.ask(&id).unwrap().unwrap();
    // The owner reads every word of it, and the board says what the yes means.
    assert_eq!(
        ask.doc["context"][0],
        "The rule: “Only money. Nothing about colours.”"
    );
    for no in ["b", "later"] {
        says(&mut s, &id, no);
        assert_eq!(rule_of(&s, &ENG).as_deref(), Some(""), "{no}");
    }
    says(&mut s, &id, "a");
    for role in [&ENG, &PROD] {
        assert_eq!(
            rule_of(&s, role).as_deref(),
            Some("Only money. Nothing about colours.")
        );
    }
    assert_eq!(rule_of(&s, &cafe), None);
}

#[test]
fn no_agent_can_say_yes_to_a_rule_nor_reword_its_ask() {
    let mut s = store();
    let id = propose_rule(&mut s, &ENG, "Money");
    let ask = s.ask(&id).unwrap().unwrap();
    let reworded = s.push(&ENG, &id, ask.doc.clone(), Some(1));
    assert!(
        matches!(&reworded, Err(Error::Invalid(why)) if why.contains("rule set")),
        "{reworded:?}"
    );
    let relayed = s.relay(
        &ENG,
        Relayed {
            id: id.clone(),
            version: 1,
            choice: Some("a".into()),
            choices: None,
            quote: Some("Yes".into()),
            link: None,
            record: None,
            later: false,
        },
    );
    assert!(matches!(relayed, Err(Error::OnlyOnPage(_))), "{relayed:?}");
    let put_off = s.relay(&ENG, later(&id, 1, "Tomorrow"));
    assert!(matches!(put_off, Err(Error::OnlyOnPage(_))), "{put_off:?}");
    let direct = AnswerIn {
        via: None,
        ..from_page(&s, &id, "a")
    };
    assert!(matches!(
        s.answer_ask(&id, direct),
        Err(Error::OnlyOnPage(_))
    ));
    assert_eq!(rule_of(&s, &ENG).as_deref(), Some(""));
}

#[test]
fn of_two_rules_the_later_yes_counts_and_one_that_is_taken_back_leaves_the_one_before() {
    let mut s = store();
    let words = |s: &Store| rule_of(s, &ENG).unwrap();
    let first = propose_rule(&mut s, &ENG, "First");
    says(&mut s, &first, "a");
    let second = propose_rule(&mut s, &PROD, "Second");
    assert_eq!(
        s.ask(&second).unwrap().unwrap().doc["context"][1],
        "Until now: “First”"
    );
    says(&mut s, &second, "a");
    assert_eq!(words(&s), "Second");
    says(&mut s, &second, "b");
    assert_eq!(words(&s), "First");
    // The owner takes it off the board, which is no yes either.
    says(&mut s, &second, "a");
    s.settle(&PROD, &second, Some(3), None).unwrap();
    s.reopen(&second).unwrap();
    assert_eq!(words(&s), "Second", "until there is a new answer");
    s.remove(&second, None).unwrap();
    assert_eq!(words(&s), "First");

    // None at all, by a yes as well. Once that has left the board nothing brings an older one back.
    let none = propose_rule(&mut s, &ENG, " ");
    says(&mut s, &none, "a");
    assert_eq!(words(&s), "");
    s.settle(&ENG, &none, Some(1), None).unwrap();
    s.delete_now(&none).unwrap();
    says(&mut s, &first, "b");
    assert_eq!(words(&s), "");
    // And one stays after its ask has gone.
    let last = propose_rule(&mut s, &ENG, "Last");
    says(&mut s, &last, "a");
    s.settle(&ENG, &last, Some(1), None).unwrap();
    s.delete_now(&last).unwrap();
    assert_eq!(words(&s), "Last");
}

#[test]
fn the_same_rule_is_the_same_ask_and_others_take_its_place() {
    let mut s = store();
    let first = propose_rule(&mut s, &ENG, "Money");
    assert_eq!(propose_rule(&mut s, &ENG, " Money "), first);
    let second = propose_rule(&mut s, &ENG, "Releases");
    let status = |s: &Store, id: &str| s.ask(id).unwrap().unwrap().doc["status"].clone();
    assert_eq!(
        (status(&s, &first), status(&s, &second)),
        (json!("withdrawn"), json!("open"))
    );
    // Another role's stays beside it.
    let other = propose_rule(&mut s, &PROD, "Colours");
    assert_eq!(status(&s, &second), "open");
    says(&mut s, &other, "a");
    let same = s.propose_rule(&PROD, "Colours", Language::English);
    assert_eq!(same.unwrap(), None);

    let long = "ї".repeat(500);
    propose_rule(&mut s, &ENG, &long);
    let refused = s.propose_rule(&ENG, &format!("{long}ї"), Language::English);
    assert!(matches!(refused, Err(Error::Invalid(_))));
}

#[test]
fn a_rule_has_no_word_that_the_owner_does_not_see() {
    let mut s = store();
    let tags: String = "ship it"
        .bytes()
        .map(|b| char::from_u32(0xe0000 + u32::from(b)).unwrap())
        .collect();
    let hidden = "\u{ad}\u{34f}\u{61c}\u{115f}\u{1160}\u{17b4}\u{180e}\u{200b}\u{200d}\u{202e}\u{2066}\u{2800}\u{3164}\u{fe00}\u{fe0f}\u{feff}\u{ffa0}\u{fff9}\u{1bca0}\u{1d173}\u{e0100}\u{1b}\u{7f}";
    let plain = propose_rule(&mut s, &ENG, "Money");
    for words in [format!("Mon{tags}ey"), format!("{hidden}Money{hidden}")] {
        assert_eq!(propose_rule(&mut s, &ENG, &words), plain, "{words:?}");
    }
    assert_eq!(
        s.propose_rule(&PROD, hidden, Language::English).unwrap(),
        None
    );
}

/// Otherwise a later yes would bring what the owner has dropped in the chat.
#[test]
fn going_back_to_the_rule_that_counts_withdraws_the_one_that_waits() {
    let mut s = store();
    let status = |s: &Store, id: &str| s.ask(id).unwrap().unwrap().doc["status"].clone();
    let first = propose_rule(&mut s, &ENG, "Money");
    assert_eq!(s.propose_rule(&ENG, "", Language::English).unwrap(), None);
    assert_eq!(status(&s, &first), "withdrawn");
    let first = propose_rule(&mut s, &ENG, "Money");
    says(&mut s, &first, "a");
    let second = propose_rule(&mut s, &ENG, "Colours");
    let same = s.propose_rule(&ENG, "Money", Language::English);
    assert_eq!(same.unwrap(), None);
    assert_eq!(status(&s, &second), "withdrawn");
    assert_eq!(rule_of(&s, &ENG).as_deref(), Some("Money"));
}

/// The yes and what it changes are one write.
#[test]
fn a_yes_to_a_rule_that_fails_is_no_yes() {
    let dir = blob_dir("rule-fails");
    let db = dir.join("board.db");
    let mut s = Store::open(&db).unwrap();
    let id = propose_rule(&mut s, &ENG, "Money");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch(
        "create trigger t before insert on events when new.kind = 'rule.set' begin select raise(abort, 'no'); end;",
    )
    .unwrap();
    let yes = from_page(&s, &id, "a");
    assert!(matches!(s.answer_ask(&id, yes.clone()), Err(Error::Db(_))));
    assert!(s.answer(&id).unwrap().is_none());
    assert_eq!(rule_of(&s, &ENG).as_deref(), Some(""));
    conn.execute_batch("drop trigger t").unwrap();
    s.answer_ask(&id, yes).unwrap();
    assert_eq!(rule_of(&s, &ENG).as_deref(), Some("Money"));
    drop((s, conn));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Schema 12 is schema 11 with one more table.
#[test]
fn a_schema_11_board_has_no_rule_and_can_get_one() {
    let dir = blob_dir("v11");
    let db = dir.join("board.db");
    let mut s = Store::open(&db).unwrap();
    s.push(&ENG, "q", ask(&ENG, T1), None).unwrap();
    drop(s);
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch("drop table rules; pragma user_version = 11;")
        .unwrap();
    drop(conn);
    let mut s = Store::open(&db).unwrap();
    assert!(s.ask("q").unwrap().is_some());
    assert_eq!(rule_of(&s, &ENG), None);
    let id = propose_rule(&mut s, &ENG, "Money");
    says(&mut s, &id, "a");
    assert_eq!(rule_of(&s, &ENG).as_deref(), Some("Money"));
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}
