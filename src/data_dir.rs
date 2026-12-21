//! Who may use a data dir: a server for its life, or one import while nothing else does.

use std::fs;
use std::io;
use std::path::Path;

use crate::config::DB_FILE;

/// Where an import builds the board before renaming it into place. While it exists without a
/// database beside it, the import did not finish.
pub(crate) const STAGING_DIR: &str = ".import";

pub(crate) fn import_unfinished(dir: &Path) -> bool {
    dir.join(STAGING_DIR).exists() && !dir.join(DB_FILE).exists()
}

/// An advisory lock on the directory itself (`flock`), released when dropped or when the process
/// dies. The directory rather than a file in it: nothing to leave behind, and emptying the
/// directory under a server doesn't free it. Servers share it, so two of them aren't refused here.
/// Off Unix a directory can't be locked and this holds nothing.
pub(crate) struct DirLock {
    #[cfg(unix)]
    _dir: fs::File,
}

impl DirLock {
    /// A server's claim; `None` while an import runs.
    pub(crate) fn shared(dir: &Path) -> io::Result<Option<Self>> {
        Self::take(dir, fs::File::try_lock_shared)
    }

    /// An import's claim; `None` while a server or another import holds the directory.
    pub(crate) fn exclusive(dir: &Path) -> io::Result<Option<Self>> {
        Self::take(dir, fs::File::try_lock)
    }

    #[cfg(unix)]
    fn take(
        dir: &Path,
        lock: fn(&fs::File) -> Result<(), fs::TryLockError>,
    ) -> io::Result<Option<Self>> {
        let file = fs::File::open(dir)?;
        match lock(&file) {
            Ok(()) => Ok(Some(DirLock { _dir: file })),
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(fs::TryLockError::Error(e)) => Err(e),
        }
    }

    #[cfg(not(unix))]
    fn take(
        _dir: &Path,
        _lock: fn(&fs::File) -> Result<(), fs::TryLockError>,
    ) -> io::Result<Option<Self>> {
        Ok(Some(DirLock {}))
    }
}

/// Makes the renames in `dir` survive a power loss.
#[cfg(unix)]
pub(crate) fn sync(dir: &Path) -> io::Result<()> {
    fs::File::open(dir)?.sync_all()
}

#[cfg(not(unix))]
pub(crate) fn sync(_dir: &Path) -> io::Result<()> {
    Ok(())
}
