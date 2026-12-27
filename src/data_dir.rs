//! Who may use a data dir: a server for its life, a command for keys while it runs, or one import
//! while nothing else does.

use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process;
use std::thread;
use std::time::Duration;

use crate::config::DB_FILE;

/// Where an import builds the board before renaming it into place. While it exists without a
/// database beside it, the import did not finish.
pub(crate) const STAGING_DIR: &str = ".import";

pub(crate) fn import_unfinished(dir: &Path) -> bool {
    dir.join(STAGING_DIR).exists() && !dir.join(DB_FILE).exists()
}

type TryLock = fn(&fs::File) -> Result<(), fs::TryLockError>;

/// An advisory lock on the directory itself (`flock`), released when dropped or when the process
/// dies. The directory rather than a file in it: nothing to leave behind, and emptying the
/// directory under a server doesn't free it. Servers and commands for keys share it; two servers are kept
/// apart by [`BoardLock`].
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

    /// For a process that is to hold it too, as one of its outputs. If this one is killed, the lock lasts until
    /// that one has ended; dropping it here frees it at once.
    #[cfg(unix)]
    pub(crate) fn also_for(&self) -> io::Result<process::Stdio> {
        self.dir.try_clone().map(process::Stdio::from)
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

/// Beside the database.
pub(crate) const BOARD_FILE: &str = "board.pid";
/// For somebody who looks at it in the same moment.
const TAKE_AGAIN: Duration = Duration::from_millis(10);
const TAKES: usize = 25;

/// A board's claim to be the only one on its data: a file that it keeps locked from its start to its end. What
/// is in there without the lock is left over, and the process number could be another program's by now.
/// On a filesystem that can't lock there is no such claim, as with [`DirLock`].
pub(crate) struct BoardLock(fs::File);

/// The board on a data dir, as others see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Seen {
    Nobody,
    /// Its door isn't open yet.
    Starting,
    Open {
        pid: u32,
        port: u16,
    },
}

impl BoardLock {
    /// None if another board has it.
    pub(crate) fn take(dir: &Path) -> io::Result<Option<Self>> {
        let mut options = fs::File::options();
        let options = options.read(true).write(true).create(true).truncate(false);
        let file = options.open(dir.join(BOARD_FILE))?;
        for _ in 0..TAKES {
            match file.try_lock() {
                Err(fs::TryLockError::WouldBlock) => thread::sleep(TAKE_AGAIN),
                Ok(()) | Err(fs::TryLockError::Error(_)) => {
                    file.set_len(0)?;
                    return Ok(Some(BoardLock(file)));
                }
            }
        }
        Ok(None)
    }

    /// Its home door is open at `port`.
    pub(crate) fn is_open(&mut self, port: u16) -> io::Result<()> {
        write!(self.0, "{} {port}", process::id())
    }

    /// An error where the filesystem can't lock.
    pub(crate) fn look(dir: &Path) -> io::Result<Seen> {
        let mut file = match fs::File::open(dir.join(BOARD_FILE)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Seen::Nobody),
            file => file?,
        };
        // Shared: those who look don't get in each other's way.
        match file.try_lock_shared() {
            Ok(()) => file.unlock().map(|()| Seen::Nobody),
            Err(fs::TryLockError::Error(e)) => Err(e),
            Err(fs::TryLockError::WouldBlock) => {
                let mut said = String::new();
                file.read_to_string(&mut said)?;
                let numbers = said.split_once(' ');
                let numbers = numbers.and_then(|(p, d)| Some((p.parse().ok()?, d.parse().ok()?)));
                Ok(numbers.map_or(Seen::Starting, |(pid, port)| Seen::Open { pid, port }))
            }
        }
    }
}

/// As with [`DirLock`].
impl Drop for BoardLock {
    fn drop(&mut self) {
        // So that a number is left over only by a board that was killed.
        let _ = self.0.set_len(0);
        let _ = self.0.unlock();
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
    fn somebody_who_looks_does_not_keep_a_board_from_its_claim() {
        let dir = std::env::temp_dir().join(format!("keelboard-claim-{}", process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(BOARD_FILE), "1 1").unwrap();
        assert_eq!(BoardLock::look(&dir).unwrap(), Seen::Nobody);
        let looking = fs::File::open(dir.join(BOARD_FILE)).unwrap();
        looking.lock_shared().unwrap();
        let taking = {
            let dir = dir.clone();
            thread::spawn(move || BoardLock::take(&dir).unwrap())
        };
        thread::sleep(TAKE_AGAIN * 3);
        looking.unlock().unwrap();
        let mut board = taking.join().unwrap().expect("the look was over in time");
        assert_eq!(BoardLock::look(&dir).unwrap(), Seen::Starting);
        board.is_open(8080).unwrap();
        let (pid, port) = (process::id(), 8080);
        assert_eq!(BoardLock::look(&dir).unwrap(), Seen::Open { pid, port });
        assert!(BoardLock::take(&dir).unwrap().is_none(), "a second one");
        drop(board);
        assert_eq!(BoardLock::look(&dir).unwrap(), Seen::Nobody);
        fs::remove_dir_all(&dir).unwrap();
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
