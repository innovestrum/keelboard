//! Export: a snapshot of a board that may be running, taken without blocking its writes.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rusqlite::types::{ToSqlOutput, ValueRef};
use rusqlite::{params, Connection, OpenFlags, ToSql};

use super::{import, ArchiveError, Result, Summary, APPLICATION_ID, BYTES_TABLE};
use crate::blobs::{BlobId, BlobMeta, DirVolume, Volume};
use crate::config::DB_FILE;
use crate::data_dir;
use crate::store::{list_blobs, open_refs, BLOBS_DIR, SCHEMA_VERSION};

/// Snapshots taken before giving up. A retake needs an open ask or a draft to lose a blob it named while
/// the copy ran, so a second one is already rare.
const MAX_SNAPSHOTS: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exported {
    pub summary: Summary,
    /// Blobs whose file is missing or not the stored size on the volume; the archive goes without them.
    pub damaged: Vec<BlobId>,
}

impl Exported {
    pub(crate) fn warn_of_damaged(&self, data_dir: &Path) {
        for id in &self.damaged {
            eprintln!(
                "keelboard: blob {id} is missing or damaged in {}, exported without it",
                data_dir.display()
            );
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// The umask decides who may read it: another user may be the one to import it.
    ByHand,
    /// Nobody looks at it until it is needed: private, and read back before it gets its name.
    Backup,
}

/// Writes the board in `data_dir` to a new file `dest`, whole or not at all.
pub fn export(data_dir: &Path, dest: &Path) -> Result<Exported> {
    export_as(Kind::ByHand, data_dir, dest)
}

/// The same for a backup the board makes by itself (ADR-0013): only its user can read the file, and it
/// has passed [`check`](super::check).
pub(crate) fn export_backup(data_dir: &Path, dest: &Path) -> Result<Exported> {
    export_as(Kind::Backup, data_dir, dest)
}

fn export_as(kind: Kind, data_dir: &Path, dest: &Path) -> Result<Exported> {
    if !data_dir.join(DB_FILE).is_file() {
        return Err(ArchiveError::NoBoard(data_dir.to_owned()));
    }
    let volume = DirVolume::at(data_dir.join(BLOBS_DIR));
    export_from(kind, data_dir, &volume, dest)
}

fn export_from(kind: Kind, data_dir: &Path, volume: &dyn Volume, dest: &Path) -> Result<Exported> {
    refuse_existing(dest)?;
    // Not `Store::open`: its reconciliation would delete the files of puts the server has in flight.
    let live = open(&data_dir.join(DB_FILE))?;
    for _ in 0..MAX_SNAPSHOTS {
        let temp = Temp::beside(dest, kind)?;
        let Some(exported) = snapshot(&live, volume, data_dir, &temp.0)? else {
            continue;
        };
        fs::File::open(&temp.0)?.sync_all()?;
        if kind == Kind::Backup {
            import::check(&temp.0)?;
        }
        publish(&temp.0, dest, |temp, dest| fs::hard_link(temp, dest))?;
        data_dir::sync(parent(dest)).map_err(ArchiveError::not_synced(dest))?;
        return Ok(exported);
    }
    Err(ArchiveError::Unsettled)
}

/// One snapshot with its blobs' bytes; `None` when it has to be taken again.
fn snapshot(
    live: &Connection,
    volume: &dyn Volume,
    data_dir: &Path,
    temp: &Path,
) -> Result<Option<Exported>> {
    live.execute("vacuum into ?1", [SqlPath(temp)])?;
    let archive = open(temp)?;
    // A failed export deletes the file, so it needs no rollback; the caller syncs a finished one.
    archive.pragma_update(None, "journal_mode", "OFF")?;
    archive.pragma_update(None, "synchronous", "OFF")?;
    let schema: i64 = archive.pragma_query_value(None, "user_version", |r| r.get(0))?;
    match schema {
        1..=SCHEMA_VERSION => {}
        // A server creating the database right now.
        0 => return Err(ArchiveError::NoBoard(data_dir.to_owned())),
        found => {
            let what = "board";
            return Err(ArchiveError::NewerSchema { what, found });
        }
    }
    archive.execute_batch(BYTES_TABLE)?;
    let Some((kept, damaged)) = copy_blobs(live, volume, &archive)? else {
        return Ok(None);
    };
    archive.pragma_update(None, "application_id", APPLICATION_ID)?;
    let summary = Summary::of(&archive, &kept)?;
    archive.close().map_err(|(_, e)| e)?;
    Ok(Some(Exported { summary, damaged }))
}

/// Copies the bytes of every blob the snapshot lists. Rotation may have removed one since: then its
/// row goes too, as if the snapshot were taken after it. That holds only while no open
/// ask or draft in the snapshot names the blob; when one does (it ended or was corrected during the
/// copy), returns `None`. An ask that had already ended may go without its file, as after any rotation.
fn copy_blobs(
    live: &Connection,
    volume: &dyn Volume,
    archive: &Connection,
) -> Result<Option<(Vec<BlobMeta>, Vec<BlobId>)>> {
    let (mut kept, mut damaged) = (Vec::new(), Vec::new());
    if !has_blobs(archive)? {
        return Ok(Some((kept, damaged)));
    }
    let shown = open_refs(archive)?;
    for blob in list_blobs(archive)? {
        let id = blob.id.to_string();
        match volume.read(blob.id)? {
            Some(bytes) if u64::try_from(bytes.len()) == Ok(blob.size) => {
                archive.execute("insert into blob_bytes values(?1, ?2)", params![id, bytes])?;
                kept.push(blob);
                continue;
            }
            // Rotation commits the row's delete before it removes the file.
            None if !is_stored(live, &id)? => {
                if shown.contains(&blob.id) {
                    return Ok(None);
                }
            }
            _ => damaged.push(blob.id),
        }
        archive.execute("delete from blobs where id = ?1", [&id])?;
    }
    Ok(Some((kept, damaged)))
}

/// The blobs the board in `data_dir` lists: those on the volume in their full size, which an export would
/// carry, and the damaged ones.
pub(crate) fn listed_blobs(
    live: &Connection,
    data_dir: &Path,
) -> Result<(HashSet<BlobId>, HashSet<BlobId>)> {
    if !has_blobs(live)? {
        return Ok(Default::default());
    }
    let dir = data_dir.join(BLOBS_DIR);
    let (mut whole, mut damaged) = (HashSet::new(), HashSet::new());
    for blob in list_blobs(live)? {
        let id = blob.id.to_string();
        if fs::metadata(dir.join(&id)).is_ok_and(|m| m.len() == blob.size) {
            whole.insert(blob.id);
        } else if is_stored(live, &id)? {
            // Still listed, so rotation didn't take it since the list was read.
            damaged.insert(blob.id);
        }
    }
    Ok((whole, damaged))
}

/// Schema 1 had none; an export leaves the live schema to the server.
pub(super) fn has_blobs(conn: &Connection) -> rusqlite::Result<bool> {
    conn.query_row(
        "select exists(select 1 from sqlite_schema where name = 'blobs')",
        [],
        |r| r.get(0),
    )
}

fn is_stored(live: &Connection, id: &str) -> rusqlite::Result<bool> {
    live.query_row(
        "select exists(select 1 from blobs where id = ?1)",
        [id],
        |r| r.get(0),
    )
}

/// An existing database file; the path is never read as a `file:` URI.
pub(crate) fn open(path: &Path) -> rusqlite::Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    Connection::open_with_flags(path, flags)
}

/// The database `from` as a new file `to`, whole, also while a board writes to it.
pub(crate) fn copy_database(from: &Path, to: &Path) -> rusqlite::Result<()> {
    let copied = open(from)?.execute("vacuum into ?1", [SqlPath(to)]);
    copied.map(drop)
}

/// A hard link fails on a name taken since the export began, where a rename would replace it. Some
/// filesystems have no links (exFAT); there only the moment between check and rename is open.
fn publish(
    temp: &Path,
    dest: &Path,
    link: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> Result<()> {
    match link(temp, dest) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            Err(ArchiveError::Exists(dest.to_owned()))
        }
        Err(_) => {
            refuse_existing(dest)?;
            Ok(fs::rename(temp, dest)?)
        }
    }
}

fn refuse_existing(dest: &Path) -> Result<()> {
    match dest.symlink_metadata() {
        Ok(_) => Err(ArchiveError::Exists(dest.to_owned())),
        Err(_) => Ok(()),
    }
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

/// The archive while it is being written; this name of it is removed on drop.
struct Temp(PathBuf);

impl Temp {
    fn beside(dest: &Path, kind: Kind) -> Result<Self> {
        let mut name = OsString::from(".");
        name.push(dest.file_name().unwrap_or_default());
        name.push(format!(".{}.tmp", std::process::id()));
        let path = parent(dest).join(name);
        // `vacuum into` takes an empty file; creating it here never follows a planted symlink.
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        if kind == Kind::Backup {
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        }
        options.open(&path).map_err(|source| ArchiveError::File {
            path: path.clone(),
            source,
        })?;
        Ok(Temp(path))
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// A path as SQL text, byte for byte: a Unix path need not be UTF-8.
struct SqlPath<'a>(&'a Path);

impl ToSql for SqlPath<'_> {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        let bytes = self.0.as_os_str().as_encoded_bytes();
        Ok(ToSqlOutput::Borrowed(ValueRef::Text(bytes)))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use serde_json::json;

    use super::*;
    use crate::{Role, Store};

    /// The store's own volume, running `race` before each read: between the snapshot and the copy.
    struct Racing<F> {
        dir: DirVolume,
        race: Mutex<F>,
    }

    impl<F: FnMut() + Send> Volume for Racing<F> {
        fn write(&mut self, _: BlobId, _: &[u8]) -> io::Result<()> {
            unreachable!("an export only reads")
        }
        fn read(&self, id: BlobId) -> io::Result<Option<Vec<u8>>> {
            (self.race.lock().unwrap())();
            self.dir.read(id)
        }
        fn remove(&mut self, _: BlobId) -> io::Result<()> {
            unreachable!("an export only reads")
        }
        fn recover(&mut self) -> io::Result<Vec<BlobId>> {
            unreachable!("an export only reads")
        }
    }

    fn data_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("keelboard-export-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn export_racing(dir: &Path, race: impl FnMut() + Send) -> Result<Exported> {
        let volume = Racing {
            dir: DirVolume::open(dir.join(BLOBS_DIR)).unwrap(),
            race: Mutex::new(race),
        };
        export_from(Kind::ByHand, dir, &volume, &dir.join("out"))
    }

    fn eng() -> Role {
        Role::new("engineering").unwrap()
    }

    fn push_showing(s: &mut Store, id: &str, blob: BlobId) {
        let ask = json!({
            "title": "t", "question": "q", "status": "open", "role": "engineering",
            "createdAt": "2026-12-21T09:00:00Z", "files": [{ "name": "x", "url": blob.url() }]
        });
        s.push(&eng(), id, ask, None).unwrap();
    }

    fn archived(dir: &Path) -> (Vec<BlobId>, i64) {
        let archive = open(&dir.join("out")).unwrap();
        let ids = list_blobs(&archive).unwrap().iter().map(|b| b.id).collect();
        let held = archive
            .query_row("select count(*) from blob_bytes", [], |r| r.get(0))
            .unwrap();
        (ids, held)
    }

    #[test]
    fn a_blob_rotated_out_during_the_copy_leaves_the_archive_and_a_later_put_never_enters() {
        let dir = data_dir("rotated");
        let mut s = Store::open(dir.join(DB_FILE)).unwrap().with_blob_quota(20);
        let old = s.put_blob(&[1; 10], "image/png").unwrap().id;
        let kept = s.put_blob(&[2; 10], "image/png").unwrap().id;
        let mut raced = false;
        let exported = export_racing(&dir, || {
            if !std::mem::replace(&mut raced, true) {
                s.put_blob(&[3; 10], "image/png").unwrap();
                assert!(s.blob(old).unwrap().is_none(), "the put evicted nothing");
            }
        })
        .unwrap();
        assert_eq!(exported.damaged, []);
        assert_eq!(exported.summary.blobs, 1);
        assert_eq!(archived(&dir), (vec![kept], 1));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_that_appears_under_the_target_name_during_the_export_is_kept() {
        let dir = data_dir("taken");
        let mut s = Store::open(dir.join(DB_FILE)).unwrap();
        s.put_blob(b"x", "image/png").unwrap();
        let refused = export_racing(&dir, || fs::write(dir.join("out"), b"theirs").unwrap());
        assert!(matches!(refused, Err(ArchiveError::Exists(_))));
        assert_eq!(fs::read(dir.join("out")).unwrap(), b"theirs");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn publishing_never_replaces_a_file_with_or_without_hard_links() {
        let dir = data_dir("publish");
        let (temp, dest) = (dir.join("temp"), dir.join("dest"));
        type Link = fn(&Path, &Path) -> io::Result<()>;
        let links: [Link; 2] = [
            |temp, dest| fs::hard_link(temp, dest),
            |_, _| Err(io::ErrorKind::Unsupported.into()),
        ];
        for link in links {
            fs::write(&temp, b"ours").unwrap();
            fs::write(&dest, b"theirs").unwrap();
            let refused = publish(&temp, &dest, link);
            assert!(matches!(refused, Err(ArchiveError::Exists(_))));
            assert_eq!(fs::read(&dest).unwrap(), b"theirs");
            fs::remove_file(&dest).unwrap();
            publish(&temp, &dest, link).unwrap();
            assert_eq!(fs::read(&dest).unwrap(), b"ours");
            fs::remove_file(&dest).unwrap();
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_snapshot_whose_open_ask_lost_its_blob_is_taken_again() {
        let dir = data_dir("retaken");
        let mut s = Store::open(dir.join(DB_FILE)).unwrap().with_blob_quota(10);
        let shown = s.put_blob(&[1; 10], "image/png").unwrap().id;
        push_showing(&mut s, "q1-1", shown);
        let newer = Arc::new(Mutex::new(None));
        let put = newer.clone();
        export_racing(&dir, || {
            put.lock().unwrap().get_or_insert_with(|| {
                s.withdraw(&eng(), "q1-1", 1, "moot").unwrap();
                s.put_blob(&[2; 10], "image/png").unwrap().id
            });
        })
        .unwrap();
        let newer = newer.lock().unwrap().unwrap();
        assert_eq!(archived(&dir), (vec![newer], 1));
        let status: String = open(&dir.join("out"))
            .unwrap()
            .query_row("select status from asks", [], |r| r.get(0))
            .unwrap();
        assert_eq!(status, "withdrawn", "an open ask without the blob it shows");
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The ask is in the snapshot, its text and file go while the copy runs: the archive is still one
    /// that imports, and the next sweep clears the ask there too.
    #[test]
    fn an_export_that_meets_an_expiry_is_whole_without_the_file() {
        let dir = data_dir("expiry");
        let clock = Arc::new(Mutex::new("2026-12-01T10:00:00.000Z"));
        let read = clock.clone();
        let mut s = Store::open(dir.join(DB_FILE)).unwrap();
        s = s.with_clock(move || read.lock().unwrap().to_string());
        let (old, kept) = (
            s.put_blob(b"old", "image/png").unwrap().id,
            s.put_blob(b"kept", "image/png").unwrap().id,
        );
        push_showing(&mut s, "old", old);
        push_showing(&mut s, "kept", kept);
        s.withdraw(&eng(), "old", 1, "moot").unwrap();
        *clock.lock().unwrap() = "2026-12-09T10:00:00.000Z";
        let exported = export_racing(&dir, || {
            s.expire().unwrap();
        })
        .unwrap();
        assert!(s.ask("old").unwrap().is_none(), "nothing expired");
        assert_eq!(exported.damaged, []);
        assert_eq!(archived(&dir), (vec![kept], 1));

        let to = dir.join("to");
        super::super::import(&to, 100, &dir.join("out")).unwrap();
        let mut restored = Store::open(to.join(DB_FILE)).unwrap();
        assert!(restored.ask("old").unwrap().is_some());
        restored = restored.with_clock(|| "2026-12-09T10:00:00.000Z".into());
        assert_eq!(restored.expire().unwrap(), ["old"]);
        assert_eq!(restored.blobs().unwrap().len(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_export_that_never_settles_gives_up_and_leaves_nothing() {
        let dir = data_dir("unsettled");
        let mut s = Store::open(dir.join(DB_FILE)).unwrap().with_blob_quota(10);
        let first = s.put_blob(&[0; 10], "image/png").unwrap().id;
        push_showing(&mut s, "q1-1", first);
        let mut n = 1;
        let refused = export_racing(&dir, || {
            s.withdraw(&eng(), &format!("q1-{n}"), 1, "moot").unwrap();
            n += 1;
            let blob = s.put_blob(&[0; 10], "image/png").unwrap().id;
            push_showing(&mut s, &format!("q1-{n}"), blob);
        });
        assert!(matches!(refused, Err(ArchiveError::Unsettled)));
        assert_eq!(n, 1 + MAX_SNAPSHOTS);
        let left: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| !n.starts_with(DB_FILE) && n != BLOBS_DIR)
            .collect();
        assert_eq!(left, Vec::<String>::new());
        fs::remove_dir_all(&dir).unwrap();
    }
}
