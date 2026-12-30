//! Whose an ask is, and who is told of it (ADR-0026). The rule itself is [`Asker::sees`].

use std::collections::BTreeSet;

use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::ending::{log, refuse_settled};
use super::in_chat::{refuse_in_chat, waiting};
use super::{is_decision, live_ask, read_answer, read_ask, str_field, Store};
use crate::asker::{Asker, Whose};
use crate::error::{Error, Result};
use crate::model::{Actor, Exchange, Role, Versioned};

/// The owner's answer to an ask of a session, which is to hear of it (ADR-0029).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Owed {
    pub ask: String,
    pub version: i64,
    pub session: String,
}

const ANSWERED: &str = "ask.answered";
const TAKEN: &str = "ask.taken";

const COLUMNS: &str = "id, status, role, session, no_role, who";

/// An ask without its text.
pub(super) struct Known {
    pub id: String,
    pub status: String,
    pub whose: Whose,
}

type KnownRow = (String, String, String, Option<String>, bool, Option<String>);

fn known_row(r: &Row) -> rusqlite::Result<KnownRow> {
    Ok((
        r.get(0)?,
        r.get(1)?,
        r.get(2)?,
        r.get(3)?,
        r.get(4)?,
        r.get(5)?,
    ))
}

impl Known {
    fn read((id, status, role, session, no_role, name): KnownRow) -> Result<Self> {
        let role = Role::from_key(&role)?;
        let whose = Whose {
            role,
            session,
            no_role,
            name,
        };
        Ok(Known { id, status, whose })
    }

    /// Whether its role still has something to do about it, or the owner has.
    fn is_open(&self) -> bool {
        matches!(&*self.status, "open" | "removed")
    }
}

/// Every ask of the board, in the order they arrived. There are few: an ended one stays for a week.
pub(super) fn known(conn: &Connection) -> Result<Vec<Known>> {
    let mut stmt = conn.prepare(&format!("select {COLUMNS} from asks order by rowid"))?;
    let rows = stmt.query_map([], known_row)?;
    rows.map(|row| Known::read(row?)).collect()
}

/// The same without what only waits in the chat of its session.
fn asks(conn: &Connection) -> Result<Vec<Known>> {
    let in_chat: BTreeSet<_> = waiting(conn)?.into_iter().map(|ask| ask.id).collect();
    let mut asks = known(conn)?;
    asks.retain(|ask| !in_chat.contains(&ask.id));
    Ok(asks)
}

pub(super) fn whose(conn: &Connection, id: &str) -> Result<Option<Whose>> {
    let sql = format!("select {COLUMNS} from asks where id = ?1");
    let row = conn.query_row(&sql, [id], known_row).optional()?;
    row.map(|row| Ok(Known::read(row)?.whose)).transpose()
}

/// The questions of one dialog of a chat go together: its hook hands over all of their answers or none, and would take
/// the others back.
fn with_its_dialog(conn: &Connection, by: &Asker, ask: Known) -> Result<Vec<Known>> {
    let dialog = |ask: &Known| {
        let refs = live_ask(conn, &ask.id)?.doc["refs"].take();
        let of = |name| str_field(&refs, name).map(str::to_owned);
        Ok::<_, Error>(of("call").zip(of("session")))
    };
    let Some(own) = dialog(&ask)? else {
        return Ok(vec![ask]);
    };
    let mut all = Vec::new();
    for ask in known(conn)? {
        if ask.is_open() && by.owns(&ask.whose) && dialog(&ask)?.as_ref() == Some(&own) {
            all.push(ask);
        }
    }
    Ok(all)
}

/// [`own_ask`], for whoever changes it: that one has it from then on, also if the owner reopens it.
pub(super) fn take_on(tx: &Transaction, by: &Asker, id: &str) -> Result<Versioned> {
    let ask = own_ask(tx, by, id)?;
    give_to(tx, by, &ask.id)?;
    Ok(ask)
}

fn give_to(tx: &Transaction, by: &Asker, id: &str) -> Result<()> {
    let sql = "update asks set session = ?2 where id = ?1";
    tx.execute(sql, params![id, by.from.session])?;
    Ok(())
}

pub(super) fn was_taken(conn: &Connection, id: &str) -> Result<bool> {
    let sql = "select exists(select 1 from events where subject = ?1 and kind = ?2)";
    Ok(conn.query_row(sql, [id, TAKEN], |r| r.get(0))?)
}

/// The ask that `by` calls `id`, if a session can take it.
fn unsettled_ask(conn: &Connection, by: &Asker, id: &str) -> Result<Known> {
    let ask = known_ask(conn, by, id)?;
    if !ask.is_open() {
        let answer = read_answer(conn, &ask.id)?;
        refuse_settled(&live_ask(conn, &ask.id)?, answer.as_ref())?;
        return Err(Error::NotOpen {
            id: ask.id,
            status: ask.status,
        });
    }
    Ok(ask)
}

impl Store {
    pub fn whose(&self, id: &str) -> Result<Option<Whose>> {
        whose(&self.conn, id)
    }

    /// Asks that wait for the owner, or whose answer or removal nobody has settled, are the calling session's from now
    /// on: the one with that id, or all of its role. Nothing else about them changes. Returns them as they stand, also
    /// those that it had already, so the same call again returns the same.
    pub fn take(&mut self, by: impl Into<Asker>, id: Option<&str>) -> Result<Vec<Exchange>> {
        let by = by.into();
        if by.from.session.is_none() {
            return Err(Error::NoSession);
        }
        let now = self.now();
        let tx = self.conn.transaction()?;
        let wanted = match id {
            Some(id) => {
                let ask = unsettled_ask(&tx, &by, id)?;
                refuse_in_chat(&tx, &live_ask(&tx, &ask.id)?)?;
                with_its_dialog(&tx, &by, ask)?
            }
            None => {
                let of_role = |ask: &Known| ask.is_open() && ask.whose.role == by.role;
                asks(&tx)?.into_iter().filter(of_role).collect()
            }
        };
        let mut taken = Vec::new();
        for Known { id, whose, .. } in wanted {
            let ask = live_ask(&tx, &id)?;
            if !by.has_asked(&whose) {
                give_to(&tx, &by, &id)?;
                let payload = json!({ "version": ask.version });
                log(&tx, &now, Actor::Role(&by.role), TAKEN, &ask, payload)?;
            }
            let answer = read_answer(&tx, &id)?;
            taken.push(Exchange { ask, answer });
        }
        tx.commit()?;
        Ok(taken)
    }

    /// What `by` could take beside the asks of its role: the other ones of its project that aren't settled, by their
    /// ids, each with its role as it was said, if one was.
    pub(crate) fn of_others(&self, by: &Asker) -> Result<Vec<(String, Option<String>)>> {
        let is_beside = |ask: &Known| {
            let Whose { role, .. } = &ask.whose;
            let is_of_project = role.project() == by.role.project();
            ask.is_open() && is_of_project && *role != by.role && !by.has_asked(&ask.whose)
        };
        let others = asks(&self.conn)?.into_iter().filter(is_beside);
        let others = others.map(|Known { id, whose, .. }| {
            let said = || whose.name.unwrap_or_else(|| whose.role.to_string());
            (id, (!whose.no_role).then(said))
        });
        Ok(others.collect())
    }

    /// Whether a session has ever taken it from another one: no hook of its own waits for it any more.
    pub(crate) fn was_taken(&self, id: &str) -> Result<bool> {
        was_taken(&self.conn, id)
    }

    /// The sessions that have put up, taken or changed an ask after the event `since`, and still have it: whoever
    /// changes one has it from then on. A draft doesn't count, because [`Store::page_cursor`] passes over it: one after
    /// `since` can be older than the call that got `since` from there.
    pub(crate) fn seen_since(&self, since: i64) -> Result<Vec<String>> {
        let mut seen = self.conn.prepare(
            "select distinct session from asks join events on subject = asks.id
             where seq > ?1 and kind glob 'ask.*' and actor not in (?2, ?3) and session is not null",
        )?;
        let nobodys = [Actor::Owner, Actor::Board].map(Actor::key);
        let seen = seen.query_map(params![since, nobodys[0], nobodys[1]], |r| r.get(0))?;
        Ok(seen.collect::<rusqlite::Result<_>>()?)
    }

    /// The asks that `by` is told of, in the order they arrived.
    pub fn seen_by(&self, by: impl Into<Asker>) -> Result<Vec<Versioned>> {
        let by = by.into();
        let mut out = Vec::new();
        for ask in known(&self.conn)? {
            if by.sees(&ask.whose) {
                out.extend(read_ask(&self.conn, &ask.id)?);
            }
        }
        Ok(out)
    }

    /// What `by` still has to settle, in the order the asks arrived: open asks with a decision,
    /// and the ones the owner removed, which carry no answer. "Later" is no decision. One the owner
    /// reopened is here with the old answer marked `reopened`, which can't be settled again. So is an open
    /// ask without a decision whose template has [`Store::problems`].
    pub fn unsettled(&self, by: impl Into<Asker>) -> Result<Vec<Exchange>> {
        let mut out = Vec::new();
        for ask in self.seen_by(by)? {
            let answer = match super::str_field(&ask.doc, "status") {
                Some("removed") => None,
                Some("open") => match self.answer(&ask.id)?.filter(is_decision) {
                    None if self.problems(&ask.id)?.is_none() => continue,
                    decision => decision,
                },
                _ => continue,
            };
            out.push(Exchange { ask, answer });
        }
        Ok(out)
    }

    /// What the session `by` has put up itself and the owner can still answer, or it has to settle, in the order it
    /// arrived. None for a caller without a session.
    pub(crate) fn asked_by(&self, by: &Asker) -> Result<Vec<Exchange>> {
        let mut out = Vec::new();
        for ask in asks(&self.conn)? {
            if ask.is_open() && by.has_asked(&ask.whose) && by.owns(&ask.whose) {
                // As in [`Store::unsettled`]: with a removal no answer counts.
                let answer = match &*ask.status {
                    "removed" => None,
                    _ => self.answer(&ask.id)?,
                };
                let ask = live_ask(&self.conn, &ask.id)?;
                out.push(Exchange { ask, answer });
            }
        }
        Ok(out)
    }

    /// The `seq` of the last answer on the board, whatever has become of it.
    pub(crate) fn last_answer(&self) -> Result<i64> {
        let sql = "select coalesce(max(seq), 0) from events where kind = ?1";
        Ok(self.conn.query_row(sql, [ANSWERED], |r| r.get(0))?)
    }

    /// The same for one ask.
    pub(crate) fn answered_at(&self, id: &str) -> Result<i64> {
        let sql = "select coalesce(max(seq), 0) from events where subject = ?1 and kind = ?2";
        Ok(self.conn.query_row(sql, [id, ANSWERED], |r| r.get(0))?)
    }

    /// What the owner has answered after `since` to asks of sessions that are still open, on the page (ADR-0020), and
    /// [`Store::last_answer`].
    pub(crate) fn owed_since(&self, since: i64) -> Result<(i64, Vec<Owed>)> {
        let sql = "select subject from events where seq > ?1 and kind = ?2 group by subject order by max(seq)";
        let mut answered = self.conn.prepare(sql)?;
        let answered = answered.query_map(params![since, ANSWERED], |r| r.get::<_, String>(0))?;
        let mut owed = Vec::new();
        for ask in answered {
            owed.extend(self.owed(ask?)?);
        }
        Ok((self.last_answer()?, owed))
    }

    /// What sessions that have ended have left with an answer, or reopened by the owner: asks of the whole project,
    /// under whatever role. None for a caller without a session, which can't say who is there.
    pub(crate) fn left_behind(&self, by: &Asker) -> Result<Vec<Owed>> {
        let mut left = Vec::new();
        for Known { id, status, whose } in known(&self.conn)? {
            let is_beside = by.role.project() == whose.role.project() && !by.has_asked(&whose);
            let session = whose.session.filter(|id| !by.from.there.contains(id));
            let (Some(session), "open", true) = (session, &*status, is_beside) else {
                continue;
            };
            if let Some(answer) = read_answer(&self.conn, &id)?.filter(is_decision) {
                left.push(Owed {
                    ask: id,
                    version: answer.version,
                    session,
                });
            }
        }
        Ok(match by.from.session {
            Some(_) => left,
            None => Vec::new(),
        })
    }

    /// The open asks of the role of `by` that it isn't told of, because another session that is there waits for them.
    pub(crate) fn with_another(&self, by: &Asker) -> Result<Vec<String>> {
        let asks = asks(&self.conn)?.into_iter();
        let others = asks.filter(|ask| {
            ask.status == "open" && ask.whose.role == by.role && !by.sees(&ask.whose)
        });
        Ok(others.map(|ask| ask.id).collect())
    }

    /// Whether the answer still stands as it was: the owner can have changed it, put the ask off or taken it back.
    pub(crate) fn is_owed(&self, owed: &Owed) -> Result<bool> {
        Ok(self.owed(owed.ask.clone())?.as_ref() == Some(owed))
    }

    fn owed(&self, ask: String) -> Result<Option<Owed>> {
        let session = whose(&self.conn, &ask)?.and_then(|whose| whose.session);
        let is_open = read_ask(&self.conn, &ask)?.is_some_and(|ask| ask.doc["status"] == "open");
        let answer = self.answer(&ask)?.filter(is_decision);
        let answer = answer.filter(|answer| answer.doc.get("reopened").is_none());
        let answer = answer.filter(|answer| answer.doc["via"]["kind"] == "page");
        let (true, Some(session), Some(answer)) = (is_open, session, answer) else {
            return Ok(None);
        };
        let version = answer.version;
        Ok(Some(Owed {
            ask,
            version,
            session,
        }))
    }

    /// The ids of the asks that the owner can answer.
    pub(crate) fn open_asks(&self) -> Result<BTreeSet<String>> {
        let known = known(&self.conn)?.into_iter();
        let open = known.filter(|ask| ask.status == "open");
        Ok(open.map(|ask| ask.id).collect())
    }

    /// The other roles of the project that have an answer and nobody known who is told of it: one that says its
    /// role in other words than the last time, or for the first time, would wait in vain.
    pub fn unclaimed(&self, by: &Asker) -> Result<Vec<String>> {
        let mut roles = Vec::new();
        for ask in known(&self.conn)? {
            let as_its_role = Asker {
                role: ask.whose.role.clone(),
                from: by.from.clone(),
            };
            let is_left = by.from.session.is_some()
                && by.role.project() == ask.whose.role.project()
                && ask.status == "open"
                && !by.owns(&ask.whose)
                && as_its_role.sees(&ask.whose);
            let name = ask.whose.name.unwrap_or_else(|| ask.whose.role.to_string());
            if is_left && !roles.contains(&name) {
                let answer = read_answer(&self.conn, &ask.id)?;
                if answer.is_some_and(|answer| is_decision(&answer)) {
                    roles.push(name);
                }
            }
        }
        Ok(roles)
    }

    /// The `seq` of the last thing the owner did to one of `by`'s asks: it moves whenever
    /// [`Store::unsettled`] gains something, and never for another role. Deleting an ask that has ended
    /// doesn't count: it would wake every agent that waits, with nothing for it to do.
    ///
    /// For a session it can also go back, when an ask leaves the board or another session has taken one on.
    /// What sessions that are gone have ended themselves is no news, or each one that closes would wake the rest.
    pub fn owner_cursor(&self, by: impl Into<Asker>) -> Result<i64> {
        let by = by.into();
        let owner = Actor::Owner.key();
        if by.from.session.is_none() {
            let sql = "select coalesce((select seq from events
                                        where role = ?1 and actor = ?2 and kind <> 'ask.deleted'
                                        order by seq desc limit 1), 0)";
            let asked = params![by.role.key(), owner];
            return Ok(self.conn.query_row(sql, asked, |r| r.get(0))?);
        }
        let mut last = self.conn.prepare(
            "select coalesce(max(seq), 0) from events
             where subject = ?1 and actor = ?2 and kind <> 'ask.deleted'",
        )?;
        let mut cursor = 0;
        for ask in known(&self.conn)? {
            if by.has_asked(&ask.whose) && by.owns(&ask.whose)
                || ask.is_open() && by.sees(&ask.whose)
            {
                let seq: i64 = last.query_row([&ask.id, &owner], |r| r.get(0))?;
                cursor = cursor.max(seq);
            }
        }
        Ok(cursor)
    }

    /// Whether the owner has done something after `since` that is news to `by`, who last heard of `since`.
    pub(crate) fn has_news(&self, by: &Asker, cursor: i64, since: i64) -> Result<bool> {
        if by.from.session.is_none() {
            return Ok(cursor != since);
        }
        // A cursor that this board has never given is from before it was restored.
        Ok(cursor > since || since > self.cursor()?)
    }
}

/// The ask that `by` calls `id`, if it may change it.
pub(super) fn own_ask(conn: &Connection, by: &Asker, id: &str) -> Result<Versioned> {
    let Known { id, whose, .. } = known_ask(conn, by, id)?;
    let ask = live_ask(conn, &id)?;
    // The hooks of the chat that it was asked in go by its id and its version, and neither has changed. Those that have
    // run for days, perhaps of an older program, would hand the answer to their own session, or take the ask back.
    let from_its_chat =
        |session: &String| str_field(&ask.doc["refs"], "session") == Some(session.as_str());
    let is_from_its_chat = by.from.session.as_ref().is_some_and(from_its_chat);
    if is_from_its_chat && !by.has_asked(&whose) && was_taken(conn, &id)? {
        return Err(Error::Taken(id));
    }
    Ok(ask)
}

/// The same without its text, and also if it is out of the caller's reach by now.
fn known_ask(conn: &Connection, by: &Asker, id: &str) -> Result<Known> {
    let id = by.role.full_id(id)?;
    let sql = format!("select {COLUMNS} from asks where id = ?1");
    let row = conn.query_row(&sql, [&id], known_row).optional()?;
    let ask = Known::read(row.ok_or_else(|| Error::NotFound(id.clone()))?)?;
    if !by.owns(&ask.whose) {
        return Err(Error::WrongRole {
            id,
            owner: ask.whose.role.to_string(),
            caller: by.role.to_string(),
        });
    }
    Ok(ask)
}
