//! Files that come with a push (ADR-0014). The ask and its files are one write: the rows go into the ask's
//! transaction, the bytes onto the volume just before it commits. Bytes that were staged are on the disk by
//! then and only move, so a push of many files doesn't hold everybody else up while each one is synced.

use std::collections::HashSet;
use std::io;
use std::path::Path;

use rusqlite::{params, Connection, Transaction};
use serde_json::Value;

use super::{fresh_id, make_room};
use crate::blobs::{self, BlobId, BlobMeta, Upload, Volume};
use crate::error::{Error, Result};

/// How an ask names a file that comes with it, before the number of its place in the push.
const UPLOAD: &str = "upload:";

/// A file on its way onto the board.
pub(super) struct NewFile<'a> {
    id: BlobId,
    content_type: &'static str,
    bytes: &'a [u8],
    staged: Option<&'a Path>,
}

impl<'a> NewFile<'a> {
    pub(super) fn new(id: BlobId, declared_type: &str, bytes: &'a [u8]) -> Self {
        NewFile {
            id,
            content_type: blobs::stored_type(declared_type),
            bytes,
            staged: None,
        }
    }

    pub(super) fn is(&self, id: BlobId) -> bool {
        self.id == id
    }

    pub(super) fn meta(&self, stored_at: &str) -> BlobMeta {
        BlobMeta {
            id: self.id,
            content_type: self.content_type.into(),
            size: self.size(),
            stored_at: stored_at.into(),
        }
    }

    fn put(&self, volume: &mut dyn Volume) -> io::Result<()> {
        match self.staged {
            // The bytes are still here: whatever is wrong with the staged file, they can be written again.
            Some(staged) => volume
                .take(self.id, staged)
                .or_else(|_| volume.write(self.id, self.bytes)),
            None => volume.write(self.id, self.bytes),
        }
    }

    fn size(&self) -> u64 {
        u64::try_from(self.bytes.len()).unwrap_or(u64::MAX)
    }
}

/// Gives each of `uploads` an id and puts its URL wherever `doc` names it. Nothing is stored yet. Refused
/// if `doc` names one that didn't come, or doesn't name one that did: nobody could ever open that.
pub(super) fn take_in<'a>(
    conn: &Connection,
    id: &str,
    doc: &mut Value,
    uploads: &'a [Upload],
) -> Result<Vec<NewFile<'a>>> {
    // Then nothing in `project` means a file that comes along: it is the project's own.
    if uploads.is_empty() {
        return Ok(Vec::new());
    }
    let mut new = Vec::new();
    for file in uploads {
        let blob = fresh_id(conn)?;
        new.push(NewFile {
            staged: file.staged(),
            ..NewFile::new(blob, &file.declared_type, &file.bytes)
        });
    }
    let mut unnamed: HashSet<usize> = (0..new.len()).collect();
    for (field, value) in places(doc) {
        let Some(n) = value.as_str().and_then(|s| s.strip_prefix(UPLOAD)) else {
            continue;
        };
        if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let n = n.parse().ok().filter(|n| *n < new.len());
        let n = n.ok_or(Error::UnknownFile {
            id: id.into(),
            field,
        })?;
        unnamed.remove(&n);
        *value = new[n].id.url().into();
    }
    match unnamed.into_iter().min() {
        Some(n) => Err(Error::Invalid(format!(
            "{UPLOAD}{n} came with ask {id}, but neither /files nor /project names it"
        ))),
        None => Ok(new),
    }
}

/// Where an ask can name a file, each with its field as [`Error::UnknownFile`] says it: the `url` of an
/// entry in `files`, and any value in `project`.
fn places(doc: &mut Value) -> Vec<(String, &mut Value)> {
    let mut found = Vec::new();
    for (name, value) in doc.as_object_mut().into_iter().flatten() {
        match name.as_str() {
            "files" => {
                let files = value.as_array_mut().into_iter().flatten().enumerate();
                found.extend(files.filter_map(|(i, file)| {
                    Some((format!("/files/{i}/url"), file.get_mut("url")?))
                }));
            }
            "project" => values_in(value, &mut |value| {
                found.push(("/project".into(), value));
            }),
            _ => {}
        }
    }
    found
}

fn values_in<'a>(value: &'a mut Value, look: &mut impl FnMut(&'a mut Value)) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(|v| values_in(v, look)),
        Value::Object(fields) => fields.values_mut().for_each(|v| values_in(v, look)),
        _ => look(value),
    }
}

/// Stores the rows of `new`, evicts what has to make room for them, writes their bytes and commits. If any
/// of it fails, nothing of `tx` and no file is left, and nothing is evicted.
pub(super) fn commit_with(
    tx: Transaction,
    volume: &mut dyn Volume,
    quota: u64,
    now: &str,
    new: &[NewFile],
) -> Result<()> {
    if new.is_empty() {
        return Ok(tx.commit()?);
    }
    let victims = make_room(&tx, new.iter().map(NewFile::size).sum(), quota)?;
    for victim in &victims {
        tx.execute("delete from blobs where id = ?1", [victim.to_string()])?;
    }
    for file in new {
        tx.execute(
            "insert into blobs(id, content_type, size, stored_at) values(?1, ?2, ?3, ?4)",
            params![
                file.id.to_string(),
                file.content_type,
                i64::try_from(file.size()).unwrap_or(i64::MAX),
                now
            ],
        )?;
    }
    let written = new.iter().try_for_each(|file| file.put(volume));
    let done = written.map_err(Error::from).and_then(|()| Ok(tx.commit()?));
    match done {
        Ok(()) => delete(volume, victims),
        Err(_) => delete(volume, new.iter().map(|f| f.id)),
    }
    done
}

/// The bytes of blobs without a row. A file left behind can't be loaded, and the next open removes it.
pub(super) fn delete(volume: &mut dyn Volume, ids: impl IntoIterator<Item = BlobId>) {
    for id in ids {
        let _ = volume.remove(id);
    }
}

/// Equal as JSON, where two files are equal if their bytes and type are: a push that is repeated sends its
/// files again. Those of `a` may be among `new`, those of `b` are on the board. Each pair is read once,
/// however often the docs name it.
pub(super) fn same_content(
    conn: &Connection,
    volume: &dyn Volume,
    new: &[NewFile],
    a: &Value,
    b: &Value,
) -> Result<bool> {
    let mut files = HashSet::new();
    if !blobs::same_but_files(a, b, &mut files) {
        return Ok(false);
    }
    for (a, b) in files {
        let same = match new.iter().find(|file| file.is(a)) {
            Some(file) => is_stored_as(conn, volume, file, b)?,
            None => same_blob(conn, volume, a, b)?,
        };
        if !same {
            return Ok(false);
        }
    }
    Ok(true)
}

fn is_stored_as(
    conn: &Connection,
    volume: &dyn Volume,
    file: &NewFile,
    id: BlobId,
) -> Result<bool> {
    let twins: bool = conn.query_row(
        "select exists(select 1 from blobs where id = ?1 and size = ?2 and content_type = ?3)",
        params![
            id.to_string(),
            i64::try_from(file.size()).unwrap_or(i64::MAX),
            file.content_type
        ],
        |r| r.get(0),
    )?;
    Ok(twins && volume.read(id)?.is_some_and(|bytes| bytes == file.bytes))
}

/// Two blobs a browser couldn't tell apart; one that isn't stored is like no other.
fn same_blob(conn: &Connection, volume: &dyn Volume, a: BlobId, b: BlobId) -> Result<bool> {
    let twins: bool = conn.query_row(
        "select exists(select 1 from blobs a, blobs b
         where a.id = ?1 and b.id = ?2 and a.size = b.size and a.content_type = b.content_type)",
        [a.to_string(), b.to_string()],
        |r| r.get(0),
    )?;
    if !twins {
        return Ok(false);
    }
    let bytes = volume.read(a)?;
    Ok(bytes.is_some() && bytes == volume.read(b)?)
}
