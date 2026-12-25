//! An answer that the owner gave somewhere else, put on the board by the role that asked (ADR-0021).

use rusqlite::Transaction;
use serde_json::{json, Map, Value};

use super::answers::{put_answer, MAX_WORDS_CHARS};
use super::ending::{
    change, log, own_ask, refuse_answered, refuse_settled, remark, MAX_REMARK_CHARS,
};
use super::{check_open, check_version, is_sensitive, option_keys, read_answer, Store};
use crate::error::{Error, Result};
use crate::model::{Actor, Exchange, Relayed, Role, Versioned, Via};

/// In place of how the board knew the owner: it didn't, it has the role's word.
const AUTH: &str = "relayed";

impl Store {
    /// Answers and settles an ask of `role` in one write, with evidence that the owner said so elsewhere. The
    /// board checks that there is some, not that it is true. What the owner has decided here wins, and an
    /// ask they reopened waits for them: the same relaying must not lock it again.
    pub fn relay(&mut self, role: &Role, relayed: Relayed) -> Result<Exchange> {
        let Relayed {
            id,
            version,
            choice,
            quote,
            link,
            record,
        } = relayed;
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
        let live = own_ask(&tx, role, &id)?;
        let before = read_answer(&tx, &id)?;
        if live.doc.get("removedAt").is_none() {
            refuse_settled(&live, before.as_ref())?;
        }
        check_open(&live)?;
        refuse_answered(&tx, &live)?;
        refuse_reopened(&tx, before.as_ref(), &id)?;
        check_version(&live, version)?;
        check_choice(&live, choice.as_deref(), quote.as_deref())?;
        let via = Via::Relayed {
            role: role.clone(),
            link,
        };
        let mut doc = json!({
            "choice": choice, "note": quote.unwrap_or_default(), "at": now, "for": live.doc["createdAt"],
            "askVersion": live.version, "auth": AUTH, "via": serde_json::to_value(via)?
        });
        if let Some(record) = record {
            doc["record"] = record.into();
        }
        if let Some(later) = before.as_ref().and_then(put_off_with) {
            doc["later"] = later;
        }
        let answer = put_answer(&tx, &id, before.as_ref(), doc)?;
        let patch = json!({ "status": "settled", "settledAt": now });
        let ask = change(&tx, live, patch)?;
        // Neither quote nor link: the log outlives the ask, and holds no text (ADR-0012).
        let payload = json!({ "version": ask.version, "answer": answer.version });
        log(&tx, &now, Actor::Role(role), "ask.relayed", &ask, payload)?;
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

/// What the owner has written here with "later". It is in no inbox, so the role may not know it, and it can
/// say more than the relayed answer does.
fn put_off_with(later: &Versioned) -> Option<Value> {
    let said = |name: &&str| {
        let value = later.doc.get(*name)?;
        let is_empty = value.as_str() == Some("");
        (!is_empty).then(|| ((*name).to_owned(), value.clone()))
    };
    let mut kept: Map<_, _> = ["note", "words", "data"].iter().filter_map(said).collect();
    if kept.is_empty() {
        return None;
    }
    kept.insert("at".into(), later.doc["at"].clone());
    Some(kept.into())
}

fn check_choice(live: &Versioned, choice: Option<&str>, quote: Option<&str>) -> Result<()> {
    let id = &live.id;
    if is_sensitive(&live.doc) {
        return Err(Error::NeedsPasskey(id.clone()));
    }
    match choice {
        None if quote.is_none() => Err(Error::Invalid(
            "without an option the owner's own words are the answer: send them as the quote".into(),
        )),
        Some(key) if !option_keys(&live.doc).any(|known| known == key) => {
            Err(Error::Invalid(format!("{id} has no option {key}")))
        }
        _ => Ok(()),
    }
}
