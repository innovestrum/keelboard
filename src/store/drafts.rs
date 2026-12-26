//! Asks before the owner sees them, and asks that take an older one's place (ADR-0012).

use rusqlite::{params, Connection, Transaction};
use serde_json::{json, Value};

use super::ending::{change, log, refuse_answered};
use super::lengths::long_texts;
use super::whose::take_on;
use super::{
    check_open, check_version, live_ask, merge, read_answer, read_ask, str_field, templates, Store,
};
use crate::asker::Asker;
use crate::error::{Error, Result};
use crate::model::{id_beside, short_id, Actor, Exchange, Pushed, Versioned};

impl Store {
    /// A draft for any role to review. What is published is what was read here if the review names the
    /// version and [`Store::publish`] gets the same one.
    pub fn draft(&self, id: &str) -> Result<Versioned> {
        let ask = live_ask(&self.conn, id)?;
        check_draft(&ask)?;
        Ok(ask)
    }

    /// Puts `by`'s draft on the owner's board as it stands at `version`, and withdraws the ask it
    /// replaces. The content doesn't change, so the version stays, and a repeated call succeeds.
    pub fn publish(&mut self, by: impl Into<Asker>, id: &str, version: i64) -> Result<Pushed> {
        let by = by.into();
        let now = self.now();
        let tx = self.conn.transaction()?;
        let mut ask = take_on(&tx, &by, id)?;
        if !ask.is_draft() {
            check_open(&ask)?;
        }
        check_version(&ask, version)?;
        if !ask.is_draft() {
            return pushed(&tx, ask);
        }
        replace_older(&tx, &now, &by, id, &ask.doc)?;
        merge(&mut ask.doc, json!({ "status": "open" }));
        // Asks are listed as they reached the owner, and this one does so now.
        tx.execute(
            "update asks set status = 'open', doc = ?2, rowid = (select max(rowid) + 1 from asks)
             where id = ?1",
            params![ask.id, ask.doc.to_string()],
        )?;
        let payload = templates::pushed_payload(version, &ask.doc);
        log(
            &tx,
            &now,
            Actor::Role(&by.role),
            "ask.pushed",
            &ask,
            payload,
        )?;
        let out = pushed(&tx, ask)?;
        tx.commit()?;
        Ok(out)
    }
}

pub(super) fn check_draft(ask: &Versioned) -> Result<()> {
    if ask.is_draft() {
        return Ok(());
    }
    Err(Error::NotDraft {
        id: ask.id.clone(),
        status: str_field(&ask.doc, "status").unwrap_or_default().into(),
    })
}

/// `doc` goes up as `id`: withdraws the ask it replaces, unless the owner has answered that one. No
/// version is asked for: it guards corrections by the same role, and the new ask takes over the whole
/// question.
pub(super) fn replace_older(
    tx: &Transaction,
    now: &str,
    by: &Asker,
    id: &str,
    doc: &Value,
) -> Result<()> {
    let Some(older) = str_field(doc, "replaces") else {
        return Ok(());
    };
    let older = take_on(tx, by, older)?;
    check_open(&older)?;
    refuse_answered(tx, &older)?;
    let newer = short_id(id);
    let patch = json!({ "status": "withdrawn", "withdrawnAt": now, "replacedBy": newer });
    let older = change(tx, older, patch)?;
    let payload = json!({ "version": older.version, "replacedBy": newer });
    log(
        tx,
        now,
        Actor::Role(&by.role),
        "ask.withdrawn",
        &older,
        payload,
    )
}

/// What a push returns, read back so that a repeated one gets the same.
pub(super) fn pushed(conn: &Connection, ask: Versioned) -> Result<Pushed> {
    let older = match str_field(&ask.doc, "replaces") {
        Some(older) => read_ask(conn, &id_beside(&ask.id, older))?,
        None => None,
    };
    let replaced = match older {
        Some(older) if str_field(&older.doc, "replacedBy") == Some(short_id(&ask.id)) => {
            Some(Exchange {
                answer: read_answer(conn, &older.id)?,
                ask: older,
            })
        }
        _ => None,
    };
    let long = long_texts(&ask.doc);
    Ok(Pushed {
        ask,
        replaced,
        long,
    })
}
