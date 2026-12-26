//! What a role may read, and which files its asks may name (ADR-0014).

use std::collections::HashSet;

use rusqlite::{params, Connection};
use serde_json::Value;

use super::ending::own_ask;
use super::files::NewFile;
use super::{live_ask, read_answer, read_ask, refs_of, Store};
use crate::blobs::{self, Blob, BlobId};
use crate::error::{Error, Result};
use crate::model::{Actor, Exchange, Role, Versioned};

impl Store {
    /// One ask whole: `role`'s own in any state, or another role's of its project while it is a draft.
    pub fn readable(&self, role: &Role, id: &str) -> Result<Exchange> {
        let ask = live_ask(&self.conn, &role.full_id(id)?)?;
        if ask.is_draft() {
            return Ok(Exchange { ask, answer: None });
        }
        let ask = own_ask(&self.conn, role, id)?;
        let answer = read_answer(&self.conn, &ask.id)?;
        Ok(Exchange { ask, answer })
    }

    /// A file of the ask `id`, which `role` has to be allowed to read whole. `None` if that ask doesn't name
    /// it, whoever else does, or if it is gone.
    pub fn readable_file(&self, role: &Role, id: &str, file: BlobId) -> Result<Option<Blob>> {
        let mut named = HashSet::new();
        blobs::refs_in_ask(&self.readable(role, id)?.ask.doc, &mut named);
        if !named.contains(&file) {
            return Ok(None);
        }
        self.blob(file)
    }

    /// The ask under `id`, if there is one; refused if it is another role's.
    pub(crate) fn own(&self, role: &Role, id: &str) -> Result<Option<Versioned>> {
        match read_ask(&self.conn, &role.full_id(id)?)? {
            Some(_) => own_ask(&self.conn, role, id).map(Some),
            None => Ok(None),
        }
    }

    /// The `seq` of the last thing the owner did to one of `role`'s asks: it moves whenever
    /// [`Store::unsettled`] gains something, and never for another role. Deleting an ask that has ended
    /// doesn't count: it would wake every agent that waits, with nothing for it to do.
    pub fn owner_cursor(&self, role: &Role) -> Result<i64> {
        let sql = "select coalesce((select seq from events
                                    where role = ?1 and actor = ?2 and kind <> 'ask.deleted'
                                    order by seq desc limit 1), 0)";
        let asked = params![role.key(), Actor::Owner.key()];
        Ok(self.conn.query_row(sql, asked, |r| r.get(0))?)
    }

    /// The `refs.topic` of every open ask of another role in its project (ADR-0008: the same text is the same
    /// thing).
    pub(crate) fn topics_of_others(&self, role: &Role) -> Result<HashSet<String>> {
        let sql = "select distinct doc ->> '$.refs.topic' from asks
                   where role <> ?1 and status = 'open' and doc ->> '$.refs.topic' is not null
                     and substr(id, 1, instr(id, ':')) = ?2";
        let mut stmt = self.conn.prepare(sql)?;
        let topics = stmt.query_map([role.key(), role.prefix()], |r| r.get(0))?;
        Ok(topics.collect::<rusqlite::Result<_>>()?)
    }
}

/// Every file `doc` names is among the `new` ones or on the board, and not only in asks of other roles: a
/// role would show another one's file as its own, and keep it from rotation.
pub(super) fn check_files(
    conn: &Connection,
    role: &Role,
    id: &str,
    doc: &Value,
    new: &[NewFile],
) -> Result<()> {
    let mut named = files_by_field(doc);
    named.retain(|(_, file)| !new.iter().any(|new| new.is(*file)));
    if named.is_empty() {
        return Ok(());
    }
    let own = refs_of(conn, "select doc from asks where role = ?1", [role.key()])?;
    let others = refs_of(conn, "select doc from asks where role <> ?1", [role.key()])?;
    let mut stored = conn.prepare("select 1 from blobs where id = ?1")?;
    for (field, file) in named {
        let foreign = others.contains(&file) && !own.contains(&file);
        if foreign || !stored.exists([file.to_string()])? {
            return Err(Error::UnknownFile {
                id: id.into(),
                field,
            });
        }
    }
    Ok(())
}

/// The files `doc` names, each with the place to look for it. Inside a field of free form, such as
/// `data`, that is the field: a path through it could be of any length.
fn files_by_field(doc: &Value) -> Vec<(String, BlobId)> {
    let mut found = Vec::new();
    let mut look = |field: String, value: &Value| {
        let mut files = HashSet::new();
        blobs::refs_in(value, &mut files);
        found.extend(files.into_iter().map(|file| (field.clone(), file)));
    };
    for (name, value) in doc.as_object().into_iter().flatten() {
        match value.as_array().filter(|_| name == "files") {
            Some(files) => {
                for (i, file) in files.iter().enumerate() {
                    look(format!("/files/{i}/url"), file);
                }
            }
            None => look(format!("/{name}"), value),
        }
    }
    found
}
