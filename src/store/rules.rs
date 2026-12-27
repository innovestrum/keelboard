//! The owner's rule for a project (ADR-0028): what they want to be asked about, in their own words. Every session of
//! the project gets it as an instruction, so an agent can only propose one. It counts by the owner's yes on the board's
//! page, as a template does, see [`super::proposals`], and for as long as that yes stands.

use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde_json::{json, Map, Value};

use super::proposals::{pending_of, Wanted, NO, YES};
use super::templates::set_of;
use super::{append, drafts, is_used, Store};
use crate::asker::Asker;
use crate::error::{Error, Result};
use crate::language::Language;
use crate::model::{short_id, Actor, Pushed, Role};

/// Every session of the project pays for it.
pub const MAX_RULE_CHARS: usize = 500;

impl Store {
    /// The rule of `role`'s project. Empty if there was one, or a proposal, and none counts now; `None` if nobody ever
    /// spoke of one.
    pub fn rule(&self, role: &Role) -> Result<Option<String>> {
        current(&self.conn, set_of(role))
    }

    /// Asks the owner whether `words` are to be the rule of `by`'s project, or with none in them, whether it is to have
    /// no rule. `None` if it is so already. The same again gives the same ask, and other words take the place of those
    /// that the owner hasn't answered.
    pub fn propose_rule(
        &mut self,
        by: impl Into<Asker>,
        words: &str,
        language: Language,
    ) -> Result<Option<Pushed>> {
        let by = by.into();
        let words = checked(words)?;
        let project = set_of(&by.role);
        let now = self.now();
        let tx = self.conn.transaction()?;
        let sql = "select ask from rules r join asks a on a.id = r.ask
                   where project = ?1 and status = 'open' order by a.rowid desc";
        let older = pending_of(&tx, &by, sql, &[&project])?;
        if let Some(older) = &older {
            if proposed(&tx, &older.id)?.as_deref() == Some(&*words) {
                return drafts::pushed(&tx, older.clone()).map(Some);
            }
        }
        let before = current(&tx, project)?.unwrap_or_default();
        if before == words {
            drop(tx);
            // Or a yes to it would still bring what nobody wants any more.
            if let Some(older) = older {
                let all = language.words();
                let why = all.get("rule.asItIs").and_then(Value::as_str);
                let why = why.unwrap_or_default();
                self.withdraw(by, short_id(&older.id), older.version, why)?;
            }
            return Ok(None);
        }
        let wanted = Wanted {
            by: &by,
            id: fresh_id(&tx, &by)?,
            doc: in_words(&language.words(), &words, &before),
            older,
        };
        let ask = wanted.put(&tx, &now, &[])?;
        tx.execute(
            "insert into rules(ask, project, words) values(?1, ?2, ?3)",
            params![ask.id, project, words],
        )?;
        let ask = ask.tell(&tx, &now, &by)?;
        tx.commit()?;
        Ok(Some(ask))
    }
}

/// In one line, and only what the owner sees on the page: whatever else an agent has put in is dropped, before their
/// yes. What that has to catch is a text that a model reads and a person doesn't. Signs that show as something, if
/// only as a box, are the owner's to notice.
fn checked(words: &str) -> Result<String> {
    let seen: String = words
        .chars()
        .filter(|c| c.is_whitespace() || !is_unseen(*c))
        .collect();
    let words = seen.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.chars().count() > MAX_RULE_CHARS {
        return Err(Error::Invalid(format!(
            "the rule of a project is up to {MAX_RULE_CHARS} characters: every session reads it"
        )));
    }
    Ok(words)
}

/// Controls, and what Unicode calls "default ignorable": no width, a turn of the line, a variation of the sign before,
/// a filler, a tag. And the braille sign without a dot.
fn is_unseen(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
            | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
            | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}'
            | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

fn current(conn: &Connection, project: &str) -> Result<Option<String>> {
    let sql = "select iif(taken is null, '', words) from rules where project = ?1
               order by taken desc nulls last limit 1";
    Ok(conn.query_row(sql, [project], |r| r.get(0)).optional()?)
}

/// The words that the ask `id` is about, if it is about a rule.
pub(super) fn proposed(conn: &Connection, id: &str) -> Result<Option<String>> {
    let sql = "select words from rules where ask = ?1";
    Ok(conn.query_row(sql, [id], |r| r.get(0)).optional()?)
}

fn fresh_id(conn: &Connection, by: &Asker) -> Result<String> {
    let mut n = 1;
    loop {
        let id = by.role.full_id(&format!("rule-{n}"))?;
        if !is_used(conn, &id)? {
            return Ok(id);
        }
        n += 1;
    }
}

/// What the ask says is the board's, so no agent can have "yes" stand for something else.
fn in_words(all: &Map<String, Value>, words: &str, before: &str) -> Value {
    let say = |what: &str| {
        let text = all.get(&format!("rule.{what}"));
        text.and_then(Value::as_str).unwrap_or_default().to_owned()
    };
    // The last word is the owner's or an agent's, so nothing in it is taken for a gap.
    let quoted = |what: &str, words: &str| say(what).replacen("{words}", words, 1);
    let (kind, first) = match words {
        "" => ("out", None),
        words => ("new", Some(quoted("words", words))),
    };
    let until_now = match before {
        "" => say("none"),
        before => quoted("before", before),
    };
    let context: Vec<_> = first.into_iter().chain([until_now]).collect();
    json!({
        "title": say("title"),
        "question": say(&format!("{kind}.question")),
        "context": context,
        "status": "open",
        "options": [
            { "key": YES, "label": say(&format!("{kind}.yes")), "detail": say(&format!("{kind}.then")) },
            { "key": NO, "label": say("no"), "detail": say("no.then") }
        ]
    })
}

/// Has the rule follow what the owner now says to the ask `id`, if that is about one. A yes that is taken back leaves
/// the one before it, and of two the later one counts.
pub(super) fn decide(tx: &Transaction, now: &str, id: &str, is_yes: bool) -> Result<()> {
    let sql = "select project, taken is not null from rules where ask = ?1";
    let found = tx.query_row(sql, [id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?))
    });
    let Some((project, is_taken)) = found.optional()?.filter(|(_, taken)| *taken != is_yes) else {
        return Ok(());
    };
    let taken = match is_taken {
        true => "null",
        false => "(select coalesce(max(taken), 0) + 1 from rules where project = ?2)",
    };
    let sql = format!("update rules set taken = {taken} where ask = ?1 and project = ?2");
    tx.execute(&sql, [id, &*project])?;
    let payload = json!({ "project": project });
    append(tx, now, Actor::Owner, "rule.set", None, payload).map(drop)
}

/// One stays while it counts, or can again: its ask can be answered anew, or so can that of every later yes.
pub(super) fn sweep(tx: &Transaction) -> Result<()> {
    tx.execute(
        "delete from rules where not exists(select 1 from asks where id = ask)
           and (taken is null or exists(
             select 1 from rules later where later.project = rules.project and later.taken > rules.taken
               and not exists(select 1 from asks where id = later.ask)))",
        [],
    )?;
    Ok(())
}

/// What an archive brings goes to agents too.
pub(super) fn check_kept(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare("select words from rules")?;
    for words in stmt.query_map([], |r| r.get::<_, String>(0))? {
        let words = words?;
        if checked(&words)? != words {
            return Err(Error::Invalid("a rule isn't as the board keeps one".into()));
        }
    }
    Ok(())
}
