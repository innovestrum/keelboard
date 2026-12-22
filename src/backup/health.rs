//! What the owner's page is told about the backups (ADR-0013): fixed words and one time, no path and no
//! system error.

use std::io;

use serde::Serialize;

use super::BackupError;
use crate::archive::ArchiveError;
use crate::error::Error;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Health {
    pub state: State,
    pub last_good: LastGood,
    /// Only when they have stopped.
    #[serde(flatten)]
    pub trouble: Option<Trouble>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    /// No round since the start has settled it.
    #[default]
    Unknown,
    Working,
    Stopped,
}

/// When the newest backup that can be restored was made.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LastGood {
    /// Their folder can't be read, or a wrong clock wrote the time.
    #[default]
    Unknown,
    None,
    At(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trouble {
    pub why: Why,
    /// The newest one can't be restored.
    pub newest_damaged: bool,
    /// They go to the board's own disk, not to a folder the owner chose.
    pub own_disk: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    Missing,
    NotWritable,
    Full,
    /// One has been running for too long.
    Stuck,
    /// Anything else: the log has the cause.
    Failed,
}

impl Why {
    pub(super) fn of(failure: &BackupError) -> Self {
        match failure {
            BackupError::NoTarget(_) => Why::Missing,
            BackupError::Target { source, .. }
            | BackupError::Archive(ArchiveError::File { source, .. }) => Why::of_target(source),
            BackupError::Archive(ArchiveError::Store(Error::DiskFull(_))) => Why::Full,
            _ => Why::Failed,
        }
    }

    fn of_target(failure: &io::Error) -> Self {
        match failure.kind() {
            io::ErrorKind::NotFound => Why::Missing,
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => Why::NotWritable,
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Why::Full,
            _ => Why::Failed,
        }
    }

    /// Only a person can put it right, so the owner hears of it before a backup is late.
    pub(super) fn needs_the_owner(self) -> bool {
        self != Why::Failed
    }
}
