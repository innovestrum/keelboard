//! An answer that the owner gave somewhere else, put on the board by the role that asked (ADR-0021).

use rusqlite::Transaction;
use serde_json::{json, Value};

use super::answers::{check_chosen, put_answer, put_choices, MAX_WORDS_CHARS};
use super::ending::{change, log, refuse_answered, refuse_settled, remark, MAX_REMARK_CHARS};
use super::whose::{take_on, whose};
use super::{check_open, check_version, is_sensitive, proposals, read_answer, Store};
use crate::asker::Asker;
use crate::error::{Error, Result};
use crate::model::{Actor, Exchange, Relayed, Versioned, Via};

/// In place of how the board knew the owner: it didn't, it has the role's word.
const AUTH: &str = "relayed";

impl Store {
    /// Answers and settles an ask of `by` in one write, with evidence that the owner said so elsewhere. The
    /// board checks that there is some, not that it is true. What the owner has decided here wins, and an
    /// ask they reopened waits for them: the same relaying must not lock it again.
    pub fn relay(&mut self, by: impl Into<Asker>, relayed: Relayed) -> Result<Exchange> {
        let by = by.into();
        let Relayed {
            id,
            version,
            choice,
            choices,
            quote,
            link,
            record,
        } = relayed;
        let choices = choices.as_deref();
        let short = |what, text: Option<String>| {
            text.map(|text| remark(what, &text, MAX_REMARK_CHARS))
                .transpose()
        };
        let quote = quote.map(|text| remark("a quote", &text, MAX_WORDS_CHARS));
        let (quote, link) = (quote.transpose()?, short("a link", link)?);
        let record = short("a record", record)?;
        if quote.is_none() && link.is_none() {
            return Err(Error::NoEvidence);
        }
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
/// may not know it, and a reopening gives it back to the owner.
fn put_off_with(later: &Versioned) -> Option<Value> {
    let has = |name: &str| later.doc.get(name).is_some_and(|value| value != "");
    let is_more = ["note", "words", "data"].into_iter().any(has);
    is_more.then(|| later.doc.clone())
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
