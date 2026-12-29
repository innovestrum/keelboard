//! What waits in the chat of its session (ADR-0032): a question at the end of a message, or a permission prompt. The
//! plugin's hooks put it up like an ask, but the board takes no answer to it and gives it to no other session.

use std::collections::HashSet;

use rusqlite::Connection;

use super::whose::{known, was_taken};
use super::{live_ask, read_answer, Store};
use crate::error::{Error, Result};
use crate::model::{is_of_hook, Versioned};

/// One from before ADR-0032 that the owner has answered, put off or removed, or that another session has taken over,
/// stays an ask.
pub(super) fn is_in_chat(conn: &Connection, ask: &Versioned) -> Result<bool> {
    let is_ask =
        || Ok::<_, Error>(read_answer(conn, &ask.id)?.is_some() || was_taken(conn, &ask.id)?);
    let is_removed = ask.doc.get("removedAt").is_some();
    Ok(ask.is_from_message() && !is_removed && !is_ask()?)
}

pub(super) fn refuse_in_chat(conn: &Connection, ask: &Versioned) -> Result<()> {
    match is_in_chat(conn, ask)? {
        true => Err(Error::InChat(ask.id.clone())),
        false => Ok(()),
    }
}

pub(super) fn waiting(conn: &Connection) -> Result<Vec<Versioned>> {
    let mut waiting = Vec::new();
    for known in known(conn)? {
        if known.status == "open" && is_of_hook(&known.id) {
            let ask = live_ask(conn, &known.id)?;
            if is_in_chat(conn, &ask)? {
                waiting.push(ask);
            }
        }
    }
    Ok(waiting)
}

impl Store {
    /// All that waits so, in the order it arrived. Of one session a question gives way to a permission prompt, which
    /// stands in front of it in the chat too, and is there again after it.
    pub(crate) fn in_chat(&self) -> Result<Vec<Versioned>> {
        let session = |ask: &Versioned| ask.doc["refs"]["session"].as_str().map(str::to_owned);
        let mut all = waiting(&self.conn)?;
        let prompts = all.iter().filter(|ask| ask.is_from_prompt());
        let stopped: HashSet<_> = prompts.map(session).collect();
        all.retain(|ask| ask.is_from_prompt() || !stopped.contains(&session(ask)));
        Ok(all)
    }

    pub(crate) fn is_in_chat(&self, ask: &Versioned) -> Result<bool> {
        is_in_chat(&self.conn, ask)
    }
}
