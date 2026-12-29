//! The owner's answers, with what the asks' templates made for them (ADR-0017): one, or in one write all that
//! the owner has prepared (ADR-0009).

use std::collections::HashSet;

use rusqlite::{params, Transaction};
use serde_json::{json, Value};

use super::in_chat::refuse_in_chat;
use super::{
    append, check_open, is_id, is_sensitive, is_several, name_auth, option_keys, proposals,
    pushed_version, read_answer, shown_ask, stored_json, str_field, templates, Store,
};
use crate::error::{Error, Result};
use crate::model::{short_id, Actor, AnswerIn, LongText, Prepared, Versioned, Via};

/// The words of a template that go with one answer: the owner has to read them before sending.
pub const MAX_WORDS_CHARS: usize = 4000;
/// Its data, as JSON in bytes: marks on a dozen pictures with a long text each fit.
pub const MAX_ANSWER_DATA_BYTES: usize = 16 * 1024;

impl Store {
    /// The owner's answer from the page. It names the ask it was given to, by its `createdAt` and by the
    /// version of its last push, so it never answers another ask or a text the owner hasn't seen. The same
    /// answer again changes nothing and succeeds, so one whose reply was lost can be repeated.
    pub fn answer_ask(&mut self, id: &str, input: AnswerIn) -> Result<Versioned> {
        let now = self.now();
        let tx = self.conn.transaction()?;
        let saved = save(&tx, &now, id, input)?;
        tx.commit()?;
        Ok(saved)
    }

    /// Several of them in one write, each with its own outcome: a refused one holds up no other. The
    /// outer error is a failure of the board, and then none is saved.
    pub fn answer_all(
        &mut self,
        answers: Vec<(String, AnswerIn)>,
    ) -> Result<Vec<(String, Result<Versioned>)>> {
        let now = self.now();
        let tx = self.conn.transaction()?;
        let mut outcomes = Vec::with_capacity(answers.len());
        for (id, input) in answers {
            let outcome = match save(&tx, &now, &id, input) {
                Err(failed) if is_failure(&failed) => return Err(failed),
                outcome => outcome,
            };
            outcomes.push((id, outcome));
        }
        tx.commit()?;
        Ok(outcomes)
    }
}

/// Not a word about this one answer: the database can take none now, and may be in the middle of one.
fn is_failure(e: &Error) -> bool {
    matches!(
        e,
        Error::Db(_) | Error::Io(_) | Error::Json(_) | Error::DiskFull(_)
    )
}

/// One answer and its event, in a transaction of the caller's. A refusal comes before the first write.
fn save(tx: &Transaction, now: &str, id: &str, input: AnswerIn) -> Result<Versioned> {
    let live = shown_ask(tx, id)?;
    let pushed = check_seen(tx, &live, &input)?;
    if !matches!(input.via, Some(Via::Page { .. })) {
        proposals::refuse_elsewhere(tx, id)?;
    }
    let note = input.note.trim();
    check_choice(&live, &input, note)?;
    let mut doc = json!({
        "choice": input.choice, "note": note, "at": now, "for": input.for_created_at, "askVersion": live.version
    });
    put_choices(&mut doc, &live, input.choices.as_deref());
    name_way(&mut doc, &input)?;
    if let Some(prepared) = &input.prepared {
        check_prepared(&live, &input, prepared)?;
        put_prepared(tx, &live, &mut doc, prepared, pushed)?;
    }
    let before = read_answer(tx, id)?;
    if let Some(same) = before.as_ref().filter(|b| is_repeated(&b.doc, &doc)) {
        return Ok(same.clone());
    }
    let answer = put_answer(tx, id, before.as_ref(), doc)?;
    let is_yes = input.choice.as_deref() == Some(proposals::YES);
    proposals::decide(tx, now, id, is_yes)?;
    let mut payload = json!({ "version": answer.version });
    name_way(&mut payload, &input)?;
    append(tx, now, Actor::Owner, "ask.answered", Some(&live), payload)?;
    Ok(answer)
}

/// Writes `doc` in place of the answer `before`. The event is the caller's.
pub(super) fn put_answer(
    tx: &Transaction,
    id: &str,
    before: Option<&Versioned>,
    doc: Value,
) -> Result<Versioned> {
    let json = stored_json(id, &doc)?;
    let version = before.map_or(1, |a| a.version + 1);
    tx.execute(
        "insert into answers(id, version, doc) values(?1, ?2, ?3)
         on conflict(id) do update set version = ?2, doc = ?3",
        params![id, version, json],
    )?;
    // The answer before this one may have been the last thing made with its template.
    templates::sweep(tx)?;
    Ok(Versioned {
        id: id.into(),
        version,
        doc,
    })
}

/// From where it came and how (ADR-0020), in the answer and in its event.
fn name_way(doc: &mut Value, input: &AnswerIn) -> Result<()> {
    name_auth(doc, input.auth);
    if let Some(via) = &input.via {
        doc["via"] = serde_json::to_value(via)?;
    }
    Ok(())
}

/// The ask takes an answer, and is the one the owner saw. Returns the version of its last push.
fn check_seen(tx: &Transaction, live: &Versioned, input: &AnswerIn) -> Result<i64> {
    check_open(live)?;
    refuse_in_chat(tx, live)?;
    // None can be pushed; one could still come in an archive.
    if is_sensitive(&live.doc) {
        return Err(Error::NeedsPasskey(live.id.clone()));
    }
    let created = str_field(&live.doc, "createdAt").unwrap_or_default();
    if input.for_created_at != created {
        return Err(Error::StaleAnswer {
            id: live.id.clone(),
            given: input.for_created_at.clone(),
            live: created.into(),
        });
    }
    // Before the option: one that is gone is only a sign of this. A version still to come is from a
    // board that was restored since.
    let pushed = pushed_version(tx, live)?;
    if !(pushed..=live.version).contains(&input.ask_version) {
        return Err(Error::AskCorrected {
            id: live.id.clone(),
            current: pushed,
            given: input.ask_version,
        });
    }
    Ok(pushed)
}

fn check_choice(live: &Versioned, input: &AnswerIn, note: &str) -> Result<()> {
    match (input.choice.as_deref(), &input.choices) {
        (Some("later"), None) => Ok(()),
        (None, None) if note.is_empty() && !input.prepared.as_ref().is_some_and(is_something) => {
            Err(Error::Invalid(
                "an answer without a choice carries a note, words or data".into(),
            ))
        }
        (choice, choices) => check_chosen(live, choice, choices.as_deref()),
    }
}

/// What is chosen fits the ask: one of its options, or any number of them, each once, if it takes `several`.
pub(super) fn check_chosen(
    live: &Versioned,
    choice: Option<&str>,
    choices: Option<&[String]>,
) -> Result<()> {
    let id = short_id(&live.id);
    let invalid = |what: String| Err(Error::Invalid(format!("{id} {what}")));
    match (is_several(&live.doc), choice, choices) {
        (true, Some(_), _) => return invalid("takes several options: name them in choices".into()),
        (false, _, Some(_)) => return invalid("takes one option: name it in choice".into()),
        _ => {}
    }
    let chosen = choice.into_iter();
    let chosen = chosen.chain(choices.into_iter().flatten().map(String::as_str));
    let mut seen = HashSet::new();
    for key in chosen {
        if !option_keys(&live.doc).any(|known| known == key) {
            return invalid(format!("has no option {key}"));
        }
        if !seen.insert(key) {
            return invalid(format!("has option {key} chosen twice"));
        }
    }
    Ok(())
}

/// In the order of the ask, so that the same choice is the same answer.
pub(super) fn put_choices(doc: &mut Value, live: &Versioned, choices: Option<&[String]>) {
    if let Some(choices) = choices {
        let keys = option_keys(&live.doc);
        let chosen: Vec<_> = keys
            .filter(|key| choices.iter().any(|one| one == key))
            .collect();
        doc["choices"] = json!(chosen);
    }
}

fn is_something(prepared: &Prepared) -> bool {
    !prepared.words.trim().is_empty() || !prepared.data.is_empty()
}

/// Nothing is cut and nothing is dropped, so whatever can't be stored as it is refuses the whole answer.
fn check_prepared(live: &Versioned, input: &AnswerIn, prepared: &Prepared) -> Result<()> {
    let Prepared {
        words,
        data,
        words_for,
        template,
        made_for,
    } = prepared;
    let id = &live.id;
    let length = words.trim().chars().count();
    if length > MAX_WORDS_CHARS {
        let text = LongText {
            field: "/words".into(),
            length,
            limit: MAX_WORDS_CHARS,
        };
        return Err(Error::TooLong {
            id: id.clone(),
            texts: vec![text],
        });
    }
    let size = json!(data).to_string().len();
    if size > MAX_ANSWER_DATA_BYTES {
        return Err(Error::AnswerDataTooBig {
            id: id.clone(),
            size,
            limit: MAX_ANSWER_DATA_BYTES,
        });
    }
    let invalid = |what: &str| Err(Error::Invalid(format!("{id}: {what}")));
    let has_more = words_for.is_some() || template.is_some() || made_for.is_some();
    if has_more && !is_something(prepared) {
        return invalid("wordsFor, template and madeFor go with words or data");
    }
    // With "later" they are kept for when the owner comes back and chooses that option.
    let goes_with = |key: &str| match input.choice.as_deref() {
        Some("later") => option_keys(&live.doc).any(|k| k == key),
        choice => choice == Some(key),
    };
    if words_for.as_deref().is_some_and(|key| !goes_with(key)) {
        return invalid("the words and data were made for another option than this answer has");
    }
    if template.as_deref().is_some_and(|name| !is_id(name)) {
        return invalid("template is no name of a template");
    }
    if made_for.is_some_and(|version| !(1..=input.ask_version).contains(&version)) {
        return invalid("madeFor is no version that the ask has had");
    }
    Ok(())
}

/// `pushed` is the version of the ask's last push: what was made for that one needs no mark.
fn put_prepared(
    tx: &Transaction,
    live: &Versioned,
    doc: &mut Value,
    prepared: &Prepared,
    pushed: i64,
) -> Result<()> {
    if !prepared.words.trim().is_empty() {
        doc["words"] = prepared.words.trim().into();
    }
    if !prepared.data.is_empty() {
        doc["data"] = prepared.data.clone().into();
    }
    if let Some(key) = &prepared.words_for {
        doc["wordsFor"] = key.as_str().into();
    }
    if let Some(name) = &prepared.template {
        let made_for = prepared.made_for.unwrap_or(pushed);
        doc["template"] = templates::as_of(tx, &live.id, name, made_for)?;
    }
    if let Some(version) = prepared.made_for.filter(|version| *version < pushed) {
        doc["madeFor"] = version.into();
    }
    Ok(())
}

/// The same answer to the same text, whenever and in whichever browser it was given. One that the owner has
/// reopened is marked, so that is another one. So is the same by another way: the owner may be confirming
/// what a program has sent.
fn is_repeated(before: &Value, now: &Value) -> bool {
    let but_when = |doc: &Value| {
        let mut fields = doc.as_object().cloned().unwrap_or_default();
        fields.remove("at");
        if let Some(via) = fields.get_mut("via").and_then(Value::as_object_mut) {
            via.remove("browser");
        }
        fields
    };
    but_when(before) == but_when(now)
}
