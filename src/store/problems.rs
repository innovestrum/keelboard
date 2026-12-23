//! What went wrong in the templates of asks (ADR-0017): the owner's page tells it, and the ask's role finds
//! it in its inbox.

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::json;

use super::ending::log;
use super::{pushed_version, shown_ask, str_field, Store};
use crate::error::{Error, Result};
use crate::model::{Actor, Problem, Problems};

/// Of one version of an ask. A template that fails in a loop says the same again and again.
const MAX_SEEN: usize = 5;
const MAX_WHAT_CHARS: usize = 300;

impl Store {
    /// The problems of the ask as it stands; `None` without any.
    pub fn problems(&self, id: &str) -> Result<Option<Problems>> {
        read(&self.conn, id)
    }

    /// Keeps `problem` for the ask created at `created` in the version the page showed, `ask_version`. It
    /// wakes the ask's role. Changes nothing if that was said before, if there are [`MAX_SEEN`] already, or
    /// if the ask is another one by now, has ended or has no template: then it helps nobody.
    pub fn note_problem(
        &mut self,
        id: &str,
        created: &str,
        ask_version: i64,
        mut problem: Problem,
    ) -> Result<()> {
        // Some of a message is worth more than none, and nobody takes it for an answer.
        if let Some((end, _)) = problem.what.char_indices().nth(MAX_WHAT_CHARS) {
            problem.what.truncate(end);
        }
        if problem.what.trim().is_empty() {
            return Err(Error::Invalid("a problem says what went wrong".into()));
        }
        let now = self.now();
        let tx = self.conn.transaction()?;
        let ask = shown_ask(&tx, id)?;
        let version = pushed_version(&tx, &ask)?;
        let is_live = str_field(&ask.doc, "status") == Some("open")
            && str_field(&ask.doc, "createdAt") == Some(created)
            && (version..=ask.version).contains(&ask_version)
            && ask.doc.get("template").is_some();
        let mut seen = read(&tx, id)?.map_or(Vec::new(), |known| known.seen);
        let is_known = seen.iter().any(|known| known.what == problem.what);
        if !is_live || is_known || seen.len() >= MAX_SEEN {
            return Ok(());
        }
        seen.push(problem);
        tx.execute(
            "insert into problems(id, version, seen) values(?1, ?2, ?3)
             on conflict(id) do update set version = ?2, seen = ?3",
            params![id, version, json!(seen).to_string()],
        )?;
        // Without its text: the log is never cut.
        let payload = json!({ "version": version });
        log(&tx, &now, Actor::Owner, "ask.problem", &ask, payload)?;
        tx.commit()?;
        Ok(())
    }
}

fn read(conn: &Connection, id: &str) -> Result<Option<Problems>> {
    let sql = "select version, seen from problems where id = ?1";
    let row = conn.query_row(sql, [id], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)));
    let Some((ask_version, seen)) = row.optional()? else {
        return Ok(None);
    };
    let seen = serde_json::from_str(&seen)?;
    Ok(Some(Problems { ask_version, seen }))
}

/// A new version of the ask starts without any, and one that leaves the board takes them along.
pub(super) fn forget(conn: &Connection, id: &str) -> Result<()> {
    conn.execute("delete from problems where id = ?1", [id])?;
    Ok(())
}
