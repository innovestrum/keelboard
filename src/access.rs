//! Who holds a key to the board (ADR-0011): the owner's key and one token per role, as hashes.
//!
//! They live in their own file beside the database, so an export never carries them and a restored
//! board starts without any. A command changes the file while the server runs, so nothing of it is
//! kept in memory: whoever checks a key opens the file for that one question.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, ErrorCode, OpenFlags, OptionalExtension, TransactionBehavior};
use thiserror::Error;

use crate::config::DB_FILE;
use crate::data_dir::DirLock;
use crate::model::Role;

mod secret;

use secret::Kind;
pub use secret::Secret;

/// The file inside the data dir.
pub const ACCESS_FILE: &str = "access.db";

/// SQLite's `application_id`, "KBK1": a keelboard keys file. An archive written under this name, or
/// any other database, is refused rather than used.
const APPLICATION_ID: i32 = i32::from_be_bytes(*b"KBK1");
const SCHEMA_VERSION: i64 = 1;
const SCHEMA: &str = "
create table owner_key(
  one integer primary key check(one = 1),
  hash blob not null,
  made_at text not null
) strict;
create table role_tokens(
  role text primary key,
  hash blob not null unique,
  made_at text not null
) strict;
";
/// The shape of every other time on the board.
const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ', 'now')";
/// How long a call waits for another process's write to this file.
const BUSY_WAIT: Duration = Duration::from_secs(5);

/// None of these ever carries a key or a hash.
#[derive(Debug, Error)]
pub enum AccessError {
    #[error("no board in {0}")]
    NoBoard(PathBuf),
    #[error("an import into {0} is running")]
    Importing(PathBuf),
    #[error("role {0} has no token")]
    NoToken(Role),
    #[error("{0} is damaged or not a keelboard keys file: remove it and make new keys")]
    Damaged(PathBuf),
    #[error(
        "{path} has schema {found}, this build knows up to {SCHEMA_VERSION}: use a newer keelboard"
    )]
    NewerSchema { path: PathBuf, found: i64 },
    #[error("another program holds {0}: nothing was changed, try again")]
    Busy(PathBuf),
    #[error("the volume is full: nothing was changed")]
    DiskFull,
    #[error("{path}: {source}")]
    File { path: PathBuf, source: io::Error },
    #[error("the system gave no random bytes: {0}")]
    Random(#[from] getrandom::Error),
    #[error("{path}: {source}")]
    Db {
        path: PathBuf,
        source: rusqlite::Error,
    },
}

pub type Result<T> = std::result::Result<T, AccessError>;

/// Whose key a caller presented.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Holder {
    Owner,
    Role(Role),
}

/// A role that has a token, and when it was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleToken {
    pub role: Role,
    pub made_at: String,
}

/// SQLite's default rollback journal, not WAL: writes are rare, and it leaves one file at rest.
/// SQLite gives the journal the mode of the file it belongs to.
pub struct Access {
    conn: Connection,
    path: PathBuf,
}

/// The keys of the board in `data_dir`, for a command beside a server that may be running. The lock
/// goes with them: no import may start meanwhile.
pub(crate) fn beside_server(data_dir: &Path) -> Result<(DirLock, Access)> {
    // First, so that a mistyped or a fresh directory doesn't get a keys file: import wants it empty.
    if !data_dir.join(DB_FILE).is_file() {
        return Err(AccessError::NoBoard(data_dir.to_owned()));
    }
    let lock = DirLock::shared(data_dir)
        .map_err(|source| AccessError::File {
            path: data_dir.to_owned(),
            source,
        })?
        .ok_or_else(|| AccessError::Importing(data_dir.to_owned()))?;
    Ok((lock, Access::open(data_dir)?))
}

impl Access {
    /// The keys file in `data_dir`, made if there is none, readable by its owner only. Not to be kept
    /// open: once the file is removed or replaced, an open one still accepts the keys it had.
    pub fn open(data_dir: &Path) -> Result<Self> {
        let path = data_dir.join(ACCESS_FILE);
        create_private(&path).map_err(|source| AccessError::File {
            path: path.clone(),
            source,
        })?;
        // Without CREATE, which would make the file with the umask's mode.
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = Connection::open_with_flags(&path, flags).map_err(|e| told_apart(&path, e))?;
        let mut access = Access { conn, path };
        access.prepare()?;
        Ok(access)
    }

    fn prepare(&mut self) -> Result<()> {
        // Immediate: a transaction that reads first and writes later is refused at once when
        // another process writes meanwhile, without waiting.
        self.conn
            .set_transaction_behavior(TransactionBehavior::Immediate);
        let set_wait = self.conn.busy_timeout(BUSY_WAIT);
        self.tell_apart(set_wait)?;
        let empty = is_empty(&self.conn);
        if self.tell_apart(empty)? {
            let created = create_schema(&mut self.conn);
            self.tell_apart(created)?;
        }
        let header = header(&self.conn);
        match self.tell_apart(header)? {
            (APPLICATION_ID, SCHEMA_VERSION) => Ok(()),
            (APPLICATION_ID, found) if found > SCHEMA_VERSION => Err(AccessError::NewerSchema {
                path: self.path.clone(),
                found,
            }),
            _ => Err(AccessError::Damaged(self.path.clone())),
        }
    }

    /// Makes the owner's key; the one before it stops at once. One statement, so a kill leaves the
    /// old key or the new one.
    pub fn new_owner_key(&mut self) -> Result<Secret> {
        let key = Secret::random(Kind::Owner)?;
        let written = self.conn.execute(
            &format!("insert or replace into owner_key(one, hash, made_at) values(1, ?1, {NOW})"),
            [key.hash().as_bytes()],
        );
        self.tell_apart(written)?;
        Ok(key)
    }

    /// Makes `role`'s token; the one before it stops at once.
    pub fn new_role_token(&mut self, role: &Role) -> Result<Secret> {
        let token = Secret::random(Kind::Role)?;
        let written = self.conn.execute(
            &format!(
                "insert or replace into role_tokens(role, hash, made_at) values(?1, ?2, {NOW})"
            ),
            (role.as_str(), token.hash().as_bytes()),
        );
        self.tell_apart(written)?;
        Ok(token)
    }

    /// Ends `role`'s token. Its asks stay on the board.
    pub fn revoke(&mut self, role: &Role) -> Result<()> {
        let deleted = self
            .conn
            .execute("delete from role_tokens where role = ?1", [role.as_str()]);
        match self.tell_apart(deleted)? {
            0 => Err(AccessError::NoToken(role.clone())),
            _ => Ok(()),
        }
    }

    /// The roles that have a token, by name.
    pub fn roles(&self) -> Result<Vec<RoleToken>> {
        let rows = self
            .conn
            .prepare("select role, made_at from role_tokens order by role")
            .and_then(|mut all| all.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect());
        let rows: Vec<(String, String)> = self.tell_apart(rows)?;
        rows.into_iter()
            .map(|(role, made_at)| {
                let role = self.role(role)?;
                Ok(RoleToken { role, made_at })
            })
            .collect()
    }

    /// Whose key `presented` is, as of now; `None` for one never made, replaced or revoked. Compared
    /// by hash in the lookup, so its timing says nothing about a stored key.
    pub fn holder(&self, presented: &str) -> Result<Option<Holder>> {
        let Some((kind, hash)) = secret::parse(presented) else {
            return Ok(None);
        };
        let sql = match kind {
            Kind::Owner => "select '' from owner_key where hash = ?1",
            Kind::Role => "select role from role_tokens where hash = ?1",
        };
        let found = self
            .conn
            .query_row(sql, [hash.as_bytes()], |r| r.get(0))
            .optional();
        match (kind, self.tell_apart(found)?) {
            (_, None) => Ok(None),
            (Kind::Owner, Some(_)) => Ok(Some(Holder::Owner)),
            (Kind::Role, Some(name)) => self.role(name).map(|role| Some(Holder::Role(role))),
        }
    }

    fn role(&self, stored: String) -> Result<Role> {
        Role::new(stored).map_err(|_| AccessError::Damaged(self.path.clone()))
    }

    fn tell_apart<T>(&self, outcome: rusqlite::Result<T>) -> Result<T> {
        outcome.map_err(|e| told_apart(&self.path, e))
    }
}

fn told_apart(path: &Path, source: rusqlite::Error) -> AccessError {
    let path = path.to_owned();
    match source.sqlite_error_code() {
        Some(ErrorCode::DatabaseBusy) => AccessError::Busy(path),
        Some(ErrorCode::DiskFull) => AccessError::DiskFull,
        Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt) => AccessError::Damaged(path),
        _ => AccessError::Db { path, source },
    }
}

/// An empty file is an empty database.
fn create_private(path: &Path) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    match options.open(path) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => Err(e),
        _ => Ok(()),
    }
}

fn header(conn: &Connection) -> rusqlite::Result<(i32, i64)> {
    Ok((
        conn.pragma_query_value(None, "application_id", |r| r.get(0))?,
        conn.pragma_query_value(None, "user_version", |r| r.get(0))?,
    ))
}

fn is_empty(conn: &Connection) -> rusqlite::Result<bool> {
    let tables: i64 = conn.query_row("select count(*) from sqlite_schema", [], |r| r.get(0))?;
    Ok(tables == 0 && header(conn)? == (0, 0))
}

/// Asks again inside the transaction: another process may have been first.
fn create_schema(conn: &mut Connection) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    if is_empty(&tx)? {
        tx.execute_batch(SCHEMA)?;
        tx.pragma_update(None, "application_id", APPLICATION_ID)?;
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    }
    tx.commit()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("keelboard-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Dir(dir)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_write_that_meets_another_one_changes_nothing_and_says_so() {
        let dir = Dir::new("access-busy");
        let mut access = Access::open(&dir.0).unwrap();
        access.conn.busy_timeout(Duration::ZERO).unwrap();
        let old = access.new_owner_key().unwrap();
        let mut other = Access::open(&dir.0).unwrap();
        let held = other.conn.transaction().unwrap();
        assert!(matches!(access.new_owner_key(), Err(AccessError::Busy(_))));
        drop(held);
        assert_eq!(access.holder(old.reveal()).unwrap(), Some(Holder::Owner));
    }

    #[test]
    fn a_full_volume_keeps_the_old_token() {
        let dir = Dir::new("access-full");
        let mut access = Access::open(&dir.0).unwrap();
        let role = |n: usize| Role::new(format!("role-{n}")).unwrap();
        let old = access.new_role_token(&role(0)).unwrap();
        let pages: i64 = access
            .conn
            .pragma_query_value(None, "page_count", |r| r.get(0))
            .unwrap();
        access
            .conn
            .pragma_update(None, "max_page_count", pages)
            .unwrap();
        let refused = (1..1000).find_map(|n| access.new_role_token(&role(n)).err());
        assert!(
            matches!(refused, Some(AccessError::DiskFull)),
            "{refused:?}"
        );
        let holder = access.holder(old.reveal()).unwrap();
        assert_eq!(holder, Some(Holder::Role(role(0))));
    }

    /// The journal holds the old rows while a write is under way.
    #[cfg(unix)]
    #[test]
    fn the_journal_is_as_private_as_the_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = Dir::new("access-journal");
        let mut access = Access::open(&dir.0).unwrap();
        access.new_owner_key().unwrap();
        let tx = access.conn.transaction().unwrap();
        tx.execute("delete from owner_key", []).unwrap();
        for name in [ACCESS_FILE.to_owned(), format!("{ACCESS_FILE}-journal")] {
            let mode = fs::metadata(dir.0.join(&name))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600, "{name}");
        }
    }
}
