//! Who holds a key to the board (ADR-0011): the owner's key, the browsers signed in with it and one
//! token per role, as hashes.
//!
//! They live in their own file beside the database, so an export never carries them and a restored
//! board starts without any. A command changes the file while the server runs, so nothing of it is
//! kept in memory: whoever checks a key opens the file for that one question.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{
    Connection, ErrorCode, OpenFlags, OptionalExtension, Transaction, TransactionBehavior,
};
use thiserror::Error;

use crate::config::DB_FILE;
use crate::data_dir::DirLock;
use crate::model::Role;

mod devices;
mod secret;

pub use devices::{DeviceCode, LastCode, News};
pub use secret::Secret;
pub(crate) use secret::{files_key, is_sign_in};
use secret::{Hash, Kind};

/// The file inside the data dir.
pub const ACCESS_FILE: &str = "access.db";

/// SQLite's `application_id`, "KBK1": a keelboard keys file. An archive written under this name, or
/// any other database, is refused rather than used.
const APPLICATION_ID: i32 = i32::from_be_bytes(*b"KBK1");
const SCHEMA_1: &str = "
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
/// The board's id is no secret: it keeps the cookies of two boards on one host apart.
const SCHEMA_2: &str = "
create table sign_ins(
  hash blob primary key,
  files_hash blob not null unique,
  made_at text not null,
  used_at text not null
) strict;
create table board(
  one integer primary key check(one = 1),
  id text not null
) strict;
insert into board(one, id) values(1, lower(hex(randomblob(8))));
";
/// `sign_ins_made` counts every sign-in ever made, `seen` how many of them the owner has been told of
/// in that browser: a program that signs in and out again is in the first, but no longer in the table.
/// `made_by` is the sign-in that made the code, which works only as long as that one does.
const SCHEMA_3: &str = "
alter table board add column sign_ins_made integer not null default 0;
alter table board add column last_sign_in_at text;
alter table sign_ins add column seen integer not null default 0;
create table device_code(
  one integer primary key check(one = 1),
  hash blob not null,
  made_by blob not null,
  expires_at text not null,
  used integer not null default 0
) strict;
";
/// Applied in order, in one transaction with the `user_version` they bring the file to.
const SCHEMAS: [&str; 3] = [SCHEMA_1, SCHEMA_2, SCHEMA_3];
const SCHEMA_VERSION: i64 = 3;
/// The shape of every other time on the board.
const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ', 'now')";
/// A sign-in ends after this long without use.
pub const IDLE_DAYS: u32 = 30;
/// A use is written down only if the last one is older, so that an open page isn't a write per request.
const USE_NOTED_EVERY: &str = "1 hour";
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
    /// The owner's key itself. It makes a sign-in and opens nothing else.
    Owner,
    /// A browser the owner has signed in with.
    Browser,
    Role(Role),
}

/// The browsers signed in now, for the owner to notice one that isn't theirs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignIns {
    pub count: i64,
    /// When the last one was made.
    pub latest: Option<String>,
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
        let behind = behind(&self.conn);
        if self.tell_apart(behind)?.is_some() {
            let upgraded = upgrade(&mut self.conn);
            self.tell_apart(upgraded)?;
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

    /// Makes the owner's key; the one before it stops at once, and so does every sign-in made with it.
    /// One transaction, so a kill leaves the old key or the new one.
    pub fn new_owner_key(&mut self) -> Result<Secret> {
        let key = Secret::random(Kind::Owner)?;
        self.write(|tx| {
            tx.execute(
                &format!(
                    "insert or replace into owner_key(one, hash, made_at) values(1, ?1, {NOW})"
                ),
                [key.hash().as_bytes()],
            )?;
            tx.execute("delete from sign_ins", [])
        })?;
        Ok(key)
    }

    /// Whether the owner's key was ever made. Until then nobody can sign in.
    pub fn has_owner_key(&self) -> Result<bool> {
        let sql = "select exists(select 1 from owner_key)";
        let found = self.conn.query_row(sql, [], |r| r.get(0));
        self.tell_apart(found)
    }

    /// Signs a browser in: what it shows from now on in place of the owner's key. `None` if that isn't
    /// `owner_key`.
    pub fn sign_in(&mut self, owner_key: &str) -> Result<Option<Secret>> {
        let Some((Kind::Owner, key)) = secret::parse(owner_key) else {
            return Ok(None);
        };
        // Without the write lock, so that wrong keys can't hold up the rest.
        if self.holder(owner_key)?.is_none() {
            return Ok(None);
        }
        // Asks for the key again: a new one made meanwhile has ended every sign-in, this one too.
        self.new_sign_in(|tx| {
            let sql = "select exists(select 1 from owner_key where hash = ?1)";
            tx.query_row(sql, [key.as_bytes()], |r| r.get(0))
        })
    }

    /// Makes a sign-in if `allowed` says so, in the same transaction. Its browser has nothing to be told
    /// of yet, itself included.
    fn new_sign_in(
        &mut self,
        allowed: impl FnOnce(&Transaction) -> rusqlite::Result<bool>,
    ) -> Result<Option<Secret>> {
        let sign_in = Secret::random(Kind::SignIn)?;
        let files = secret::files_key(sign_in.reveal());
        let made = self.write(|tx| {
            if !allowed(tx)? {
                return Ok(false);
            }
            tx.execute(&format!("delete from sign_ins where not ({})", live()), [])?;
            tx.execute(
                &format!(
                    "update board set sign_ins_made = sign_ins_made + 1, last_sign_in_at = {NOW}"
                ),
                [],
            )?;
            tx.execute(
                &format!(
                    "insert into sign_ins(hash, files_hash, made_at, used_at, seen)
                     select ?1, ?2, {NOW}, {NOW}, sign_ins_made from board"
                ),
                [sign_in.hash().as_bytes(), files.hash().as_bytes()],
            )?;
            Ok(true)
        })?;
        Ok(made.then_some(sign_in))
    }

    /// Ends one sign-in; one that has ended before stays so.
    pub fn sign_out(&mut self, sign_in: &str) -> Result<()> {
        let Some((Kind::SignIn, hash)) = secret::parse(sign_in) else {
            return Ok(());
        };
        let deleted = self
            .conn
            .execute("delete from sign_ins where hash = ?1", [hash.as_bytes()]);
        self.tell_apart(deleted).map(drop)
    }

    pub fn sign_out_everywhere(&mut self) -> Result<()> {
        let deleted = self.conn.execute("delete from sign_ins", []);
        self.tell_apart(deleted).map(drop)
    }

    pub fn sign_ins(&self) -> Result<SignIns> {
        let sql = format!(
            "select count(*), max(made_at) from sign_ins where {}",
            live()
        );
        let found = self.conn.query_row(&sql, [], |r| {
            Ok(SignIns {
                count: r.get(0)?,
                latest: r.get(1)?,
            })
        });
        self.tell_apart(found)
    }

    /// Whether `presented` is the files key of a sign-in that hasn't ended.
    pub fn opens_files(&self, presented: &str) -> Result<bool> {
        let Some((Kind::Files, hash)) = secret::parse(presented) else {
            return Ok(false);
        };
        let sql = format!(
            "select exists(select 1 from sign_ins where files_hash = ?1 and {})",
            live()
        );
        let found = self.conn.query_row(&sql, [hash.as_bytes()], |r| r.get(0));
        self.tell_apart(found)
    }

    /// Tells this board from another one on the same host. Not a secret. Hex, so it can go in a
    /// cookie's name.
    pub fn board_id(&self) -> Result<String> {
        let found = self
            .conn
            .query_row("select id from board", [], |r| r.get::<_, String>(0));
        let id = self.tell_apart(found)?;
        if id.bytes().all(|b| b.is_ascii_hexdigit()) {
            Ok(id)
        } else {
            Err(AccessError::Damaged(self.path.clone()))
        }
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
            Kind::SignIn => &format!("select '' from sign_ins where hash = ?1 and {}", live()),
            Kind::Files | Kind::Device => return Ok(None),
        };
        let found = self
            .conn
            .query_row(sql, [hash.as_bytes()], |r| r.get(0))
            .optional();
        let Some(name) = self.tell_apart(found)? else {
            return Ok(None);
        };
        match kind {
            Kind::Role => self.role(name).map(|role| Some(Holder::Role(role))),
            Kind::SignIn => {
                self.note_use(&hash);
                Ok(Some(Holder::Browser))
            }
            Kind::Owner => Ok(Some(Holder::Owner)),
            Kind::Files | Kind::Device => Ok(None),
        }
    }

    /// A failure only brings the end of the sign-in nearer, so it is no reason to refuse the owner.
    fn note_use(&self, sign_in: &Hash) {
        let sql = format!(
            "update sign_ins set used_at = {NOW} where hash = ?1 and used_at < {}",
            ago(USE_NOTED_EVERY)
        );
        let _ = self.conn.execute(&sql, [sign_in.as_bytes()]);
    }

    /// Runs `change` as one transaction.
    fn write<T>(&mut self, change: impl FnOnce(&Transaction) -> rusqlite::Result<T>) -> Result<T> {
        let written = self.conn.transaction().and_then(|tx| {
            let out = change(&tx)?;
            tx.commit()?;
            Ok(out)
        });
        self.tell_apart(written)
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

/// The schema that a new file, or one from an older build, stands at; `None` when there is nothing to
/// do or it isn't ours.
fn behind(conn: &Connection) -> rusqlite::Result<Option<usize>> {
    let tables: i64 = conn.query_row("select count(*) from sqlite_schema", [], |r| r.get(0))?;
    Ok(match header(conn)? {
        (0, 0) if tables == 0 => Some(0),
        (APPLICATION_ID, v) if (1..SCHEMA_VERSION).contains(&v) => usize::try_from(v).ok(),
        _ => None,
    })
}

/// Asks again inside the transaction: another process may have been first.
fn upgrade(conn: &mut Connection) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    if let Some(from) = behind(&tx)? {
        for sql in &SCHEMAS[from..] {
            tx.execute_batch(sql)?;
        }
        tx.pragma_update(None, "application_id", APPLICATION_ID)?;
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    }
    tx.commit()
}

/// SQL for the time `span` before now, in the shape of [`NOW`].
fn ago(span: &str) -> String {
    format!("strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-{span}')")
}

/// SQL for a sign-in that hasn't run out.
fn live() -> String {
    format!("used_at > {}", ago(&format!("{IDLE_DAYS} days")))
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
