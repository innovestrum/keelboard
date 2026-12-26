//! The backups the board makes by itself (ADR-0013): one a day while something changes, each a whole
//! archive (ADR-0006), kept for a week.
//!
//! Nothing is remembered between rounds. What there is to do follows from the files in the directory
//! and the board's event log, so a stop, a kill or a day asleep needs no catching up.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};
use thiserror::Error;

use crate::archive::{self, ArchiveError, LastEvent};
use crate::blobs::BlobId;
use crate::config::{Config, DB_FILE};
use crate::store::{open_refs, SCHEMA_VERSION};

mod health;

pub use health::{Health, LastGood, State, Trouble, Why};

/// Where the backups go inside the data dir when no other place is configured.
pub const BACKUPS_DIR: &str = "backups";
/// How long a backup stays once a later one is there. Not counted from its own time: on a board that had
/// rested for a month, a wrong deletion would then take the only backup from before it along.
pub const KEPT_DAYS: u32 = 7;

/// Rounds in a row that couldn't look at the backups before the owner hears of it. The third comes two
/// hours after the first, when a backup would be late too.
const BLIND_ROUNDS: u32 = 3;

const PREFIX: &str = "board-";
const SUFFIX: &str = ".keelboard";
/// The time in a name: UTC, without the colons a Mac or Windows won't have in one. Such times sort as
/// text, so they are compared as text.
const STAMP: &str = "%Y%m%dT%H%M%SZ";
const STAMP_SHAPE: &[u8] = b"99999999T999999Z";

#[derive(Debug, Error)]
pub enum BackupError {
    /// Never created: where a disk or a folder should be mounted and isn't, the backups would land on
    /// the very disk they are meant to survive.
    #[error("{0} is not there: is it mounted? The board doesn't create KEELBOARD_BACKUP_DIR")]
    NoTarget(PathBuf),
    #[error("{path}: {source}")]
    Target { path: PathBuf, source: io::Error },
    #[error(transparent)]
    Archive(#[from] ArchiveError),
    #[error("the clock is outside the years 1970 to 9999")]
    Clock,
}

impl From<rusqlite::Error> for BackupError {
    fn from(e: rusqlite::Error) -> Self {
        BackupError::Archive(e.into())
    }
}

pub type Result<T> = std::result::Result<T, BackupError>;

type Clock = Box<dyn Fn() -> SystemTime + Send>;

pub struct Backups {
    data_dir: PathBuf,
    dir: PathBuf,
    /// The directory inside the data dir, which the board may create.
    own_dir: bool,
    clock: Clock,
    /// The backups this process has read in full in the last day, and when.
    checked: HashMap<PathBuf, String>,
    found: Found,
    /// The last rounds, in a row, that failed before they saw the backups.
    blind: u32,
}

/// What the last round saw, as far as it got.
#[derive(Default)]
struct Found {
    /// Kept while the folder is gone.
    last_good: LastGood,
    newest_damaged: bool,
    /// `None` if the round failed before it could tell.
    late: Option<bool>,
}

/// The moments a round compares names with.
struct Times {
    now: String,
    hour_ago: String,
    hour_ahead: String,
    day_ago: String,
    kept_since: String,
    /// A working board has backed up what happened before `late_event` unless its last backup is from
    /// after `late_backup`: a day apart, and up to an hour until the next round. The rest is slack.
    late_event: String,
    late_backup: String,
}

/// The files with a backup's name that are none of this board's, and why.
type Others = Vec<(PathBuf, NotOurs)>;

#[derive(Debug)]
enum NotOurs {
    /// Of another board, or from before a restore.
    History,
    Unreadable(ArchiveError),
}

/// A backup of this board: its log ends with an event this board has at the same place.
struct Backup {
    path: PathBuf,
    /// When it was made, by its name.
    stamp: String,
    seq: i64,
    blobs: HashSet<BlobId>,
}

/// The board as a round finds it.
struct Live {
    conn: Connection,
    /// Its last event, 0 before the first.
    seq: i64,
    /// The files a backup made now would hold.
    blobs: HashSet<BlobId>,
    /// Files the board lists whose bytes are missing or cut short: no new backup has them.
    damaged: HashSet<BlobId>,
    /// Files that an open ask or a draft names and the board doesn't list. It forgets one that is missing
    /// at the next start. Rotation can have taken one too, before its ask was reopened.
    unknown: HashSet<BlobId>,
}

impl Backups {
    pub fn new(config: &Config) -> Self {
        let own = config.data_dir.join(BACKUPS_DIR);
        Backups {
            data_dir: config.data_dir.clone(),
            own_dir: config.backup_dir.is_none(),
            dir: config.backup_dir.clone().unwrap_or(own),
            clock: Box::new(SystemTime::now),
            checked: HashMap::new(),
            found: Found::default(),
            blind: 0,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_clock(mut self, clock: impl Fn() -> SystemTime + Send + 'static) -> Self {
        self.clock = Box::new(clock);
        self
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Removes the backups whose time is over, then makes a new one if it is time for that. In this
    /// order a full target can free itself. None is removed unless another one can be restored. Says on
    /// stdout what it made.
    pub fn round(&mut self) -> Result<()> {
        self.found.late = None;
        self.blind = self.blind.saturating_add(1);
        self.found.newest_damaged = false;
        self.prepare_dir()?;
        let live = self.live()?;
        let times = self.times(&live.conn)?;
        let own = self.data_dir.join(BACKUPS_DIR);
        for dir in [&self.dir, &own] {
            clear_halves(dir, &names(dir).unwrap_or_default(), &times);
        }
        let (mine, others) = self.sorted(&self.dir, &live)?;
        let newest = self.newest_sound(&mine, &times);
        self.look(&live, &mine, newest, &others, &times)?;
        if let Some(newest) = newest {
            let (before, after) = (&mine[..newest], &mine[newest + 1..]);
            let newest = &mine[newest];
            self.remove_old(before.iter().chain(after), &mine, &times);
            if !self.own_dir {
                self.clear_former(&own, newest, &mine, &live, &times);
            }
            let recent = before.iter().any(|b| times.within_a_day(&b.stamp));
            let recent = recent || times.within_a_day(&newest.stamp);
            // A damaged one is made up for at once, not a day after the one before it.
            if !newest.is_behind(&live) || (recent && !self.found.newest_damaged) {
                return Ok(());
            }
        }
        self.make(&live, &times)
    }

    /// Notes what [`Backups::health`] needs. `newest` is the place of the newest good one in `mine`.
    fn look(
        &mut self,
        live: &Live,
        mine: &[Backup],
        newest: Option<usize>,
        others: &Others,
        times: &Times,
    ) -> Result<()> {
        let (good, damaged) = mine.split_at(newest.map_or(0, |i| i + 1));
        let newest = good.last();
        let since = newest.map_or("", |b| &b.stamp);
        // A build that is too old for a file says nothing about the file.
        let unreadable = others.iter().any(|(path, why)| {
            matches!(why, NotOurs::Unreadable(e) if !matches!(e, ArchiveError::NewerSchema { .. }))
                && stamp_in(path).is_some_and(|s| s > since && s <= &*times.now)
        });
        self.found = Found {
            last_good: newest.map_or(LastGood::None, |b| times.made_at(&b.stamp)),
            newest_damaged: unreadable || !damaged.is_empty(),
            late: Some(is_late(
                &live.conn,
                newest.map_or(0, |b| b.seq),
                good,
                times,
            )?),
        };
        // Only now: each step before this can fail in every round.
        self.blind = 0;
        Ok(())
    }

    /// How the backups stand after `round`. `None` when that changes nothing yet: it failed, but the next
    /// one may well work before a backup is late. That is no longer enough once the owner has been told,
    /// which `told` says.
    pub fn health(&self, round: &Result<()>, told: bool) -> Option<Health> {
        let Err(failure) = round else {
            return Some(Health {
                state: State::Working,
                last_good: self.found.last_good.clone(),
                trouble: None,
            });
        };
        let why = Why::of(failure);
        let late = self.found.late.unwrap_or(self.blind >= BLIND_ROUNDS);
        let late = late || self.found.newest_damaged;
        (told || late || why.needs_the_owner()).then(|| self.stopped(why))
    }

    /// What to say of the next round if it doesn't end.
    pub(crate) fn stuck(&self) -> Health {
        self.stopped(Why::Stuck)
    }

    fn stopped(&self, why: Why) -> Health {
        Health {
            state: State::Stopped,
            last_good: self.found.last_good.clone(),
            trouble: Some(Trouble {
                why,
                newest_damaged: self.found.newest_damaged,
                own_disk: self.own_dir,
            }),
        }
    }

    /// Removes from `own` what was made before another directory was configured; nothing else ever would.
    /// It may be the same directory under another name, hence not the file named like `newest`.
    fn clear_former(
        &mut self,
        own: &Path,
        newest: &Backup,
        mine: &[Backup],
        live: &Live,
        times: &Times,
    ) {
        match self.sorted(own, live) {
            Ok((left, _)) => {
                let name = newest.path.file_name();
                let superseded = |b: &&Backup| b.seq <= newest.seq && b.path.file_name() != name;
                self.remove_old(left.iter().filter(superseded), mine, times);
            }
            Err(e) => eprintln!("keelboard: removing old backups: {e}"),
        }
    }

    /// Before a start that would migrate the database, which no older build can open afterwards: makes a
    /// backup, however recent the last one is, unless that already has everything.
    pub fn before_migration(&mut self) -> Result<()> {
        if !self.data_dir.join(DB_FILE).is_file() {
            return Ok(());
        }
        let schema = archive::open(&self.data_dir.join(DB_FILE))
            .and_then(|db| db.pragma_query_value(None, "user_version", |r| r.get(0)));
        // One that can't be read isn't migrated either: opening the store says what is wrong with it.
        if !schema.is_ok_and(|found: i64| (1..SCHEMA_VERSION).contains(&found)) {
            return Ok(());
        }
        self.prepare_dir()?;
        let live = self.live()?;
        let times = self.times(&live.conn)?;
        let (mine, _) = self.sorted(&self.dir, &live)?;
        let newest = self.newest_sound(&mine, &times).map(|i| &mine[i]);
        match newest {
            Some(b) if !b.is_behind(&live) => Ok(()),
            _ => self.make(&live, &times),
        }
    }

    /// What is in the directory, and whether the board is keeping up. Reads the newest backup in full.
    pub fn list(&mut self) -> Result<Listing> {
        let live = self.live()?;
        let times = self.times(&live.conn)?;
        let (mut mine, others) = self.sorted(&self.dir, &live)?;
        let sound = self.newest_sound(&mine, &times).map_or(0, |i| i + 1);
        let damaged = mine.split_off(sound);
        let saved = mine.last().map_or(0, |b| b.seq);
        let unsaved = "select count(*) from events where seq > ?1";
        let holder = |id: &BlobId| {
            let holder = mine.iter().rfind(|b| b.blobs.contains(id));
            (*id, holder.map(|b| b.path.clone()))
        };
        let unknown = live.unknown.iter().map(holder).filter(|(_, p)| p.is_some());
        Ok(Listing {
            dir: self.dir.clone(),
            unsaved: live.conn.query_row(unsaved, [saved], |r| r.get(0))?,
            late: is_late(&live.conn, saved, &mine, &times)?,
            // An unknown one that no backup has may never have been there.
            files: live.damaged.iter().map(holder).chain(unknown).collect(),
            mine: mine.into_iter().map(|b| (b.path, b.seq)).collect(),
            damaged: damaged.into_iter().map(|b| b.path).collect(),
            others,
        })
    }

    /// The place in `mine` of the newest backup that could be restored. What comes after it counts as no
    /// backup.
    fn newest_sound(&mut self, mine: &[Backup], times: &Times) -> Option<usize> {
        mine.iter().rposition(|b| self.is_sound(b, times))
    }

    /// Read in full once a day, however well it was written: a disk can lose it later.
    fn is_sound(&mut self, backup: &Backup, times: &Times) -> bool {
        self.checked.retain(|_, at| times.within_a_day(at));
        if self.checked.contains_key(&backup.path) {
            return true;
        }
        if let Err(e) = archive::check(&backup.path) {
            let path = backup.path.display();
            eprintln!("keelboard: the backup {path} can't be restored: {e}");
            return false;
        }
        self.checked.insert(backup.path.clone(), times.now.clone());
        true
    }

    /// Removes those of `backups` that a later one in `mine` has made up for since [`KEPT_DAYS`]. That one
    /// has to be good too, or a damaged one would let the only backup from before a mistake go. The caller
    /// spares the newest good one. A clock that was ahead keeps none: a later one with the right time
    /// counts.
    fn remove_old<'a>(
        &mut self,
        backups: impl Iterator<Item = &'a Backup>,
        mine: &[Backup],
        times: &Times,
    ) {
        for backup in backups {
            let mut later = mine
                .iter()
                .filter(|l| l.knows() > backup.knows() && l.stamp < times.kept_since);
            if !later.any(|l| self.is_sound(l, times)) {
                continue;
            }
            match fs::remove_file(&backup.path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => eprintln!(
                    "keelboard: removing the old backup {}: {e}",
                    backup.path.display()
                ),
                _ => {}
            }
        }
    }

    fn make(&mut self, live: &Live, times: &Times) -> Result<()> {
        // Files alone are nothing to back up yet: they wait for the first ask that names them.
        if live.seq == 0 {
            return Ok(());
        }
        let path = self.dir.join(format!("{PREFIX}{}{SUFFIX}", times.now));
        let made = archive::export_backup(&self.data_dir, &path)?;
        made.warn_of_damaged(&self.data_dir);
        println!(
            "keelboard: backed up to {}: {}",
            path.display(),
            made.summary
        );
        self.checked.insert(path, times.now.clone());
        self.found = Found {
            last_good: times.made_at(&times.now),
            newest_damaged: false,
            late: Some(false),
        };
        Ok(())
    }

    fn live(&self) -> Result<Live> {
        let db = self.data_dir.join(DB_FILE);
        if !db.is_file() {
            return Err(ArchiveError::NoBoard(self.data_dir.clone()).into());
        }
        let conn = archive::open(&db)?;
        let seq = "select coalesce(max(seq), 0) from events";
        let seq = conn.query_row(seq, [], |r| r.get(0))?;
        let (blobs, damaged) = archive::listed_blobs(&conn, &self.data_dir)?;
        let mut unknown = open_refs(&conn).map_err(ArchiveError::from)?;
        unknown.retain(|id| !blobs.contains(id) && !damaged.contains(id));
        Ok(Live {
            conn,
            seq,
            blobs,
            damaged,
            unknown,
        })
    }

    fn prepare_dir(&self) -> Result<()> {
        if self.dir.is_dir() {
            return Ok(());
        }
        if !self.own_dir {
            return Err(BackupError::NoTarget(self.dir.clone()));
        }
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&self.dir).map_err(|e| self.failed(e))
    }

    fn is_configured(&self, dir: &Path) -> bool {
        !self.own_dir && self.dir == dir
    }

    fn failed(&self, source: io::Error) -> BackupError {
        BackupError::Target {
            path: self.dir.clone(),
            source,
        }
    }

    fn times(&self, live: &Connection) -> Result<Times> {
        let since = (self.clock)().duration_since(UNIX_EPOCH).ok();
        let now = since
            .and_then(|t| i64::try_from(t.as_secs()).ok())
            .ok_or(BackupError::Clock)?;
        let ago = |shift: &str| {
            let sql = "select strftime(?1, ?2, 'unixepoch', ?3)";
            live.query_row(sql, params![STAMP, now, shift], |r| {
                r.get::<_, Option<String>>(0)
            })?
            .ok_or(BackupError::Clock)
        };
        Ok(Times {
            now: ago("0 days")?,
            hour_ago: ago("-1 hours")?,
            hour_ahead: ago("1 hours")?,
            day_ago: ago("-1 days")?,
            kept_since: ago(&format!("-{KEPT_DAYS} days"))?,
            late_event: ago("-2 hours")?,
            late_backup: ago("-26 hours")?,
        })
    }

    /// This board's backups, the one that knows most last, and the other files with a backup's name.
    fn sorted(&self, dir: &Path, live: &Live) -> Result<(Vec<Backup>, Others)> {
        let (mut mine, mut others) = (Vec::new(), Vec::new());
        let names = match names(dir) {
            // Ours to create, and not needed yet.
            Err(e) if e.kind() == io::ErrorKind::NotFound && !self.is_configured(dir) => Vec::new(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(BackupError::NoTarget(dir.to_owned()))
            }
            names => names.map_err(|source| BackupError::Target {
                path: dir.to_owned(),
                source,
            })?,
        };
        for name in names {
            let Some((stamp, SUFFIX)) = stamp_of(&name) else {
                continue;
            };
            let path = dir.join(&name);
            match archive::peek(&path) {
                Ok((Some(last), blobs)) if has_event(&live.conn, &last)? => mine.push(Backup {
                    path,
                    stamp: stamp.into(),
                    seq: last.seq,
                    blobs,
                }),
                Ok(_) => others.push((path, NotOurs::History)),
                Err(e) => others.push((path, NotOurs::Unreadable(e))),
            }
        }
        // By what they know, not by their names: a clock can be wrong.
        mine.sort_by(|a, b| a.knows().cmp(&b.knows()));
        Ok((mine, others))
    }
}

impl Times {
    /// A time that is still to come was written by a wrong clock and is no recent one.
    fn within_a_day(&self, stamp: &str) -> bool {
        stamp > &*self.day_ago && stamp <= &*self.now
    }

    /// The time in a name, as the rest of the board writes one.
    fn made_at(&self, stamp: &str) -> LastGood {
        if stamp > &*self.now {
            return LastGood::Unknown;
        }
        let part = |range| stamp.get(range).unwrap_or_default();
        let (date, time) = (
            [part(0..4), part(4..6), part(6..8)],
            [part(9..11), part(11..13), part(13..15)],
        );
        LastGood::At(format!("{}T{}Z", date.join("-"), time.join(":")))
    }
}

impl fmt::Display for NotOurs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotOurs::History => write!(f, "of another board, or from before a restore"),
            NotOurs::Unreadable(e) => write!(f, "can't be read: {e}"),
        }
    }
}

impl Backup {
    /// Which of two backups comes later: by the board's log, and by the time only where that is the same.
    fn knows(&self) -> (i64, &str) {
        (self.seq, &self.stamp)
    }

    /// A backup made now would differ. Every change of an ask or an answer is an event; files come and go
    /// without one.
    fn is_behind(&self, live: &Live) -> bool {
        live.seq != self.seq || live.blobs != self.blobs
    }
}

/// The files in `dir`, by name.
fn names(dir: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type().is_ok_and(|t| t.is_file()) {
            names.extend(entry.file_name().into_string());
        }
    }
    names.sort_unstable();
    Ok(names)
}

/// Removes what a kill left of a backup. One of the last hour may be another process at work, whose
/// clock may be a little ahead; if it still is after that, it fails and says so.
fn clear_halves(dir: &Path, names: &[String], times: &Times) {
    for name in names {
        let stamp = name.strip_prefix('.').and_then(|n| {
            let (stamp, rest) = stamp_of(n)?;
            rest.starts_with(SUFFIX).then_some(stamp)
        });
        if stamp.is_some_and(|s| s < &*times.hour_ago || s > &*times.hour_ahead) {
            let _ = fs::remove_file(dir.join(name));
        }
    }
}

fn is_late(live: &Connection, saved: i64, mine: &[Backup], times: &Times) -> Result<bool> {
    let sql = "select exists(select 1 from events where seq > ?1 and strftime(?2, at) < ?3)";
    let waits: bool = live.query_row(sql, params![saved, STAMP, times.late_event], |r| r.get(0))?;
    let recent = |b: &Backup| b.stamp > times.late_backup && b.stamp <= times.now;
    Ok(waits && !mine.iter().any(recent))
}

/// The log only ever grows, so a board that has the last event of a backup has all of it.
fn has_event(live: &Connection, event: &LastEvent) -> Result<bool> {
    Ok(live.query_row(
        "select exists(select 1 from events where seq = ?1 and at = ?2 and kind = ?3 and subject is ?4)",
        params![event.seq, event.at, event.kind, event.subject],
        |r| r.get(0),
    )?)
}

/// The time in a backup's name, and what follows it.
fn stamp_of(name: &str) -> Option<(&str, &str)> {
    let (stamp, rest) = name
        .strip_prefix(PREFIX)?
        .split_at_checked(STAMP_SHAPE.len())?;
    let fits = stamp.bytes().zip(STAMP_SHAPE).all(|(b, want)| match want {
        b'9' => b.is_ascii_digit(),
        _ => b == *want,
    });
    fits.then_some((stamp, rest))
}

fn stamp_in(path: &Path) -> Option<&str> {
    let name = path.file_name()?.to_str()?;
    stamp_of(name).map(|(stamp, _)| stamp)
}

/// What `keelboard backups` shows.
#[derive(Debug)]
pub struct Listing {
    dir: PathBuf,
    /// Oldest first, with the last event each one has.
    mine: Vec<(PathBuf, i64)>,
    /// This board's too, but no import would take them.
    damaged: Vec<PathBuf>,
    others: Others,
    /// The files that are damaged on the board, each with the newest backup that has it whole.
    files: Vec<(BlobId, Option<PathBuf>)>,
    unsaved: i64,
    late: bool,
}

impl Listing {
    /// The board should have made a backup by now and hasn't.
    pub fn is_late(&self) -> bool {
        self.late
    }

    /// The board has files that no new backup can take.
    pub fn has_damaged_files(&self) -> bool {
        !self.files.is_empty()
    }
}

impl fmt::Display for Listing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = |path: &Path| {
            let name = path.file_name().unwrap_or_default();
            name.to_string_lossy().into_owned()
        };
        writeln!(f, "{}", self.dir.display())?;
        for (path, seq) in &self.mine {
            writeln!(f, "{}\tcursor {seq}", name(path))?;
        }
        for path in &self.damaged {
            writeln!(f, "{}\tdamaged, can't be restored", name(path))?;
        }
        for (path, why) in &self.others {
            writeln!(f, "{}\t{why}; the board never removes it", name(path))?;
        }
        for (id, path) in &self.files {
            let path = path.as_deref();
            let holder = path.map_or("no backup here has it".into(), |p| {
                format!("{} still has it", name(p))
            });
            writeln!(f, "file {id} is missing or damaged on the board, {holder}")?;
        }
        match (self.unsaved, self.mine.is_empty()) {
            (0, true) => write!(f, "nothing to back up yet"),
            (0, false) => write!(
                f,
                "the last one has every ask and answer, and was read back just now"
            ),
            (n, true) => write!(f, "no backup of the {n} events on the board"),
            (n, false) => write!(
                f,
                "{n} events since the last one, which was read back just now"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use serde_json::json;

    use super::*;
    use crate::store::proposals::NewTemplate;
    use crate::{BlobId, Language, Role, Store};

    const HOUR: u64 = 3600;
    const DAY: u64 = 24 * HOUR;
    /// 2026-12-22T00:00:00Z.
    const START: u64 = 1_797_897_600;

    /// A board, its backups and the time both go by.
    struct Bench {
        root: PathBuf,
        store: Store,
        backups: Backups,
        now: Arc<Mutex<u64>>,
        asks: u32,
    }

    impl Bench {
        fn new() -> Self {
            Self::with_target(None)
        }

        fn with_target(target: Option<&str>) -> Self {
            static N: AtomicU32 = AtomicU32::new(0);
            let n = N.fetch_add(1, Ordering::SeqCst);
            let root = format!("keelboard-backup-{}-{n}", std::process::id());
            let root = std::env::temp_dir().join(root);
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(root.join("data")).unwrap();
            let config = Config {
                data_dir: root.join("data"),
                backup_dir: target.map(|t| root.join(t)),
                ..Config::default()
            };
            let now = Arc::new(Mutex::new(START));
            let mut bench = Bench {
                store: Store::open(config.db_path()).unwrap(),
                backups: Backups::new(&config),
                root,
                now,
                asks: 0,
            };
            bench.backups.clock = bench.clock();
            bench
        }

        fn clock(&self) -> Clock {
            let now = Arc::clone(&self.now);
            Box::new(move || UNIX_EPOCH + Duration::from_secs(*now.lock().unwrap()))
        }

        fn at(&self, secs: u64) {
            *self.now.lock().unwrap() = secs;
        }

        /// Something new on the board.
        fn change(&mut self) {
            self.asks += 1;
            let id = format!("q{}", self.asks);
            self.push(&id, None);
        }

        fn push(&mut self, id: &str, file: Option<BlobId>) {
            let mut ask = json!({
                "title": "t", "question": "q", "status": "open",
                "createdAt": "2026-12-22T00:00:00Z", "role": "ops"
            });
            if let Some(file) = file {
                ask["files"] = json!([{ "name": "x", "url": file.url() }]);
            }
            self.store.push(&ops(), id, ask, None).unwrap();
        }

        fn round(&mut self) {
            self.backups.round().unwrap();
        }

        fn files(&self) -> Vec<String> {
            names(&self.backups.dir).unwrap_or_default()
        }

        /// The stamps of the backups, oldest name first.
        fn stamps(&self) -> Vec<String> {
            let files = self.files();
            let stamp = |n: &String| stamp_of(n).map(|(stamp, _)| stamp.to_owned());
            files.iter().filter_map(stamp).collect()
        }

        fn path(&self, stamp: &str) -> PathBuf {
            self.backups.dir.join(format!("{PREFIX}{stamp}{SUFFIX}"))
        }
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            if !std::thread::panicking() {
                let _ = fs::remove_dir_all(&self.root);
            }
        }
    }

    fn ops() -> Role {
        Role::new("ops").unwrap()
    }

    #[test]
    fn a_changing_board_is_backed_up_once_a_day_and_each_goes_a_week_after_the_next() {
        let mut b = Bench::new();
        b.round();
        assert_eq!(b.files(), [""; 0], "an empty board was backed up");
        for hour in (0..24 * 10).step_by(6) {
            b.at(START + hour * HOUR);
            b.change();
            b.round();
        }
        let days = ["24", "25", "26", "27", "28", "29", "30", "31"];
        let want = days.map(|d| format!("202612{d}T000000Z"));
        assert_eq!(b.stamps(), want, "it is the 31st, 18:00");
    }

    /// The text is gone from the board by the next backup, and from the backups a week after that.
    #[test]
    fn a_resting_board_makes_no_backup_and_keeps_the_newest() {
        let mut b = Bench::new();
        b.push("private", None);
        b.round();
        b.store.withdraw(&ops(), "private", 1, "moot").unwrap();
        b.store.delete_now("private").unwrap();
        for hour in (0..24 * 20).step_by(6) {
            b.at(START + hour * HOUR);
            b.round();
            let old = b.path("20261222T000000Z").exists();
            assert_eq!(old, hour <= 24 * 8, "hour {hour}");
        }
        assert_eq!(b.stamps(), ["20261223T000000Z"]);
    }

    /// Files come and go without an event.
    #[test]
    fn a_file_alone_is_a_change() {
        let mut b = Bench::new();
        b.change();
        b.round();
        b.store.put_blob(b"x", "image/png").unwrap();
        b.at(START + DAY);
        b.round();
        assert_eq!(b.stamps().len(), 2);
    }

    #[test]
    fn a_template_alone_is_a_change_and_a_backup_has_it() {
        let mut b = Bench::new();
        let html = "<title>x</title><script type=\"application/json\" id=\"example\">{}</script>";
        let new = NewTemplate {
            name: "x",
            html,
            ..NewTemplate::default()
        };
        let proposed = b.store.propose_template(&ops(), new, Language::English);
        assert_eq!(proposed.unwrap().version, 1);
        b.round();
        let backup = b.path(&b.stamps()[0]);
        let restored = b.root.join("restored");
        archive::import(&restored, u64::MAX, &backup).unwrap();
        let store = Store::open(restored.join(DB_FILE)).unwrap();
        assert_eq!(store.template(&ops(), "x", Some(1)).unwrap().version, 1);
    }

    #[test]
    fn after_weeks_without_a_backup_the_last_one_stays_a_week_beside_the_new_one() {
        let mut b = Bench::with_target(Some("target"));
        let target = b.root.join("target");
        fs::create_dir(&target).unwrap();
        for day in 0..3 {
            b.at(START + day * DAY);
            b.change();
            b.round();
        }
        b.change();
        b.at(START + 30 * DAY);
        b.round();
        let both = ["20261224T000000Z", "20270121T000000Z"];
        assert_eq!(b.stamps(), both);
        b.at(START + 37 * DAY);
        b.round();
        assert_eq!(b.stamps(), both);
        b.at(START + 37 * DAY + HOUR);
        b.round();
        assert_eq!(b.stamps(), both[1..]);
    }

    /// Whatever is in it: bytes that no longer are a database, a lost end, a file that opens and lost
    /// the bytes of a picture.
    #[test]
    fn a_damaged_newest_backup_counts_as_none() {
        let break_it: [fn(&Path); 3] = [
            |p| fs::write(p, b"no database").unwrap(),
            |p| {
                let bytes = fs::read(p).unwrap();
                fs::write(p, &bytes[..bytes.len() / 2]).unwrap();
            },
            |p| {
                let conn = Connection::open(p).unwrap();
                conn.execute("update blob_bytes set bytes = x'00'", [])
                    .unwrap();
            },
        ];
        for damage in break_it {
            let mut b = Bench::new();
            let file = b.store.put_blob(b"picture", "image/png").unwrap().id;
            b.push("shows", Some(file));
            b.round();
            b.change();
            b.at(START + 6 * DAY);
            b.round();
            let (old, newest) = (b.path("20261222T000000Z"), b.path("20261228T000000Z"));
            damage(&newest);

            // The damaged one doesn't make up for the old one, however long it is there.
            b.at(START + 14 * DAY);
            b.round();
            assert!(old.exists(), "the only good backup was removed");
            let made = b.path("20270105T000000Z");
            archive::check(&made).unwrap();
            b.at(START + 21 * DAY);
            b.round();
            assert!(old.exists(), "the damaged one let it go");
            b.at(START + 21 * DAY + HOUR);
            b.round();
            assert!(!old.exists());
            assert!(made.exists());
        }
    }

    /// A new volume that is given the old one's directory, and a board restored to an earlier point.
    #[test]
    fn backups_of_another_history_are_never_removed() {
        let mut old = Bench::with_target(Some("target"));
        fs::create_dir(old.root.join("target")).unwrap();
        old.change();
        old.round();
        old.at(START + DAY);
        old.change();
        old.round();
        let mut new = Bench::new();
        new.backups.dir = old.backups.dir.clone();
        new.backups.own_dir = false;
        for day in 2..12 {
            new.at(START + day * DAY);
            new.change();
            new.round();
        }
        let stamps = new.stamps();
        assert_eq!(stamps[..2], ["20261222T000000Z", "20261223T000000Z"]);
        assert_eq!(stamps.len(), 2 + 9);
        let listed = new.backups.list().unwrap().to_string();
        assert_eq!(listed.matches("another board").count(), 2, "{listed}");
    }

    #[test]
    fn a_clock_that_was_ahead_neither_stops_the_backups_nor_keeps_one_for_years() {
        let mut b = Bench::new();
        b.change();
        b.round();
        b.at(START + 4000 * DAY);
        b.change();
        b.round();
        let wrong = b.stamps().pop().unwrap();
        assert!(wrong.starts_with("2037"), "{wrong}");
        b.change();
        b.at(START + DAY);
        b.round();
        assert!(b.path("20261223T000000Z").exists(), "{:?}", b.files());
        for day in 2..10 {
            b.at(START + day * DAY);
            b.change();
            b.round();
        }
        assert!(!b.path(&wrong).exists());
        assert_eq!(b.stamps().len(), 9);
    }

    #[test]
    fn a_clock_that_was_set_back_makes_one_backup_a_day_and_the_newest_stays() {
        let mut b = Bench::new();
        for day in 0..3 {
            b.at(START + day * DAY);
            b.change();
            b.round();
        }
        for hour in 0..5 {
            b.at(hour * HOUR);
            b.change();
            b.round();
        }
        let stamps = b.stamps();
        assert_eq!(stamps.len(), 4, "{stamps:?}");
        assert_eq!(stamps[0], "19700101T000000Z");
        b.at(START + 3 * DAY);
        b.round();
        assert!(b.path("20261225T000000Z").exists());
    }

    #[test]
    fn a_target_that_is_gone_fails_the_round_is_not_created_and_works_again_once_it_is_back() {
        let mut b = Bench::with_target(Some("target"));
        let target = b.root.join("target");
        b.change();
        for _ in 0..2 {
            let failed = b.backups.round();
            assert!(
                matches!(failed, Err(BackupError::NoTarget(_))),
                "{failed:?}"
            );
            assert!(!target.exists());
        }
        fs::create_dir(&target).unwrap();
        b.round();
        assert_eq!(b.files().len(), 1);
        fs::remove_dir_all(&target).unwrap();
        b.at(START + DAY);
        assert!(matches!(b.backups.list(), Err(BackupError::NoTarget(_))));
        fs::create_dir(&target).unwrap();
        b.round();
        assert_eq!(b.files().len(), 1);
    }

    /// Runs a round and says how the backups stand after it, as the server does.
    fn health(b: &mut Bench, told: bool) -> Option<Health> {
        let round = b.backups.round();
        b.backups.health(&round, told)
    }

    fn at(time: &str) -> LastGood {
        LastGood::At(time.into())
    }

    fn working(last: &str) -> Option<Health> {
        Some(Health {
            state: State::Working,
            last_good: at(last),
            trouble: None,
        })
    }

    fn stopped(why: Why, newest_damaged: bool, last_good: LastGood) -> Option<Health> {
        let trouble = Trouble {
            why,
            newest_damaged,
            own_disk: false,
        };
        Some(Health {
            state: State::Stopped,
            last_good,
            trouble: Some(trouble),
        })
    }

    /// Its events carry the bench's time.
    fn timed(target: &str) -> Bench {
        let mut b = Bench::with_target(Some(target));
        let at = Arc::clone(&b.now);
        let clock = move || {
            let at = i64::try_from(*at.lock().unwrap()).unwrap();
            let sql = "select strftime('%Y-%m-%dT%H:%M:%fZ', ?1, 'unixepoch')";
            let conn = Connection::open_in_memory().unwrap();
            conn.query_row(sql, [at], |r| r.get(0)).unwrap()
        };
        let store = std::mem::replace(&mut b.store, Store::open_in_memory().unwrap());
        b.store = store.with_clock(clock);
        b
    }

    #[test]
    fn a_missing_target_is_told_at_once_with_the_last_good_backup_until_one_works() {
        let mut b = timed("target");
        let target = b.root.join("target");
        b.change();
        let unknown = stopped(Why::Missing, false, LastGood::Unknown);
        assert_eq!(health(&mut b, false), unknown);
        fs::create_dir(&target).unwrap();
        assert_eq!(health(&mut b, true), working("2026-12-22T00:00:00Z"));

        // Gone again: what was in it is still known, and it doesn't matter that nothing has changed.
        let away = b.root.join("away");
        fs::rename(&target, &away).unwrap();
        b.at(START + DAY);
        let known = stopped(Why::Missing, false, at("2026-12-22T00:00:00Z"));
        assert_eq!(health(&mut b, false), known);
        fs::rename(&away, &target).unwrap();
        assert_eq!(health(&mut b, true), working("2026-12-22T00:00:00Z"));
        b.change();
        assert_eq!(health(&mut b, false), working("2026-12-23T00:00:00Z"));
    }

    #[cfg(unix)]
    fn set_mode(dir: &Path, mode: u32) {
        let mode = std::os::unix::fs::PermissionsExt::from_mode(mode);
        fs::set_permissions(dir, mode).unwrap();
    }

    /// As on a disk that has gone read-only because it is dying: whatever the newest one has become.
    #[cfg(unix)]
    #[test]
    fn a_damaged_newest_backup_is_told_when_no_other_can_be_made() {
        let break_it: [fn(&Path); 2] = [
            |p| fs::write(p, b"no database").unwrap(),
            |p| {
                let conn = Connection::open(p).unwrap();
                conn.execute("update events set payload = 'no json'", [])
                    .unwrap();
            },
        ];
        for damage in break_it {
            let mut b = timed("target");
            let target = b.root.join("target");
            fs::create_dir(&target).unwrap();
            set_mode(&target, 0o500);
            assert!(health(&mut b, false).unwrap().trouble.is_none(), "empty");
            b.change();
            let none = stopped(Why::NotWritable, false, LastGood::None);
            assert_eq!(health(&mut b, false), none);
            set_mode(&target, 0o700);
            b.round();
            b.at(START + 2 * DAY);
            b.change();
            b.round();
            b.at(START + 3 * DAY);
            set_mode(&target, 0o500);
            assert!(health(&mut b, false).unwrap().trouble.is_none(), "rests");
            b.change();

            let newest = b.path("20261224T000000Z");
            let whole = fs::read(&newest).unwrap();
            set_mode(&target, 0o700);
            damage(&newest);
            set_mode(&target, 0o500);
            // As after a restart: this process has read it today.
            b.backups.checked.clear();
            b.at(START + 3 * DAY + HOUR);
            let told = stopped(Why::NotWritable, true, at("2026-12-22T00:00:00Z"));
            assert_eq!(health(&mut b, false), told);
            // It can be read again, as after a repair, and only the writing still fails.
            fs::write(&newest, whole).unwrap();
            let told = stopped(Why::NotWritable, false, at("2026-12-24T00:00:00Z"));
            assert_eq!(health(&mut b, false), told);
            set_mode(&target, 0o700);
            damage(&newest);
            b.backups.checked.clear();
            assert_eq!(health(&mut b, true), working("2026-12-25T01:00:00Z"));
        }
    }

    /// Two within a day come from an upgrade, or from two servers.
    #[test]
    fn a_damaged_newest_backup_is_made_up_for_within_its_day_and_only_once() {
        let mut b = timed("target");
        fs::create_dir(b.root.join("target")).unwrap();
        b.change();
        b.round();
        b.change();
        let (first, second) = (b.path("20261222T000000Z"), b.path("20261222T010000Z"));
        archive::export_backup(&b.root.join("data"), &second).unwrap();
        fs::write(&second, b"no database").unwrap();
        b.at(START + 2 * HOUR);
        assert_eq!(health(&mut b, false), working("2026-12-22T02:00:00Z"));
        for hour in 3..20 {
            b.at(START + hour * HOUR);
            b.change();
            assert_eq!(health(&mut b, false), working("2026-12-22T02:00:00Z"));
        }
        assert_eq!(b.stamps().len(), 3);
        assert!(first.exists());
    }

    #[test]
    fn a_failure_that_may_pass_is_told_only_once_a_backup_is_late() {
        let mut b = timed("target");
        let target = b.root.join("target");
        fs::create_dir(&target).unwrap();
        // The name of the next one is taken, by something that isn't a file.
        let block = |b: &Bench| {
            let secs = i64::try_from(*b.now.lock().unwrap()).unwrap();
            let conn = Connection::open_in_memory().unwrap();
            let sql = "select strftime(?1, ?2, 'unixepoch')";
            let stamp: String = conn
                .query_row(sql, params![STAMP, secs], |r| r.get(0))
                .unwrap();
            fs::create_dir(b.path(&stamp)).unwrap();
        };
        b.change();
        block(&b);
        assert_eq!(health(&mut b, false), None);
        b.at(START + HOUR);
        block(&b);
        assert_eq!(health(&mut b, false), None);
        // The page has a line already, so a new cause doesn't take it away.
        let told = stopped(Why::Failed, false, LastGood::None);
        assert_eq!(health(&mut b, true), told);
        b.at(START + 3 * HOUR);
        block(&b);
        assert_eq!(health(&mut b, false), told);
        b.at(START + 4 * HOUR);
        assert_eq!(health(&mut b, true), working("2026-12-22T04:00:00Z"));
        b.at(START + 1000 * HOUR);
        block(&b);
        let rests = health(&mut b, false);
        assert_eq!(rests, working("2026-12-22T04:00:00Z"), "nothing to back up");
    }

    /// The volume or a network folder fails a read, and nobody can say whether a backup is late.
    #[test]
    fn rounds_that_cannot_even_look_are_told_after_two_hours() {
        let mut b = timed("target");
        fs::create_dir(b.root.join("target")).unwrap();
        b.change();
        b.round();
        let (db, away) = (b.root.join("data").join(DB_FILE), b.root.join("away"));
        for _ in 0..2 {
            fs::rename(&db, &away).unwrap();
            assert_eq!(health(&mut b, false), None);
            assert_eq!(health(&mut b, false), None);
            fs::rename(&away, &db).unwrap();
            assert_eq!(health(&mut b, false), working("2026-12-22T00:00:00Z"));
        }
        fs::rename(&db, &away).unwrap();
        assert_eq!(health(&mut b, false), None);
        assert_eq!(health(&mut b, false), None);
        let told = stopped(Why::Failed, false, at("2026-12-22T00:00:00Z"));
        assert_eq!(health(&mut b, false), told);
    }

    /// As with a damaged page in the log's end: the files can be read, and still nobody can say.
    #[test]
    fn a_log_that_cannot_be_read_to_its_end_is_told_after_two_hours_too() {
        let mut b = timed("target");
        fs::create_dir(b.root.join("target")).unwrap();
        b.change();
        b.round();
        b.change();
        let raw = Connection::open(b.root.join("data").join(DB_FILE)).unwrap();
        raw.execute_batch(
            "alter table events rename to whole;
             create view events as select seq, kind, subject,
             case when seq > 1 then abs(min(seq, -9223372036854775807 - 1)) else at end as at from whole;",
        )
        .unwrap();
        b.at(START + DAY);
        for _ in 0..2 {
            let round = b.backups.round();
            assert!(round.is_err());
            assert_eq!(b.backups.health(&round, false), None);
        }
        let told = stopped(Why::Failed, false, at("2026-12-22T00:00:00Z"));
        assert_eq!(health(&mut b, false), told);
    }

    #[test]
    fn a_clock_set_back_is_no_trouble_and_its_times_are_not_repeated() {
        let mut b = timed("target");
        let target = b.root.join("target");
        fs::create_dir(&target).unwrap();
        b.change();
        b.at(START + 4000 * DAY);
        b.round();
        b.at(START);
        let unknown = Some(Health {
            state: State::Working,
            ..Health::default()
        });
        assert_eq!(health(&mut b, false), unknown);
        b.change();
        assert_eq!(health(&mut b, false), working("2026-12-22T00:00:00Z"));
        fs::remove_dir_all(&target).unwrap();
        b.at(0);
        let told = stopped(Why::Missing, false, at("2026-12-22T00:00:00Z"));
        assert_eq!(health(&mut b, false), told);
    }

    #[test]
    fn each_failure_of_the_target_is_named_and_the_boards_own_are_not() {
        let target = |kind: io::ErrorKind| BackupError::Target {
            path: "x".into(),
            source: kind.into(),
        };
        let file = |kind: io::ErrorKind| {
            BackupError::Archive(ArchiveError::File {
                path: "x".into(),
                source: kind.into(),
            })
        };
        let written = |kind: io::ErrorKind| BackupError::Archive(io::Error::from(kind).into());
        let full = rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_FULL);
        for (failure, why) in [
            (target(io::ErrorKind::PermissionDenied), Why::NotWritable),
            (file(io::ErrorKind::PermissionDenied), Why::NotWritable),
            (file(io::ErrorKind::ReadOnlyFilesystem), Why::NotWritable),
            (file(io::ErrorKind::StorageFull), Why::Full),
            (written(io::ErrorKind::StorageFull), Why::Full),
            (rusqlite::Error::SqliteFailure(full, None).into(), Why::Full),
            (file(io::ErrorKind::NotFound), Why::Missing),
            (written(io::ErrorKind::PermissionDenied), Why::Failed),
            (BackupError::Clock, Why::Failed),
        ] {
            assert_eq!(Why::of(&failure), why, "{failure}");
        }
    }

    #[test]
    fn what_a_kill_left_goes_after_an_hour_and_nothing_else_does() {
        let mut b = Bench::new();
        b.change();
        b.round();
        let half = ".board-20261221T225959Z.keelboard.1.tmp";
        let ahead = ".board-20991231T000000Z.keelboard.1.tmp";
        let kept = [
            ".board-20261221T233000Z.keelboard.1.tmp",
            ".board-20261222T003000Z.keelboard.1.tmp",
            ".mine.keelboard.1.tmp",
            "board-2026.keelboard",
            "board-20261221T000000Z.keelboard.txt",
            "before-the-move.keelboard",
        ];
        for name in kept.iter().chain([&half, &ahead]) {
            fs::write(b.backups.dir.join(name), b"x").unwrap();
        }
        b.at(START + 60);
        b.round();
        let files = b.files();
        assert_eq!(files.len(), kept.len() + 1, "{files:?}");
        assert!(kept.iter().all(|k| files.iter().any(|f| f == k)));
    }

    /// Two servers on one volume, and an owner who exports at the same moment.
    #[test]
    fn rounds_and_an_export_at_once_leave_whole_files_only() {
        let mut b = Bench::new();
        for _ in 0..50 {
            b.change();
        }
        b.store.put_blob(&[7; 1 << 20], "image/png").unwrap();
        fs::create_dir(&b.backups.dir).unwrap();
        let by_hand = b.root.join("by-hand");
        let config = Config {
            data_dir: b.root.join("data"),
            ..Config::default()
        };
        let made = std::thread::scope(|scope| {
            let rounds: Vec<_> = (0..4)
                .map(|i| {
                    let mut other = Backups::new(&config);
                    // The first two in the same second.
                    let now = START + u64::saturating_sub(i, 1);
                    other.clock = Box::new(move || UNIX_EPOCH + Duration::from_secs(now));
                    scope.spawn(move || other.round().is_ok())
                })
                .collect();
            archive::export(&config.data_dir, &by_hand).unwrap();
            let done = rounds.into_iter().map(|r| r.join().unwrap());
            done.filter(|ok| *ok).count()
        });
        assert!(made >= 1);
        let files = b.files();
        assert!(!files.is_empty());
        for name in &files {
            assert!(name.starts_with(PREFIX), "{files:?}");
            archive::check(&b.backups.dir.join(name)).unwrap();
        }
        archive::check(&by_hand).unwrap();
    }

    /// The only one from before is a month old, and has everything.
    #[test]
    fn the_backup_before_a_migration_stays_a_week_even_if_the_board_had_rested() {
        let mut b = Bench::new();
        b.change();
        b.round();
        let schema = |version: i64| {
            let db = Connection::open(b.root.join("data/board.db")).unwrap();
            db.pragma_update(None, "user_version", version).unwrap();
        };
        schema(SCHEMA_VERSION - 1);
        b.at(START + 30 * DAY);
        b.backups.before_migration().unwrap();
        schema(SCHEMA_VERSION);
        assert_eq!(b.stamps().len(), 1);
        let way_back = b.path("20261222T000000Z");
        for hour in (6..=24 * 9).step_by(6) {
            b.at(START + 30 * DAY + hour * HOUR);
            b.change();
            b.round();
            assert_eq!(way_back.exists(), hour <= 6 + 24 * 7, "hour {hour}");
        }
    }

    /// Every new backup goes without it, so there is a week to notice, as with anything else that is lost.
    #[test]
    fn a_damaged_picture_makes_one_more_backup_and_is_named_with_the_one_that_has_it() {
        let mut b = Bench::new();
        let file = b.store.put_blob(b"picture", "image/png").unwrap().id;
        b.push("shows", Some(file));
        b.round();
        assert!(!b.backups.list().unwrap().has_damaged_files());
        let on_disk = b.root.join("data/blobs").join(file.to_string());
        fs::write(&on_disk, b"pic").unwrap();
        for day in 1..=8 {
            b.at(START + day * DAY);
            b.round();
        }
        let whole = "20261222T000000Z";
        assert_eq!(
            b.stamps(),
            [whole, "20261223T000000Z"],
            "one a day for nothing"
        );
        let listing = b.backups.list().unwrap();
        assert!(listing.has_damaged_files());
        let said = format!(
            "file {file} is missing or damaged on the board, board-{whole}.keelboard still has it"
        );
        assert!(listing.to_string().contains(&said), "{listing}");
        b.at(START + 9 * DAY);
        b.round();
        let listing = b.backups.list().unwrap().to_string();
        assert!(listing.contains("no backup here has it"), "{listing}");
    }

    /// At a start the board forgets a file that is missing, but the ask still names it.
    #[test]
    fn a_deleted_picture_is_named_after_a_restart_too() {
        let mut b = Bench::new();
        let file = b.store.put_blob(b"picture", "image/png").unwrap().id;
        b.push("shows", Some(file));
        // Never on the board, so nothing is lost. A push refuses such an ask now, an older build took it.
        b.push("made-up", Some(file));
        let raw = Connection::open(b.root.join("data/board.db")).unwrap();
        let sql = "update asks set doc = replace(doc, ?1, ?2) where id = 'made-up'";
        raw.execute(sql, [file.to_string(), "0".repeat(32)])
            .unwrap();
        drop(raw);
        b.round();
        fs::remove_file(b.root.join("data/blobs").join(file.to_string())).unwrap();
        for _ in 0..2 {
            let listing = b.backups.list().unwrap();
            let said = format!("file {file} is missing or damaged on the board, board-");
            assert!(listing.to_string().contains(&said), "{listing}");
            assert_eq!(listing.files.len(), 1, "{listing}");
            assert!(listing.has_damaged_files());
            b.store = Store::open(b.root.join("data/board.db")).unwrap();
        }
    }

    /// The board can't tell from the names that both are one directory.
    #[cfg(unix)]
    #[test]
    fn the_default_place_under_another_name_keeps_its_newest() {
        let mut b = Bench::new();
        fs::create_dir(&b.backups.dir).unwrap();
        let alias = b.root.join("alias");
        std::os::unix::fs::symlink(&b.backups.dir, &alias).unwrap();
        b.backups.dir = alias;
        b.backups.own_dir = false;
        let file = b.store.put_blob(b"picture", "image/png").unwrap().id;
        b.push("shows", Some(file));
        b.round();
        for day in 1..20 {
            b.at(START + day * DAY);
            b.round();
        }
        let good = b.path("20261222T000000Z");
        assert_eq!(b.stamps().len(), 1);

        // A later one that is damaged makes up for nothing, there either.
        b.change();
        b.round();
        let conn = Connection::open(b.path("20270110T000000Z")).unwrap();
        conn.execute("update blob_bytes set bytes = x'00'", [])
            .unwrap();
        for hour in 0..3 {
            b.at(START + 30 * DAY + hour * HOUR);
            b.round();
            assert!(good.exists(), "hour {hour}");
        }
    }

    #[test]
    fn a_former_place_that_cannot_be_read_does_not_stop_the_backups() {
        let mut b = Bench::with_target(Some("target"));
        fs::create_dir(b.root.join("target")).unwrap();
        fs::write(b.root.join("data").join(BACKUPS_DIR), b"a file").unwrap();
        for day in 0..3 {
            b.at(START + day * DAY);
            b.change();
            b.round();
        }
        assert_eq!(b.stamps().len(), 3);
    }

    /// The owner mounts a folder later: the texts in the old place still go.
    #[test]
    fn backups_in_the_old_place_go_too_once_another_directory_is_set() {
        let mut b = Bench::new();
        b.change();
        b.round();
        let old = b.path("20261222T000000Z");
        b.backups.dir = b.root.join("folder");
        b.backups.own_dir = false;
        for day in 1..=11 {
            b.at(START + day * DAY);
            assert!(old.exists(), "day {day}");
            if day == 3 {
                fs::create_dir(&b.backups.dir).unwrap();
            }
            assert_eq!(b.backups.round().is_ok(), day >= 3, "day {day}");
        }
        assert!(!old.exists());
        assert_eq!(b.stamps(), ["20261225T000000Z"]);
    }

    #[test]
    fn a_file_with_an_endless_value_is_no_backup() {
        let mut b = Bench::new();
        b.change();
        b.round();
        for sql in [
            "update events set subject = printf('%.*c', 5000, 'x')",
            "insert into blobs values(printf('%.*c', 5000, 'x'), 'image/png', 0, '')",
        ] {
            let bad = b.path("20261222T000000Z");
            Connection::open(&bad).unwrap().execute(sql, []).unwrap();
            let refused = archive::peek(&bad).map(drop);
            assert!(
                matches!(refused, Err(ArchiveError::Damaged(_))),
                "{refused:?}"
            );
            fs::remove_file(bad).unwrap();
            b.round();
        }
    }

    #[test]
    fn the_list_tells_a_late_board_from_one_that_waits_for_its_round() {
        let mut b = timed("target");
        fs::create_dir(b.root.join("target")).unwrap();
        let late = |b: &mut Bench, secs: u64| {
            b.at(START + secs);
            b.backups.list().unwrap().is_late()
        };
        assert!(!late(&mut b, 0), "an empty board");
        b.change();
        assert!(!late(&mut b, HOUR));
        assert!(late(&mut b, 3 * HOUR), "no backup, two rounds later");
        b.round();
        b.change();
        assert!(!late(&mut b, 28 * HOUR));
        assert!(
            late(&mut b, 30 * HOUR),
            "the round of the next day never came"
        );
        b.round();
        assert!(!late(&mut b, 1000 * HOUR), "nothing has changed");
        b.change();
        assert!(!late(&mut b, 1001 * HOUR), "its round is still to come");
    }

    #[cfg(unix)]
    #[test]
    fn only_the_boards_user_can_read_a_backup() {
        use std::os::unix::fs::PermissionsExt;
        let mut b = Bench::new();
        b.change();
        b.round();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&b.backups.dir), 0o700);
        assert_eq!(mode(&b.path("20261222T000000Z")), 0o600);
    }
}
