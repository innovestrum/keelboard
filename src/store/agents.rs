//! What a role may read, and which files its asks may name (ADR-0014).

use std::collections::HashSet;

use rusqlite::Connection;
use serde_json::Value;

use super::files::NewFile;
use super::whose::{known, own_ask};
use super::{live_ask, read_answer, read_ask, str_field, Store};
use crate::asker::Asker;
use crate::blobs::{self, Blob, BlobId};
use crate::error::{Error, Result};
use crate::model::{Exchange, Versioned};

impl Store {
    /// One ask whole: `by`'s own in any state, or another role's of its project while it is a draft.
    pub fn readable(&self, by: impl Into<Asker>, id: &str) -> Result<Exchange> {
        let by = by.into();
        let ask = live_ask(&self.conn, &by.role.full_id(id)?)?;
        if ask.is_draft() {
            return Ok(Exchange { ask, answer: None });
        }
        let ask = own_ask(&self.conn, &by, id)?;
        let answer = read_answer(&self.conn, &ask.id)?;
        Ok(Exchange { ask, answer })
    }

    /// A file of the ask `id`, which `by` has to be allowed to read whole. `None` if that ask doesn't name
    /// it, whoever else does, or if it is gone.
    pub fn readable_file(
        &self,
        by: impl Into<Asker>,
        id: &str,
        file: BlobId,
    ) -> Result<Option<Blob>> {
        let mut named = HashSet::new();
        blobs::refs_in_ask(&self.readable(by, id)?.ask.doc, &mut named);
        if !named.contains(&file) {
            return Ok(None);
        }
        self.blob(file)
    }

    /// The ask under `id`, if there is one; refused if it is another role's.
    pub(crate) fn own(&self, by: &Asker, id: &str) -> Result<Option<Versioned>> {
        match read_ask(&self.conn, &by.role.full_id(id)?)? {
            Some(_) => own_ask(&self.conn, by, id).map(Some),
            None => Ok(None),
        }
    }

    /// The `refs.topic` of every open ask in its project that `by` isn't told of (ADR-0008: the same text is the
    /// same thing).
    pub(crate) fn topics_of_others(&self, by: &Asker) -> Result<HashSet<String>> {
        let mut topics = HashSet::new();
        for ask in known(&self.conn)? {
            let is_beside = ask.status == "open" && by.role.project() == ask.whose.role.project();
            if is_beside && !by.sees(&ask.whose) {
                let ask = live_ask(&self.conn, &ask.id)?;
                topics.extend(str_field(&ask.doc["refs"], "topic").map(Into::into));
            }
        }
        Ok(topics)
    }
}

/// Every file `doc` names is among the `new` ones or on the board, and not only in asks of others than `by`: a
/// role would show another one's file as its own, and keep it from rotation.
pub(super) fn check_files(
    conn: &Connection,
    by: &Asker,
    id: &str,
    doc: &Value,
    new: &[NewFile],
) -> Result<()> {
    let mut named = files_by_field(doc);
    named.retain(|(_, file)| !new.iter().any(|new| new.is(*file)));
    if named.is_empty() {
        return Ok(());
    }
    let (mut own, mut others) = (HashSet::new(), HashSet::new());
    for ask in known(conn)? {
        let files = match by.owns(&ask.whose) {
            true => &mut own,
            false => &mut others,
        };
        blobs::refs_in_ask(&live_ask(conn, &ask.id)?.doc, files);
    }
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
