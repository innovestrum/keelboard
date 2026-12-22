//! Asks before the owner sees them, and asks that take an older one's place (ADR-0012).

use std::collections::HashSet;

use rusqlite::{params, Connection, Transaction};
use serde_json::{json, Value};

use super::ending::{change, log, own_ask, refuse_answered};
use super::lengths::long_texts;
use super::{check_open, check_version, live_ask, merge, read_answer, read_ask, str_field, Store};
use crate::error::{Error, Result};
use crate::model::{Actor, Exchange, Pushed, Role, Versioned};

impl Store {
    /// A draft for any role to review. What is published is what was read here if the review names the
    /// version and [`Store::publish`] gets the same one.
    pub fn draft(&self, id: &str) -> Result<Versioned> {
        let ask = live_ask(&self.conn, id)?;
        check_draft(&ask)?;
        Ok(ask)
    }

    /// Puts `role`'s draft on the owner's board as it stands at `version`, and withdraws the ask it
    /// replaces. The content doesn't change, so the version stays, and a repeated call succeeds.
    pub fn publish(&mut self, role: &Role, id: &str, version: i64) -> Result<Pushed> {
        let now = self.now();
        let tx = self.conn.transaction()?;
        let mut ask = own_ask(&tx, role, id)?;
        if !ask.is_draft() {
            check_open(&ask)?;
        }
        check_version(&ask, version)?;
        if !ask.is_draft() {
            return pushed(&tx, ask);
        }
        replace_older(&tx, &now, role, id, &ask.doc)?;
        merge(&mut ask.doc, json!({ "status": "open" }));
        // Asks are listed as they reached the owner, and this one does so now.
        tx.execute(
            "update asks set status = 'open', doc = ?2, rowid = (select max(rowid) + 1 from asks)
             where id = ?1",
            params![id, ask.doc.to_string()],
        )?;
        let payload = json!({ "version": version });
        log(&tx, &now, Actor::Role(role), "ask.pushed", &ask, payload)?;
        let out = pushed(&tx, ask)?;
        tx.commit()?;
        Ok(out)
    }

    /// The owner never saw it, so nothing of it stays to be read, its files included.
    pub(super) fn drop_draft(&mut self, role: &Role, id: &str, version: i64) -> Result<Exchange> {
        let dropped = self.take_off(Actor::Role(role), "withdrawn", |tx, _| {
            let ask = own_ask(tx, role, id)?;
            check_draft(&ask)?;
            check_version(&ask, version)?;
            Ok((vec![ask], HashSet::new()))
        })?;
        let ask = dropped.into_iter().next();
        ask.map(|ask| Exchange { ask, answer: None })
            .ok_or_else(|| Error::NotFound(id.into()))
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
    role: &Role,
    id: &str,
    doc: &Value,
) -> Result<()> {
    let Some(older) = str_field(doc, "replaces") else {
        return Ok(());
    };
    let older = own_ask(tx, role, older)?;
    check_open(&older)?;
    refuse_answered(tx, &older)?;
    let patch = json!({ "status": "withdrawn", "withdrawnAt": now, "replacedBy": id });
    let older = change(tx, older, patch)?;
    let payload = json!({ "version": older.version, "replacedBy": id });
    log(tx, now, Actor::Role(role), "ask.withdrawn", &older, payload)
}

/// What a push returns, read back so that a repeated one gets the same.
pub(super) fn pushed(conn: &Connection, ask: Versioned) -> Result<Pushed> {
    let older = match str_field(&ask.doc, "replaces") {
        Some(older) => read_ask(conn, older)?,
        None => None,
    };
    let replaced = match older {
        Some(older) if str_field(&older.doc, "replacedBy") == Some(&*ask.id) => Some(Exchange {
            answer: read_answer(conn, &older.id)?,
            ask: older,
        }),
        _ => None,
    };
    let long = long_texts(&ask.doc);
    Ok(Pushed {
        ask,
        replaced,
        long,
    })
}
