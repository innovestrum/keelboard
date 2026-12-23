//! Import: builds the board from an archive in a staging directory and renames it into place.
//!
//! The archive is untrusted. Its file is only read, never adopted as the live database: rows of the
//! tables this build knows are copied into a database built by our own migrations.

use std::collections::HashSet;
use std::fs;
use std::io::{self, Read};
use std::path::Path;

use rusqlite::config::DbConfig;
use rusqlite::types::Value;
use rusqlite::{params_from_iter, Connection, ErrorCode, OpenFlags, OptionalExtension};

use super::export::has_blobs;
use super::{ArchiveError, Result, Summary, APPLICATION_ID, BYTES_TABLE};
use crate::blobs::{stored_type, BlobId, BlobMeta, DirVolume, Volume};
use crate::config::DB_FILE;
use crate::data_dir::{self, DirLock, STAGING_DIR};
use crate::store::templates::check_saved;
use crate::store::{list_blobs, migrate_between, Store, BLOBS_DIR, SCHEMA_VERSION};

/// The one entry an empty volume may have: `mkfs` puts it on a fresh ext filesystem.
const LOST_FOUND: &str = "lost+found";

/// Restores `archive` into the empty `data_dir`, whole or not at all.
pub fn import(data_dir: &Path, blob_quota: u64, archive: &Path) -> Result<Summary> {
    import_through(data_dir, blob_quota, archive, |dir| dir, data_dir::sync)
}

/// Reads the whole archive as an import would, and writes nothing.
pub(crate) fn check(archive: &Path) -> Result<()> {
    let source = Source::open(archive, u64::MAX)?;
    check_docs(&source.conn)?;
    source
        .blobs
        .iter()
        .try_for_each(|blob| source.bytes(blob).map(drop))
}

/// The end of an archive's event log. The board it was made from has the same event at that place.
pub(crate) struct LastEvent {
    pub seq: i64,
    pub at: String,
    pub kind: String,
    pub subject: Option<String>,
}

/// Where an archive's log ends, `None` for an empty one, and its blobs. Cheap: only that is read, so a
/// file that passes can still fail [`check`].
pub(crate) fn peek(archive: &Path) -> Result<(Option<LastEvent>, HashSet<BlobId>)> {
    let (conn, _) = open_board(archive)?;
    let has_blobs = has_blobs(&conn).map_err(unreadable)?;
    // In a damaged file a value can claim any size, and only the full check would find that. SQLite
    // tells the size without reading the value.
    let last = "from (select * from events order by seq desc limit 1)";
    let fits = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, bool>(0));
    let short = "octet_length(at) < 100 and octet_length(kind) < 100 and octet_length(ifnull(subject, '')) < 100";
    let ids = "select not exists(select 1 from blobs where octet_length(id) <> 32)";
    if !fits(&format!("select ifnull(max({short}), true) {last}")).map_err(unreadable)?
        || (has_blobs && !fits(ids).map_err(unreadable)?)
    {
        return Err(ArchiveError::Damaged("an id or a time is too long".into()));
    }
    let last = conn
        .query_row(&format!("select seq, at, kind, subject {last}"), [], |r| {
            Ok(LastEvent {
                seq: r.get(0)?,
                at: r.get(1)?,
                kind: r.get(2)?,
                subject: r.get(3)?,
            })
        })
        .optional()
        .map_err(unreadable)?;
    let mut blobs = HashSet::new();
    if has_blobs {
        let mut ids = conn.prepare("select id from blobs").map_err(unreadable)?;
        for id in ids
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(unreadable)?
        {
            blobs.extend(BlobId::parse(&id.map_err(unreadable)?));
        }
    }
    Ok((last, blobs))
}

/// `import`, with the volume the blobs are written through wrapped by `wrap`, and the directory sync
/// (tests inject failing ones).
fn import_through<V: Volume>(
    data_dir: &Path,
    blob_quota: u64,
    archive: &Path,
    wrap: impl FnOnce(DirVolume) -> V,
    sync: impl Fn(&Path) -> io::Result<()>,
) -> Result<Summary> {
    fs::create_dir_all(data_dir).map_err(|source| ArchiveError::File {
        path: data_dir.to_owned(),
        source,
    })?;
    let _lock =
        DirLock::exclusive(data_dir)?.ok_or_else(|| ArchiveError::InUse(data_dir.to_owned()))?;
    clear_unfinished(data_dir)?;
    require_empty(data_dir)?;
    let source = Source::open(archive, blob_quota)?;
    let staging = data_dir.join(STAGING_DIR);
    let restored = fs::create_dir(&staging)
        .and_then(|()| DirVolume::open(staging.join(BLOBS_DIR)))
        .map_err(ArchiveError::from)
        .and_then(|volume| source.restore(&staging, &mut wrap(volume)))
        .and_then(|summary| {
            place(&staging, data_dir, sync)?;
            Ok(summary)
        });
    if restored.is_err() {
        // What stays behind still reads as unfinished: the server refuses it, the next import clears it.
        let _ = clear_unfinished(data_dir);
    }
    restored
}

/// Removes what a killed import left. The staging directory goes last: it is the mark. Once the
/// database is in place the import is complete, and nothing here touches it.
fn clear_unfinished(data_dir: &Path) -> io::Result<()> {
    if !data_dir::import_unfinished(data_dir) {
        return Ok(());
    }
    match fs::remove_dir_all(data_dir.join(BLOBS_DIR)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    fs::remove_dir_all(data_dir.join(STAGING_DIR))
}

fn require_empty(data_dir: &Path) -> Result<()> {
    for entry in fs::read_dir(data_dir)? {
        let name = entry?.file_name();
        if name != LOST_FOUND {
            return Err(ArchiveError::NotEmpty {
                path: data_dir.to_owned(),
                found: name.to_string_lossy().into_owned(),
            });
        }
    }
    Ok(())
}

/// The database goes last: until it is there the board doesn't exist, and once it is the blobs are too.
fn place(staging: &Path, data_dir: &Path, sync: impl Fn(&Path) -> io::Result<()>) -> Result<()> {
    sync(&staging.join(BLOBS_DIR))?;
    fs::rename(staging.join(BLOBS_DIR), data_dir.join(BLOBS_DIR))?;
    sync(data_dir)?;
    fs::rename(staging.join(DB_FILE), data_dir.join(DB_FILE))?;
    // Empty by now; left behind beside a database it means nothing.
    let _ = fs::remove_dir_all(staging);
    sync(data_dir).map_err(ArchiveError::not_synced(data_dir))
}

/// Opens an archive this build can read, with the tables a board of its schema has, and returns that
/// schema.
fn open_board(path: &Path) -> Result<(Connection, i64)> {
    let schema = read_header(path)?;
    if schema > SCHEMA_VERSION {
        return Err(ArchiveError::NewerSchema {
            what: "archive",
            found: schema,
        });
    }
    if schema < 1 {
        return Err(ArchiveError::Damaged(format!("schema version {schema}")));
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(path, flags)?;
    // SQLite's own advice for a file from elsewhere (sqlite.org/security.html).
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
    // Before any query that could run what a foreign schema defines: a view, a check, a trigger.
    if definitions(&conn).map_err(unreadable)? != expected_definitions(schema)? {
        return Err(ArchiveError::Damaged("its tables are not a board's".into()));
    }
    Ok((conn, schema))
}

/// An archive that passed every check that needs no copy.
struct Source {
    conn: Connection,
    schema: i64,
    blobs: Vec<BlobMeta>,
}

impl Source {
    fn open(path: &Path, blob_quota: u64) -> Result<Self> {
        let (conn, schema) = open_board(path)?;
        // Finds page loops too: without it a small file could claim a value of any size.
        let check: String = conn
            .query_row("pragma quick_check(1)", [], |r| r.get(0))
            .map_err(unreadable)?;
        if check != "ok" {
            return Err(ArchiveError::Damaged(check));
        }
        let blobs = if schema == 1 {
            Vec::new()
        } else {
            list_blobs(&conn).map_err(rejected)?
        };
        let source = Source {
            conn,
            schema,
            blobs,
        };
        source.check_blob_totals(blob_quota)?;
        Ok(source)
    }

    fn check_blob_totals(&self, quota: u64) -> Result<()> {
        let (count, size): (i64, i64) = self
            .conn
            .query_row(
                "select count(*), coalesce(sum(length(bytes)), 0) from blob_bytes",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(unreadable)?;
        if usize::try_from(count) != Ok(self.blobs.len()) {
            let listed = self.blobs.len();
            return Err(ArchiveError::Damaged(format!(
                "it lists {listed} blobs and holds the bytes of {count}"
            )));
        }
        let size = u64::try_from(size).unwrap_or_default();
        if size > quota {
            return Err(ArchiveError::BlobQuota { size, quota });
        }
        Ok(())
    }

    /// Builds the whole board in `staging` and reads it back as a server would.
    fn restore(&self, staging: &Path, volume: &mut dyn Volume) -> Result<Summary> {
        let path = staging.join(DB_FILE);
        let mut db = Connection::open(&path)?;
        migrate_between(&mut db, 0, self.schema)?;
        let tx = db.transaction()?;
        for table in tables(&tx)? {
            self.copy_table(&tx, &table)?;
        }
        for blob in &self.blobs {
            let id = blob.id.to_string();
            volume.write(blob.id, &self.bytes(blob)?)?;
            // The type decides how a browser treats the bytes: the list holds here as on a put.
            tx.execute(
                "update blobs set content_type = ?2 where id = ?1",
                [&id, stored_type(&blob.content_type)],
            )?;
        }
        tx.commit()?;
        check_docs(&db)?;
        migrate_between(&mut db, self.schema, SCHEMA_VERSION)?;
        let summary = Summary::of(&db, &self.blobs)?;
        db.close().map_err(|(_, e)| e)?;

        let store = Store::open(&path)?;
        store.verify().map_err(rejected)?;
        store.shutdown()?;
        Ok(summary)
    }

    /// Row by row, in rowid order: rows with equal timestamps are listed by it. `table` comes from
    /// our own schema.
    fn copy_table(&self, to: &Connection, table: &str) -> Result<()> {
        let mut from = self
            .conn
            .prepare(&format!("select * from {table} order by rowid"))
            .map_err(unreadable)?;
        let columns = from.column_count();
        let marks = vec!["?"; columns].join(", ");
        let mut insert = to.prepare(&format!("insert into {table} values({marks})"))?;
        let mut rows = from.query([]).map_err(unreadable)?;
        while let Some(row) = rows.next().map_err(unreadable)? {
            let values = (0..columns)
                .map(|i| row.get::<_, Value>(i))
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(unreadable)?;
            insert
                .execute(params_from_iter(values))
                .map_err(|e| match e.sqlite_error_code() {
                    Some(ErrorCode::ConstraintViolation) => unreadable(e),
                    _ => e.into(),
                })?;
        }
        Ok(())
    }

    fn bytes(&self, blob: &BlobMeta) -> Result<Vec<u8>> {
        let bytes: Option<Vec<u8>> = self
            .conn
            .query_row(
                "select bytes from blob_bytes where id = ?1",
                [blob.id.to_string()],
                |r| r.get(0),
            )
            .optional()
            .map_err(unreadable)?;
        bytes
            .filter(|b| u64::try_from(b.len()) == Ok(blob.size))
            .ok_or_else(|| {
                ArchiveError::Damaged(format!("blob {} is missing or cut short", blob.id))
            })
    }
}

/// The schema version of a keelboard archive, from the fixed SQLite header (sqlite.org/fileformat2.html
/// §1.3), before SQLite opens the file. Bytes 18 and 19 are 1 outside WAL mode, which no export writes
/// and which would make SQLite look for a `-wal` file beside the archive.
fn read_header(path: &Path) -> Result<i64> {
    let at = |source| ArchiveError::File {
        path: path.to_owned(),
        source,
    };
    let foreign = || ArchiveError::NotAnArchive(path.to_owned());
    // Opening a FIFO would wait for a writer.
    if !fs::metadata(path).map_err(at)?.is_file() {
        return Err(foreign());
    }
    let mut head = [0; 72];
    match fs::File::open(path).map_err(at)?.read_exact(&mut head) {
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Err(foreign()),
        other => other.map_err(at)?,
    }
    let int = |i: usize| i32::from_be_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]);
    let ours = head.starts_with(b"SQLite format 3\0")
        && head[18..20] == [1, 1]
        && int(68) == APPLICATION_ID;
    if !ours {
        return Err(foreign());
    }
    Ok(int(60).into())
}

/// Before a migration rewrites the docs in SQL. There a broken one is a database error, or worse, none:
/// SQLite also reads JSON5 and its own binary JSON, and would turn them into something that parses.
fn check_docs(db: &Connection) -> Result<()> {
    let mut docs =
        "select doc from asks union all select doc from answers union all select payload from events"
            .to_owned();
    if db.table_exists(None, "problems")? {
        docs += " union all select seen from problems";
    }
    let mut stmt = db.prepare(&docs)?;
    for doc in stmt.query_map([], |r| r.get::<_, String>(0))? {
        let doc = doc.map_err(|e| rejected(e.into()))?;
        serde_json::from_str::<serde_json::Value>(&doc).map_err(|e| rejected(e.into()))?;
    }
    if db.table_exists(None, "templates")? {
        check_saved(db).map_err(rejected)?;
    }
    Ok(())
}

type Definition = (String, String, String, Option<String>);

/// Every table, index, view and trigger with its SQL.
fn definitions(conn: &Connection) -> rusqlite::Result<Vec<Definition>> {
    conn.prepare("select type, name, tbl_name, sql from sqlite_schema order by type, name")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect()
}

/// What an export of a board at `schema` defines, from the migrations themselves.
fn expected_definitions(schema: i64) -> Result<Vec<Definition>> {
    let mut conn = Connection::open_in_memory()?;
    migrate_between(&mut conn, 0, schema)?;
    conn.execute_batch(BYTES_TABLE)?;
    Ok(definitions(&conn)?)
}

fn tables(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    conn.prepare(
        "select name from sqlite_schema where type = 'table' and name not like 'sqlite\\_%' escape '\\'",
    )?
    .query_map([], |r| r.get(0))?
    .collect()
}

/// SQLite couldn't read the archive, or a row in it breaks a table's rules.
fn unreadable(e: rusqlite::Error) -> ArchiveError {
    ArchiveError::Damaged(e.to_string())
}

/// The store refused the archive's rows; a full disk or a failed read is not the archive's fault.
fn rejected(e: crate::Error) -> ArchiveError {
    match e {
        crate::Error::DiskFull(_) | crate::Error::Io(_) => e.into(),
        e => ArchiveError::Damaged(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// A volume with room for one blob.
    struct Full(DirVolume, bool);

    impl Volume for Full {
        fn write(&mut self, id: BlobId, bytes: &[u8]) -> io::Result<()> {
            if std::mem::replace(&mut self.1, true) {
                return Err(io::ErrorKind::StorageFull.into());
            }
            self.0.write(id, bytes)
        }
        fn read(&self, id: BlobId) -> io::Result<Option<Vec<u8>>> {
            self.0.read(id)
        }
        fn remove(&mut self, id: BlobId) -> io::Result<()> {
            self.0.remove(id)
        }
        fn recover(&mut self) -> io::Result<Vec<BlobId>> {
            self.0.recover()
        }
    }

    /// A root to remove, a data dir to import into and an archive with two blobs.
    fn two_blobs(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root =
            std::env::temp_dir().join(format!("keelboard-import-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (from, to, file) = (root.join("from"), root.join("to"), root.join("archive"));
        fs::create_dir_all(&from).unwrap();
        let mut s = Store::open(from.join(DB_FILE)).unwrap();
        s.put_blob(b"one", "image/png").unwrap();
        s.put_blob(b"two", "image/png").unwrap();
        super::super::export(&from, &file).unwrap();
        (root, to, file)
    }

    /// SQLite writes these texts itself when a migration alters a table, and an import compares them. If
    /// an SQLite upgrade changes one, archives from before it would be refused as damaged.
    #[test]
    fn altered_tables_keep_the_definition_older_archives_carry() {
        let definitions = expected_definitions(3).unwrap();
        let sql = |table: &str| {
            let found = definitions.iter().find(|(_, name, ..)| name == table);
            found.unwrap().3.clone().unwrap()
        };
        assert_eq!(
            sql("asks"),
            "CREATE TABLE asks(\n  id text primary key,\n  role text not null,\n  status text not null,\n  \
             version integer not null,\n  doc text not null\n)"
        );
        assert_eq!(
            sql("events"),
            "CREATE TABLE events(\n  seq integer primary key autoincrement,\n  at text not null,\n  \
             actor text not null,\n  kind text not null,\n  subject text,\n  role text,\n  \
             payload text not null\n)"
        );
    }

    #[test]
    fn a_failed_sync_undoes_the_import_before_the_database_is_in_place_and_never_after() {
        let (root, to, file) = two_blobs("sync");
        // Fails on the data dir itself, once the blobs are in it: before or after the database is.
        let failing_when = |placed: bool| {
            let to = to.clone();
            move |dir: &Path| {
                if dir == to && to.join(DB_FILE).exists() == placed {
                    return Err(io::Error::other("no sync"));
                }
                Ok(())
            }
        };
        let early = import_through(&to, 100, &file, |dir| dir, failing_when(false));
        assert!(matches!(early, Err(ArchiveError::Store(_))), "{early:?}");
        assert_eq!(fs::read_dir(&to).unwrap().count(), 0);

        let late = import_through(&to, 100, &file, |dir| dir, failing_when(true));
        assert!(
            matches!(late, Err(ArchiveError::NotSynced { .. })),
            "{late:?}"
        );
        assert!(!to.join(STAGING_DIR).exists());
        let store = Store::open(to.join(DB_FILE)).unwrap();
        assert_eq!(store.blobs().unwrap().len(), 2);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_disk_that_fills_mid_import_is_its_own_error_and_leaves_the_data_dir_empty() {
        let (root, to, file) = two_blobs("full");
        let full = import_through(&to, 100, &file, |dir| Full(dir, false), data_dir::sync);
        assert!(
            matches!(full, Err(ArchiveError::Store(crate::Error::DiskFull(_)))),
            "{full:?}"
        );
        assert_eq!(fs::read_dir(&to).unwrap().count(), 0);
        assert_eq!(import(&to, 100, &file).unwrap().blobs, 2);
        fs::remove_dir_all(&root).unwrap();
    }
}
