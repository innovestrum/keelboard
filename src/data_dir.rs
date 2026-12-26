//! Who may use a data dir: a server for its life, a command for keys while it runs, or one import
//! while nothing else does.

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

/// Whether a board, or a command that changes its keys, uses `dir` now. Asking holds it for a moment.
pub(crate) fn is_held(dir: &Path) -> io::Result<bool> {
    match DirLock::exclusive(dir) {
        Ok(free) => Ok(free.is_none()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

type TryLock = fn(&fs::File) -> Result<(), fs::TryLockError>;

/// An advisory lock on the directory itself (`flock`), released when dropped or when the process
/// dies. The directory rather than a file in it: nothing to leave behind, and emptying the
/// directory under a server doesn't free it. Servers and commands for keys share it, so two servers
/// aren't refused here.
/// Off Unix a directory can't be locked and this holds nothing.
pub(crate) struct DirLock {
    #[cfg(unix)]
    dir: fs::File,
}

impl DirLock {
    /// A server's or a key command's claim; `None` while an import runs. Any other failure to lock
    /// leaves it running without one: on a filesystem that can't lock, an import's claim fails too.
    pub(crate) fn shared(dir: &Path) -> io::Result<Option<Self>> {
        Self::shared_by(dir, fs::File::try_lock_shared)
    }

    fn shared_by(dir: &Path, lock: TryLock) -> io::Result<Option<Self>> {
        let unlocked = Self::open(dir)?;
        Self::take(dir, lock).or_else(|e| {
            eprintln!("keelboard: {} can't be locked: {e}", dir.display());
            Ok(Some(unlocked))
        })
    }

    /// An import's claim; `None` while a server, a command for keys or another import holds the directory.
    pub(crate) fn exclusive(dir: &Path) -> io::Result<Option<Self>> {
        Self::take(dir, fs::File::try_lock)
    }

    #[cfg(unix)]
    fn open(dir: &Path) -> io::Result<Self> {
        let dir = fs::File::open(dir)?;
        Ok(DirLock { dir })
    }

    #[cfg(not(unix))]
    fn open(_dir: &Path) -> io::Result<Self> {
        Ok(DirLock {})
    }

    #[cfg(unix)]
    fn take(dir: &Path, lock: TryLock) -> io::Result<Option<Self>> {
        let claim = Self::open(dir)?;
        match lock(&claim.dir) {
            Ok(()) => Ok(Some(claim)),
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(fs::TryLockError::Error(e)) => Err(e),
        }
    }

    #[cfg(not(unix))]
    fn take(dir: &Path, _lock: TryLock) -> io::Result<Option<Self>> {
        Self::open(dir).map(Some)
    }
}

/// Closing the descriptor isn't enough: a child forked meanwhile has a copy until its `exec`, and
/// the lock lasts as long as any copy.
#[cfg(unix)]
impl Drop for DirLock {
    fn drop(&mut self) {
        // Nothing to do about a failure: the close that follows is the fallback.
        let _ = self.dir.unlock();
    }
}

/// Makes the renames in `dir` survive a power loss, where the filesystem can sync a directory.
#[cfg(unix)]
pub(crate) fn sync(dir: &Path) -> io::Result<()> {
    match fs::File::open(dir)?.sync_all() {
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::InvalidInput | io::ErrorKind::Unsupported
            ) =>
        {
            Ok(())
        }
        synced => synced,
    }
}

#[cfg(not(unix))]
pub(crate) fn sync(_dir: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn where_locks_fail_a_server_runs_without_one_and_an_import_does_not() {
        let dir = std::env::temp_dir();
        let fails: TryLock = |_| Err(fs::TryLockError::Error(io::ErrorKind::Unsupported.into()));
        assert!(DirLock::shared_by(&dir, fails).unwrap().is_some());
        assert!(DirLock::take(&dir, fails).is_err());
        let held: TryLock = |_| Err(fs::TryLockError::WouldBlock);
        assert!(DirLock::shared_by(&dir, held).unwrap().is_none());
    }

    #[test]
    fn a_dropped_lock_is_free_even_while_a_copy_is_open_and_frees_no_other() {
        let dir = std::env::temp_dir().join(format!("keelboard-lock-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (one, other) = (
            DirLock::shared(&dir).unwrap().unwrap(),
            DirLock::shared(&dir).unwrap().unwrap(),
        );
        let _copy = one.dir.try_clone().unwrap();
        drop(one);
        assert!(DirLock::exclusive(&dir).unwrap().is_none());
        drop(other);
        assert!(DirLock::exclusive(&dir).unwrap().is_some());
        fs::remove_dir(&dir).unwrap();
    }
}
