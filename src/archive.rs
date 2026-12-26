//! A whole board in one file: what `keelboard export` writes and `keelboard import` restores.
//!
//! The file is a SQLite database (ADR-0006): the live one's snapshot, blob rows included, plus
//! [`BYTES_TABLE`] with each blob's bytes. Asks, answers and events travel as the store wrote them.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use thiserror::Error;

use crate::blobs::BlobMeta;
use crate::store::SCHEMA_VERSION;

mod export;
mod import;

pub(crate) use export::{copy_database, export_backup, listed_blobs, open};
pub use export::{export, Exported};
pub use import::import;
pub(crate) use import::{check, peek, LastEvent};

/// SQLite's `application_id`, "KBA1": a keelboard archive, layout 1. A new layout takes a new id;
/// the board's own schema version is `user_version`, as in the live database.
const APPLICATION_ID: i32 = i32::from_be_bytes(*b"KBA1");

const BYTES_TABLE: &str = "create table blob_bytes(id text primary key, bytes blob not null);";

/// Why an export or import was refused or failed.
#[derive(Debug, Error)]
pub enum ArchiveError {
    #[error("no board in {0}")]
    NoBoard(PathBuf),
    #[error("{0} exists: an export never overwrites a file")]
    Exists(PathBuf),
    #[error("open asks or drafts kept losing the blobs they name during the export: try again")]
    Unsettled,
    #[error("{0} is in use by a running server, a command for keys or another import")]
    InUse(PathBuf),
    #[error("{path} is not empty (it holds {found}): import into an empty data dir")]
    NotEmpty { path: PathBuf, found: String },
    #[error("{0} is not a keelboard archive")]
    NotAnArchive(PathBuf),
    #[error("the {what} has schema {found}, this build knows up to {SCHEMA_VERSION}: use a newer keelboard")]
    NewerSchema { what: &'static str, found: i64 },
    #[error("the archive is damaged: {0}")]
    Damaged(String),
    /// Restoring only some blobs would lose attachments silently.
    #[error("the archive holds {size} bytes of blobs, the quota is {quota}: raise KEELBOARD_BLOB_QUOTA_MIB")]
    BlobQuota { size: u64, quota: u64 },
    #[error("{path}: {source}")]
    File { path: PathBuf, source: io::Error },
    /// The export or import itself is complete.
    #[error("{path} is written, but a power loss could still undo it, syncing failed: {source}")]
    NotSynced { path: PathBuf, source: io::Error },
    /// [`crate::Error::DiskFull`] among them.
    #[error(transparent)]
    Store(#[from] crate::Error),
}

impl From<rusqlite::Error> for ArchiveError {
    fn from(e: rusqlite::Error) -> Self {
        ArchiveError::Store(e.into())
    }
}

impl From<io::Error> for ArchiveError {
    fn from(e: io::Error) -> Self {
        ArchiveError::Store(e.into())
    }
}

impl ArchiveError {
    fn not_synced(path: &Path) -> impl FnOnce(io::Error) -> Self + '_ {
        |source| ArchiveError::NotSynced {
            path: path.to_owned(),
            source,
        }
    }
}

pub type Result<T> = std::result::Result<T, ArchiveError>;

/// What an archive or a restored board holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub asks: i64,
    pub answers: i64,
    pub events: i64,
    /// The last event's `seq`, where agents' cursors go on from.
    pub cursor: i64,
    pub blobs: usize,
    pub blob_bytes: u64,
}

impl Summary {
    fn of(conn: &Connection, blobs: &[BlobMeta]) -> rusqlite::Result<Self> {
        conn.query_row(
            "select (select count(*) from asks), (select count(*) from answers),
                    count(*), coalesce(max(seq), 0) from events",
            [],
            |r| {
                Ok(Summary {
                    asks: r.get(0)?,
                    answers: r.get(1)?,
                    events: r.get(2)?,
                    cursor: r.get(3)?,
                    blobs: blobs.len(),
                    blob_bytes: blobs.iter().map(|b| b.size).sum(),
                })
            },
        )
    }
}

impl fmt::Display for Summary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "asks: {}, answers: {}, events: {} (cursor {}), blobs: {} ({} bytes)",
            self.asks, self.answers, self.events, self.cursor, self.blobs, self.blob_bytes
        )
    }
}
