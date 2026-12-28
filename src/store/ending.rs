//! How an ask ends (ADR-0012): its role settles the answer or withdraws the ask, the owner may reopen
//! a settled one, and after [`MEMORY_DAYS`], or at once if the owner says so, it leaves the board.

use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection, Transaction};
use serde_json::{json, Value};

use super::whose::{known, take_on, was_taken};
use super::{
    append, check_open, check_version, is_decision, live_ask, merge, problems, read_answer,
    read_ask, refs_of, shown_ask, str_field, templates, write_ask, Store, ENDED_AT,
};
use crate::asker::Asker;
use crate::blobs::{self, BlobId};
use crate::error::{Error, Result};
use crate::model::{Actor, Exchange, Versioned};

/// How long a settled or withdrawn ask stays readable, its files included.
pub const MEMORY_DAYS: u32 = 7;
/// How long a question of a chat stays without an answer. The hook that waits for one gives up after as long.
const PASSING_DAYS: u32 = 3;
/// The longest link to a record, or reason for a withdrawal.
pub const MAX_REMARK_CHARS: usize = 500;

/// A question that an agent has asked in passing, in its chat, and that nobody has answered or put off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Passing {
    pub id: String,
    pub version: i64,
    /// Whose it is, if that is known.
    pub session: Option<String>,
}

impl Store {
    /// Locks the answer `by` has read and recorded, or, with no `answer`, acknowledges that the
    /// owner removed the ask. `record` says where the decision was written down. Returns the ask as
    /// the page shows it from now on, with the locked answer. Of two callers only the first succeeds.
    pub fn settle(
        &mut self,
        by: impl Into<Asker>,
        id: &str,
        answer: Option<i64>,
        record: Option<&str>,
    ) -> Result<Exchange> {
        let by = by.into();
        let record = record.map(|text| remark("a record", text, MAX_REMARK_CHARS));
        let record = record.transpose()?;
        let now = self.now();
        let tx = self.conn.transaction()?;
        let live = take_on(&tx, &by, id)?;
        let mut given = read_answer(&tx, &live.id)?;
        check_settle(&live, given.as_ref(), answer)?;
        if let Some(record) = record {
            let Some(given) = &mut given else {
                return Err(Error::Invalid("a removal has no decision to record".into()));
            };
            merge(&mut given.doc, json!({ "record": record }));
            mark_answer(&tx, given)?;
        }
        let patch = json!({ "status": "settled", "settledAt": now });
        let ask = change(&tx, live, patch)?;
        let payload = json!({ "version": ask.version, "answer": answer });
        log(
            &tx,
            &now,
            Actor::Role(&by.role),
            "ask.settled",
            &ask,
            payload,
        )?;
        tx.commit()?;
        Ok(Exchange { ask, answer: given })
    }

    /// Takes back an ask that nobody needs answered any more. Refused with the answer if there is one,
    /// a reopened one included: the owner has just asked for it back. "Later" is none, but what the
    /// owner wrote with it comes back here. A draft goes at once instead, and the reason with it.
    pub fn withdraw(
        &mut self,
        by: impl Into<Asker>,
        id: &str,
        version: i64,
        reason: &str,
    ) -> Result<Exchange> {
        let by = by.into();
        let reason = remark("a reason", reason, MAX_REMARK_CHARS)?;
        let now = self.now();
        let tx = self.conn.transaction()?;
        let live = take_on(&tx, &by, id)?;
        // Decided in here: published and answered a moment ago, it must not be deleted as a draft.
        if live.is_draft() {
            check_version(&live, version)?;
            let gone = [live];
            let actor = Actor::Role(&by.role);
            let files = clear(&tx, &now, actor, "withdrawn", &gone, HashSet::new())?;
            tx.commit()?;
            self.forget(files);
            let [ask] = gone;
            return Ok(Exchange { ask, answer: None });
        }
        let taken = take_back(&tx, &now, Actor::Role(&by.role), live, version, &reason)?;
        tx.commit()?;
        Ok(taken)
    }

    /// The questions of chats, by the word of `is_one`: how they look is a matter of the hook that puts them up. One
    /// that another session has taken over stays until that settles or withdraws it, like any ask of an agent's.
    pub(crate) fn passing(&self, is_one: fn(&Versioned) -> bool) -> Result<Vec<Passing>> {
        let mut passing = Vec::new();
        for known in known(&self.conn)? {
            if known.status != "open"
                || read_answer(&self.conn, &known.id)?.is_some()
                || was_taken(&self.conn, &known.id)?
            {
                continue;
            }
            if let Some(ask) = read_ask(&self.conn, &known.id)?.filter(is_one) {
                passing.push(Passing {
                    id: ask.id,
                    version: ask.version,
                    session: known.whose.session,
                });
            }
        }
        Ok(passing)
    }

    /// The board takes back a question of a chat, because an answer to it would reach nobody. Refused like
    /// [`Store::withdraw`], and also if the owner has put it off: they may have done either a moment ago.
    pub fn give_up(&mut self, id: &str, version: i64, reason: &str) -> Result<()> {
        let now = self.now();
        let tx = self.conn.transaction()?;
        let live = live_ask(&tx, id)?;
        if let Some(answer) = read_answer(&tx, id)? {
            return Err(Error::Answered {
                id: live.id,
                answer: Box::new(answer),
            });
        }
        take_back(&tx, &now, Actor::Board, live, version, reason)?;
        tx.commit()?;
        Ok(())
    }

    /// The same for those that have stood untouched for [`PASSING_DAYS`].
    pub fn give_up_old(&mut self, is_one: fn(&Versioned) -> bool) -> Result<()> {
        let now = self.now();
        let sql = format!(
            "select max(at) <= {} from events where subject = ?2",
            days_before(PASSING_DAYS)
        );
        for ask in self.passing(is_one)? {
            let is_old = self
                .conn
                .query_row(&sql, [&now, &ask.id], |r| r.get::<_, Option<bool>>(0))?;
            if is_old == Some(true) {
                let why = format!("Nobody answered it for {PASSING_DAYS} days.");
                self.give_up(&ask.id, ask.version, &why)?;
            }
        }
        Ok(())
    }

    /// The owner undoes the lock. The old answer stays, marked `reopened`: it can't be settled again,
    /// or an agent that polls would lock the ask before the owner has changed anything. An open ask
    /// stays as it is.
    pub fn reopen(&mut self, id: &str) -> Result<Versioned> {
        self.reopen_if(id, |_| Ok(()))
    }

    /// The same for the end that the owner saw, its `settledAt`. Reopened, answered and settled once more
    /// since, the ask has another one, and a click on an old page must not undo that.
    pub fn reopen_seen(&mut self, id: &str, ended_at: &str) -> Result<Versioned> {
        self.reopen_if(id, |live| match when_ended(&live.doc) {
            Some(live) if live != ended_at => Err(Error::EndMoved {
                id: id.into(),
                given: ended_at.into(),
                live: live.into(),
            }),
            _ => Ok(()),
        })
    }

    fn reopen_if(
        &mut self,
        id: &str,
        is_meant: impl FnOnce(&Versioned) -> Result<()>,
    ) -> Result<Versioned> {
        let now = self.now();
        let tx = self.conn.transaction()?;
        let mut live = shown_ask(&tx, id)?;
        if live.doc.get("settledAt").is_none() || live.doc.get("removedAt").is_some() {
            check_open(&live)?;
            return Ok(live);
        }
        is_meant(&live)?;
        if let Some(mut answer) = read_answer(&tx, id)? {
            merge(&mut answer.doc, json!({ "reopened": true }));
            mark_answer(&tx, &answer)?;
        }
        if let Some(fields) = live.doc.as_object_mut() {
            fields.remove("settledAt");
        }
        let ask = change(&tx, live, json!({ "status": "open" }))?;
        let payload = json!({ "version": ask.version });
        log(&tx, &now, Actor::Owner, "ask.reopened", &ask, payload)?;
        tx.commit()?;
        Ok(ask)
    }

    /// The owner doesn't want to wait for [`MEMORY_DAYS`]: the ask, its answer and the files it names go
    /// now. The event log keeps the id, never a text. A file a correction took out before, or a second
    /// copy a repeated push uploaded, is in no ask any more: [`Store::expire`] clears it.
    pub fn delete_now(&mut self, id: &str) -> Result<()> {
        self.take_off(Actor::Owner, "deleted", |tx, _| {
            let live = shown_ask(tx, id)?;
            match str_field(&live.doc, "status").unwrap_or_default() {
                "settled" | "withdrawn" => Ok((vec![live], HashSet::new())),
                status => Err(Error::NotEnded {
                    id: id.into(),
                    status: status.into(),
                }),
            }
        })
        .map(drop)
    }

    /// [`Store::delete_now`] for each of `asks` that still has the end the owner saw, all in one write.
    /// Returns the others that are on the board: reopened since, or ended once more. One that is gone
    /// already is what the owner wants.
    pub fn delete_seen(&mut self, asks: &HashMap<String, String>) -> Result<Vec<String>> {
        let mut kept = Vec::new();
        self.take_off(Actor::Owner, "deleted", |tx, _| {
            let mut gone = Vec::new();
            for (id, seen) in asks {
                // A draft doesn't exist for the owner.
                let Some(live) = read_ask(tx, id)?.filter(|ask| !ask.is_draft()) else {
                    continue;
                };
                if when_ended(&live.doc) == Some(seen) {
                    gone.push(live);
                } else {
                    kept.push(live.id);
                }
            }
            Ok((gone, HashSet::new()))
        })?;
        Ok(kept)
    }

    /// Clears the asks that were settled or withdrawn [`MEMORY_DAYS`] ago and the drafts last changed as
    /// long ago, and returns their ids. Files as old that no ask names go too: a correction took them
    /// out, or their push never came. No other ask is ever deleted: a wrong clock can cost this short
    /// memory, a draft, and an upload that waits for its push.
    pub fn expire(&mut self) -> Result<Vec<String>> {
        self.take_off(Actor::Board, "expired", |tx, now| {
            Ok((overdue(tx, now)?, files_before(tx, now)?))
        })
    }

    /// [`clear`]s what `pick` names, as one write, and returns the ids of the asks.
    fn take_off(
        &mut self,
        actor: Actor,
        how: &str,
        pick: impl FnOnce(&Connection, &str) -> Result<(Vec<Versioned>, HashSet<BlobId>)>,
    ) -> Result<Vec<String>> {
        let now = self.now();
        let tx = self.conn.transaction()?;
        let (gone, files) = pick(&tx, &now)?;
        let files = clear(&tx, &now, actor, how, &gone, files)?;
        tx.commit()?;
        self.forget(files);
        Ok(gone.into_iter().map(|ask| ask.id).collect())
    }

    /// What is left to do once a [`clear`] is committed.
    fn forget(&mut self, files: HashSet<BlobId>) {
        self.remove_files(files);
        // Deleted texts are still in the WAL until it is emptied. An export may be reading it: then the
        // next call does it, which is why this runs even when nothing was deleted.
        let empty_wal = "pragma wal_checkpoint(truncate)";
        let _ = self.conn.query_row(empty_wal, [], |_| Ok(()));
    }
}

/// Deletes the asks `gone` with their answers, and of their files and `files` those that no ask left on
/// the board names. Returns the files whose bytes can go. `how` the asks went is what the log says.
fn clear(
    tx: &Transaction,
    now: &str,
    actor: Actor,
    how: &str,
    gone: &[Versioned],
    mut files: HashSet<BlobId>,
) -> Result<HashSet<BlobId>> {
    for ask in gone {
        tx.execute("delete from answers where id = ?1", [&ask.id])?;
        problems::forget(tx, &ask.id)?;
        tx.execute("delete from asks where id = ?1", [&ask.id])?;
        let what = if ask.is_draft() { "draft" } else { "ask" };
        log(tx, now, actor, &format!("{what}.{how}"), ask, json!({}))?;
        blobs::refs_in_ask(&ask.doc, &mut files);
    }
    templates::sweep(tx)?;
    drop_unnamed(tx, files)
}

/// [`MEMORY_DAYS`] before the time `?1`, in SQL.
fn cutoff() -> String {
    days_before(MEMORY_DAYS)
}

/// A time SQLite can't read gives null, and nothing is older than that.
fn days_before(days: u32) -> String {
    format!("strftime('%Y-%m-%dT%H:%M:%fZ', ?1, '-{days} days')")
}

/// The asks whose time is over. A draft's `createdAt` is its role's word, so the log says when it
/// last changed.
fn overdue(conn: &Connection, now: &str) -> Result<Vec<Versioned>> {
    let mut stmt = conn.prepare(&format!(
        "select id from asks where case status
           when 'draft' then (select max(at) from events where subject = asks.id)
           when 'settled' then {ENDED_AT}
           when 'withdrawn' then {ENDED_AT}
         end <= {} order by rowid",
        cutoff()
    ))?;
    let ids = stmt.query_map([now], |r| r.get::<_, String>(0))?;
    ids.map(|id| live_ask(conn, &id?)).collect()
}

fn files_before(conn: &Connection, now: &str) -> Result<HashSet<BlobId>> {
    let sql = format!("select id from blobs where stored_at <= {}", cutoff());
    let mut stmt = conn.prepare(&sql)?;
    let mut files = HashSet::new();
    for id in stmt.query_map([now], |r| r.get::<_, String>(0))? {
        files.extend(BlobId::parse(&id?));
    }
    Ok(files)
}

/// Deletes the rows of those `files` that no ask on the board names, and returns them: the bytes go
/// once this is committed.
fn drop_unnamed(tx: &Transaction, mut files: HashSet<BlobId>) -> Result<HashSet<BlobId>> {
    if !files.is_empty() {
        let named = refs_of(tx, "select doc from asks", [])?;
        files.retain(|file| !named.contains(file));
    }
    for file in &files {
        tx.execute("delete from blobs where id = ?1", [file.to_string()])?;
    }
    Ok(files)
}

/// `None` while its role still has to do something about the ask.
fn when_ended(doc: &Value) -> Option<&str> {
    match str_field(doc, "status")? {
        "settled" => str_field(doc, "settledAt"),
        "withdrawn" => str_field(doc, "withdrawnAt"),
        _ => None,
    }
}

fn check_settle(live: &Versioned, current: Option<&Versioned>, given: Option<i64>) -> Result<()> {
    refuse_settled(live, current)?;
    let id = live.id.clone();
    // Only a caller that names no answer has understood that there is none.
    if live.doc.get("removedAt").is_some() && given.is_none() {
        return Ok(());
    }
    check_open(live)?;
    match current {
        Some(answer) if given != Some(answer.version) => Err(Error::AnswerMoved {
            id,
            current: Box::new(answer.clone()),
            given,
        }),
        Some(answer) if is_decision(answer) && answer.doc.get("reopened").is_none() => Ok(()),
        _ => Err(Error::NotAnswered(id)),
    }
}

/// Of two callers the second learns the first one's record.
pub(super) fn refuse_settled(live: &Versioned, current: Option<&Versioned>) -> Result<()> {
    let Some(at) = str_field(&live.doc, "settledAt") else {
        return Ok(());
    };
    let record = current.and_then(|answer| str_field(&answer.doc, "record"));
    Err(Error::AlreadySettled {
        id: live.id.clone(),
        at: at.into(),
        record: record.map(Into::into),
    })
}

/// The answer so far, unless it is a decision: then the ask can't be taken away from under it.
pub(super) fn refuse_answered(conn: &Connection, ask: &Versioned) -> Result<Option<Versioned>> {
    match read_answer(conn, &ask.id)? {
        Some(answer) if is_decision(&answer) => Err(Error::Answered {
            id: ask.id.clone(),
            answer: Box::new(answer),
        }),
        undecided => Ok(undecided),
    }
}

/// What an agent tells the owner beside an ask. With [`MAX_REMARK_CHARS`] it stays a line, not another ask.
pub(super) fn remark(what: &str, text: &str, limit: usize) -> Result<String> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > limit {
        return Err(Error::Invalid(format!("{what} is 1 to {limit} characters")));
    }
    Ok(text.into())
}

/// Withdraws an open ask that has no decision, and returns what the owner had said with "later".
fn take_back(
    tx: &Transaction,
    now: &str,
    actor: Actor,
    live: Versioned,
    version: i64,
    reason: &str,
) -> Result<Exchange> {
    check_open(&live)?;
    let answer = refuse_answered(tx, &live)?;
    check_version(&live, version)?;
    let patch = json!({ "status": "withdrawn", "withdrawnAt": now, "withdrawReason": reason });
    let ask = change(tx, live, patch)?;
    let payload = json!({ "version": ask.version });
    log(tx, now, actor, "ask.withdrawn", &ask, payload)?;
    Ok(Exchange { ask, answer })
}

pub(super) fn change(tx: &Transaction, mut ask: Versioned, patch: Value) -> Result<Versioned> {
    merge(&mut ask.doc, patch);
    ask.version = write_ask(tx, &ask.id, &ask.doc, ask.version)?;
    Ok(ask)
}

/// The version stays: it counts what the owner said, and that hasn't changed.
fn mark_answer(tx: &Transaction, answer: &Versioned) -> Result<()> {
    tx.execute(
        "update answers set doc = ?2 where id = ?1",
        params![answer.id, answer.doc.to_string()],
    )?;
    Ok(())
}

pub(super) fn log(
    tx: &Transaction,
    at: &str,
    actor: Actor,
    kind: &str,
    ask: &Versioned,
    payload: Value,
) -> Result<()> {
    append(tx, at, actor, kind, Some(ask), payload).map(drop)
}
