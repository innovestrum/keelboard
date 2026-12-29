//! An answer that the owner gave somewhere else, put on the board by the role that asked (ADR-0021).

use rusqlite::Transaction;
use serde_json::{json, Value};

use super::answers::{check_chosen, put_answer, put_choices, MAX_WORDS_CHARS};
use super::ending::{change, log, refuse_answered, refuse_settled, remark, MAX_REMARK_CHARS};
use super::in_chat::refuse_in_chat;
use super::whose::{own_ask, take_on, whose};
use super::{check_open, check_version, is_sensitive, proposals, read_answer, str_field, Store};
use crate::asker::{Asker, Whose};
use crate::error::{Error, Result};
use crate::model::{Actor, Exchange, Relayed, Versioned, Via};

/// In place of how the board knew the owner: it didn't, it has the role's word.
const AUTH: &str = "relayed";

impl Store {
    /// Answers and settles an ask of `by` in one write, with evidence that the owner said so elsewhere. The
    /// board checks that there is some, not that it is true. What the owner has decided here wins, and an
    /// ask they reopened waits for them: the same relaying must not lock it again.
    ///
    /// With `later` the owner has only put it off: see [`Store::put_off`].
    pub fn relay(&mut self, by: impl Into<Asker>, relayed: Relayed) -> Result<Exchange> {
        let by = by.into();
        if relayed.later {
            return self.put_off(&by, relayed);
        }
        let Relayed {
            id,
            version,
            choice,
            choices,
            quote,
            link,
            record,
            later: _,
        } = relayed;
        let choices = choices.as_deref();
        let (quote, link) = evidence(quote, link)?;
        let record = record.map(|text| remark("a record", &text, MAX_REMARK_CHARS));
        let record = record.transpose()?;
        let now = self.now();
        let tx = self.conn.transaction()?;
        let live = take_on(&tx, &by, &id)?;
        // The one that the page names beside the ask.
        let role = whose(&tx, &live.id)?.map_or(by.role, |whose| whose.role);
        let before = read_answer(&tx, &live.id)?;
        if live.doc.get("removedAt").is_none() {
            refuse_settled(&live, before.as_ref())?;
        }
        check_open(&live)?;
        refuse_in_chat(&tx, &live)?;
        proposals::refuse_elsewhere(&tx, &live.id)?;
        refuse_answered(&tx, &live)?;
        refuse_reopened(&tx, before.as_ref(), &live.id)?;
        check_version(&live, version)?;
        check_said(&live, choice.as_deref(), choices, quote.as_deref())?;
        let via = Via::Relayed {
            role: role.clone(),
            link,
        };
        let mut doc = json!({
            "choice": choice, "note": quote.unwrap_or_default(), "at": now, "for": live.doc["createdAt"],
            "askVersion": live.version, "auth": AUTH, "via": serde_json::to_value(via)?
        });
        put_choices(&mut doc, &live, choices);
        if let Some(record) = record {
            doc["record"] = record.into();
        }
        if let Some(later) = before.as_ref().and_then(put_off_with) {
            doc["later"] = later;
        }
        let answer = put_answer(&tx, &live.id, before.as_ref(), doc)?;
        let patch = json!({ "status": "settled", "settledAt": now });
        let ask = change(&tx, live, patch)?;
        // Neither quote nor link: the log outlives the ask, and holds no text (ADR-0012).
        let payload = json!({ "version": ask.version, "answer": answer.version });
        log(&tx, &now, Actor::Role(&role), "ask.relayed", &ask, payload)?;
        tx.commit()?;
        let answer = Some(answer);
        Ok(Exchange { ask, answer })
    }

    /// The owner has said elsewhere that they answer later. That is no answer, so nothing is settled. An ask that its
    /// agent has taken back comes back with it, in one write: it never stands open in between. What the owner has put
    /// off here themselves stays as they wrote it, and the same call again changes nothing.
    fn put_off(&mut self, by: &Asker, relayed: Relayed) -> Result<Exchange> {
        if relayed.choice.is_some() || relayed.choices.is_some() || relayed.record.is_some() {
            return Err(Error::Invalid(
                "later is no answer: it goes without an option and without a record".into(),
            ));
        }
        let (quote, link) = evidence(relayed.quote, relayed.link)?;
        let now = self.now();
        let tx = self.conn.transaction()?;
        let live = own_ask(&tx, by, &relayed.id)?;
        let whose = whose(&tx, &live.id)?;
        let before = read_answer(&tx, &live.id)?;
        let is_back = check_put_off(&tx, by, &live, whose.as_ref(), before.as_ref())?;
        // The one that the page names beside the ask.
        let role = whose.map_or_else(|| by.role.clone(), |whose| whose.role);
        let via = Via::Relayed {
            role: role.clone(),
            link,
        };
        let via = serde_json::to_value(via)?;
        let note = quote.unwrap_or_default();
        let stands = before.filter(|before| {
            !is_relayed(before) || (before.doc["note"] == note && before.doc["via"] == via)
        });
        if stands.is_some() && !is_back {
            return Ok(Exchange {
                ask: live,
                answer: stands,
            });
        }
        check_version(&live, relayed.version)?;
        let mut ask = take_on(&tx, by, &relayed.id)?;
        if is_back {
            if let Some(fields) = ask.doc.as_object_mut() {
                fields.remove("withdrawnAt");
                fields.remove("withdrawReason");
            }
            ask = change(&tx, ask, json!({ "status": "open" }))?;
        }
        let answer = match stands {
            Some(own) => own,
            None => {
                let doc = json!({
                    "choice": "later", "note": note, "at": now, "for": ask.doc["createdAt"],
                    "askVersion": ask.version, "auth": AUTH, "via": via
                });
                let before = read_answer(&tx, &ask.id)?;
                put_answer(&tx, &ask.id, before.as_ref(), doc)?
            }
        };
        let payload = json!({ "version": ask.version, "answer": answer.version, "later": true });
        log(&tx, &now, Actor::Role(&role), "ask.relayed", &ask, payload)?;
        tx.commit()?;
        let answer = Some(answer);
        Ok(Exchange { ask, answer })
    }
}

/// The quote and the link, of which there has to be one.
fn evidence(
    quote: Option<String>,
    link: Option<String>,
) -> Result<(Option<String>, Option<String>)> {
    let quote = quote.map(|text| remark("a quote", &text, MAX_WORDS_CHARS));
    let link = link.map(|text| remark("a link", &text, MAX_REMARK_CHARS));
    match (quote.transpose()?, link.transpose()?) {
        (None, None) => Err(Error::NoEvidence),
        given => Ok(given),
    }
}

/// Whether the ask was taken back and comes back with it.
fn check_put_off(
    tx: &Transaction,
    by: &Asker,
    live: &Versioned,
    whose: Option<&Whose>,
    before: Option<&Versioned>,
) -> Result<bool> {
    // Its own session is told what the owner says there, and may go by it already.
    let is_anothers = |whose: &Whose| whose.session.is_some() && !by.has_asked(whose);
    if whose.is_some_and(is_anothers) {
        return Err(Error::OtherSession(live.id.clone()));
    }
    if live.doc.get("removedAt").is_none() {
        refuse_settled(live, before)?;
    }
    let is_withdrawn = str_field(&live.doc, "status") == Some("withdrawn");
    // Another ask has taken the place of a replaced one.
    let is_back = is_withdrawn && live.doc.get("replacedBy").is_none();
    if !is_back {
        check_open(live)?;
    }
    refuse_in_chat(tx, live)?;
    if is_sensitive(&live.doc) {
        return Err(Error::NeedsPasskey(live.id.clone()));
    }
    proposals::refuse_elsewhere(tx, &live.id)?;
    refuse_answered(tx, live)?;
    refuse_reopened(tx, before, &live.id)?;
    Ok(is_back)
}

fn is_relayed(answer: &Versioned) -> bool {
    answer.doc["via"]["kind"] == AUTH
}

/// Also once a "later" has taken the place of the answer that was marked. The log never forgets.
fn refuse_reopened(tx: &Transaction, before: Option<&Versioned>, id: &str) -> Result<()> {
    let sql = "select exists(select 1 from events where subject = ?1 and kind = 'ask.reopened')";
    match before {
        Some(answer) if tx.query_row(sql, [id], |r| r.get(0))? => Err(Error::Answered {
            id: id.into(),
            answer: Box::new(answer.clone()),
        }),
        _ => Ok(()),
    }
}

/// What the owner has said here with "later", if there is more to it than that. It is in no inbox, so the role
/// may not know it, and a reopening gives it back to the owner. Not what an agent has quoted: that isn't the owner's own.
fn put_off_with(later: &Versioned) -> Option<Value> {
    let has = |name: &str| later.doc.get(name).is_some_and(|value| value != "");
    let is_more = ["note", "words", "data"].into_iter().any(has);
    (is_more && !is_relayed(later)).then(|| later.doc.clone())
}

fn check_said(
    live: &Versioned,
    choice: Option<&str>,
    choices: Option<&[String]>,
    quote: Option<&str>,
) -> Result<()> {
    if is_sensitive(&live.doc) {
        return Err(Error::NeedsPasskey(live.id.clone()));
    }
    if choice.is_none() && choices.is_none() && quote.is_none() {
        return Err(Error::Invalid(
            "without an option the owner's own words are the answer: send them as the quote".into(),
        ));
    }
    check_chosen(live, choice, choices)
}
