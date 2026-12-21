//! The board's state: an append-only event log plus the `asks` and `answers` tables it projects to.
//! Every write appends its event and updates the projection in one transaction, so a reader never
//! sees one without the other. Refusals follow ADR-0117 in cruiso, whose page and skill this store replaces.
//! Blobs are the exception: attachments, not board state, so they stay out of the log; the ask that
//! names one is the event (ADR-0005).

use std::collections::HashSet;
use std::path::Path;
use std::sync::OnceLock;

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde_json::{json, Map, Value};

use crate::blobs::{self, Blob, BlobId, BlobMeta, DirVolume, MemVolume, Volume};
use crate::config::DEFAULT_BLOB_QUOTA;
use crate::error::{Error, Result};
use crate::model::{Actor, AnswerIn, Answered, Event, Role, Versioned};

/// The blob directory, next to the database file.
pub const BLOBS_DIR: &str = "blobs";
const QUESTION_SCHEMA: &str = include_str!("../schema/question.schema.json");

const MIGRATION_1: &str = "
create table events(
  seq integer primary key autoincrement,
  at text not null,
  actor text not null,
  kind text not null,
  subject text,
  coordinator text,
  payload text not null
);
create index events_subject on events(subject);
create table asks(
  id text primary key,
  coordinator text not null,
  issue integer not null,
  n integer not null,
  status text not null,
  version integer not null,
  doc text not null
);
create index asks_issue on asks(issue);
create table answers(
  id text primary key,
  version integer not null,
  doc text not null
);
";

const MIGRATION_2: &str = "
create table blobs(
  id text primary key,
  content_type text not null,
  size integer not null,
  stored_at text not null
);
";

/// Applied in order, each in its own transaction with the `user_version` it brings the database to.
const MIGRATIONS: [&str; 2] = [MIGRATION_1, MIGRATION_2];
pub(crate) const SCHEMA_VERSION: i64 = 2;

type Clock = Box<dyn Fn() -> String + Send>;

pub struct Store {
    conn: Connection,
    clock: Clock,
    volume: Box<dyn Volume>,
    blob_quota: u64,
}

fn now_utc() -> String {
    // A clock set before 1970 clamps to the epoch: a wrong timestamp beats a refused write.
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    format_rfc3339_millis(since.as_secs(), since.subsec_millis())
}

/// `YYYY-MM-DDTHH:MM:SS.mmmZ`, the exact shape asks and events have always carried.
fn format_rfc3339_millis(epoch_secs: u64, millis: u32) -> String {
    let (days, secs) = (epoch_secs / 86_400, epoch_secs % 86_400);
    let (y, m, d) = civil_from_days(days);
    let (hh, mm, ss) = (secs / 3600, secs % 3600 / 60, secs % 60);
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}.{millis:03}Z")
}

/// Days since 1970-01-01 to a proleptic Gregorian date (Howard Hinnant's `civil_from_days`,
/// unsigned because the input never precedes the epoch).
fn civil_from_days(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468; // shift the epoch to 0000-03-01
    let era = z / 146_097;
    let doe = z % 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365], March-based
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + u64::from(m <= 2);
    (y, m, d)
}

fn validator() -> &'static jsonschema::Validator {
    static V: OnceLock<jsonschema::Validator> = OnceLock::new();
    V.get_or_init(|| {
        let schema: Value = serde_json::from_str(QUESTION_SCHEMA).expect("embedded schema is JSON");
        jsonschema::validator_for(&schema).expect("embedded schema compiles")
    })
}

/// `q<issue>-<n>`, the id shape both coordinators already use.
fn parse_id(id: &str) -> Option<(i64, i64)> {
    let rest = id.strip_prefix('q')?;
    let (issue, n) = rest.split_once('-')?;
    let ok = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !ok(issue) || !ok(n) {
        return None;
    }
    Some((issue.parse().ok()?, n.parse().ok()?))
}

fn str_field<'a>(doc: &'a Value, key: &str) -> Option<&'a str> {
    doc.get(key).and_then(Value::as_str)
}

impl Store {
    /// The database at `path`, its blobs in [`BLOBS_DIR`] beside it.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        let dir = path.parent().unwrap_or(Path::new("")).join(BLOBS_DIR);
        Self::init(conn, Box::new(DirVolume::open(dir)?))
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?, Box::<MemVolume>::default())
    }

    fn init(mut conn: Connection, volume: Box<dyn Volume>) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        // SQLite waits for the write lock only at the start of a transaction: one that has read is
        // refused at once. Even a reader can hold that lock for a moment (ADR-0006).
        conn.set_transaction_behavior(TransactionBehavior::Immediate);
        migrate(&mut conn)?;
        let mut store = Store {
            conn,
            clock: Box::new(now_utc),
            volume,
            blob_quota: DEFAULT_BLOB_QUOTA,
        };
        store.recover_blobs()?;
        Ok(store)
    }

    /// Swaps the blob volume, reconciling it with the blob rows as `open` does: rows whose bytes the
    /// new volume lacks are dropped, so swap only to the volume a store's blobs live on (tests use it
    /// to inject a failing one).
    pub fn with_volume(mut self, volume: impl Volume + 'static) -> Result<Self> {
        self.volume = Box::new(volume);
        self.recover_blobs()?;
        Ok(self)
    }

    /// The bytes all blobs may take together; rotation keeps them under it.
    pub fn with_blob_quota(mut self, bytes: u64) -> Self {
        self.blob_quota = bytes;
        self
    }

    /// Tests pin the clock; production reads the system time in UTC.
    pub fn with_clock(mut self, clock: impl Fn() -> String + Send + 'static) -> Self {
        self.clock = Box::new(clock);
        self
    }

    fn now(&self) -> String {
        (self.clock)()
    }

    /// A round trip to SQLite, for the health check.
    pub fn ping(&self) -> Result<()> {
        self.conn.query_row("select 1", [], |_| Ok(()))?;
        Ok(())
    }

    /// Closes the connection and reports what a plain drop would swallow: on the last close SQLite
    /// checkpoints the WAL into the database and removes it.
    pub fn shutdown(self) -> Result<()> {
        self.conn.close().map_err(|(_, e)| Error::from(e))
    }

    // ---- reads ----

    pub fn ask(&self, id: &str) -> Result<Option<Versioned>> {
        read_ask(&self.conn, id)
    }

    pub fn answer(&self, id: &str) -> Result<Option<Versioned>> {
        read_answer(&self.conn, id)
    }

    /// Asks of one role (or all), optionally of one status. Removed asks are listed only when asked for by status.
    pub fn list(&self, role: Option<Role>, status: Option<&str>) -> Result<Vec<Versioned>> {
        let mut stmt = self.conn.prepare(
            "select id, version, doc from asks
             where (?1 is null or coordinator = ?1) and (?2 is null or status = ?2)
             order by issue, n",
        )?;
        let rows = stmt.query_map(params![role.map(Role::as_str), status], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        rows.map(|r| {
            let (id, version, doc) = r?;
            Ok(Versioned {
                id,
                version,
                doc: serde_json::from_str(&doc)?,
            })
        })
        .collect()
    }

    /// One more than any `n` the board holds for the issue, over both roles. A dropped ask's id comes back.
    pub fn next_id(&self, issue: i64) -> Result<String> {
        let max: Option<i64> =
            self.conn
                .query_row("select max(n) from asks where issue = ?1", [issue], |r| {
                    r.get(0)
                })?;
        Ok(format!("q{issue}-{}", max.unwrap_or(0) + 1))
    }

    /// Open asks of `role` carrying an answer given to them, oldest first.
    pub fn answered(&self, role: Role) -> Result<Vec<Answered>> {
        let mut out = Vec::new();
        for ask in self.list(Some(role), Some("open"))? {
            if let Some(answer) = self.answer(&ask.id)? {
                if str_field(&answer.doc, "for") == str_field(&ask.doc, "createdAt") {
                    out.push(Answered { ask, answer });
                }
            }
        }
        Ok(out)
    }

    pub fn events_since(&self, cursor: i64, limit: i64) -> Result<Vec<Event>> {
        let mut stmt = self.conn.prepare(
            "select seq, at, actor, kind, subject, coordinator, payload from events where seq > ?1 order by seq limit ?2",
        )?;
        let rows = stmt.query_map(params![cursor, limit], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, String>(6)?,
            ))
        })?;
        rows.map(|r| {
            let (seq, at, actor, kind, subject, coordinator, payload) = r?;
            Ok(Event {
                seq,
                at,
                actor,
                kind,
                subject,
                coordinator,
                payload: serde_json::from_str(&payload)?,
            })
        })
        .collect()
    }

    // ---- coordinator writes ----

    /// Puts an ask on the board. A new id needs no version; an existing one must name the version it read,
    /// and a re-push keeps `createdAt` (it fixes a typo in place; a changed ask is a new id).
    pub fn push(
        &mut self,
        role: Role,
        id: &str,
        doc: Value,
        if_version: Option<i64>,
    ) -> Result<Versioned> {
        let (issue, n) =
            parse_id(id).ok_or_else(|| Error::Invalid(format!("id {id} is not q<issue>-<n>")))?;
        let errors: Vec<String> = validator()
            .iter_errors(&doc)
            .map(|e| format!("{} at {}", e, e.instance_path()))
            .collect();
        if !errors.is_empty() {
            return Err(Error::Invalid(errors.join("; ")));
        }
        if doc.get("issue").and_then(Value::as_i64) != Some(issue) {
            return Err(Error::Invalid(format!(
                "id {id} names issue {issue}, the doc another"
            )));
        }
        let owner = Role::from_doc(str_field(&doc, "coordinator"));
        if owner != role {
            return Err(Error::WrongRole {
                id: id.into(),
                owner: owner.as_str().into(),
                caller: role.as_str().into(),
            });
        }
        if str_field(&doc, "status") != Some("open") {
            return Err(Error::Invalid("a pushed ask is open".into()));
        }
        let now = self.now();
        let tx = self.conn.transaction()?;
        let version = match read_ask(&tx, id)? {
            None => 1,
            Some(live) => {
                let given = if_version.ok_or(Error::VersionRequired {
                    id: id.into(),
                    current: live.version,
                })?;
                check_owner(id, &live, role)?;
                if given != live.version {
                    return Err(Error::Conflict {
                        id: id.into(),
                        current: live.version,
                        given,
                    });
                }
                if live.doc.get("removedAt").is_some() {
                    return Err(Error::Removed(id.into()));
                }
                let status = str_field(&live.doc, "status").unwrap_or_default();
                if status != "open" {
                    return Err(Error::NotOpen {
                        id: id.into(),
                        status: status.into(),
                    });
                }
                if str_field(&live.doc, "createdAt") != str_field(&doc, "createdAt") {
                    return Err(Error::CreatedAtChanged(id.into()));
                }
                live.version + 1
            }
        };
        tx.execute(
            "insert into asks(id, coordinator, issue, n, status, version, doc) values(?1, ?2, ?3, ?4, 'open', ?5, ?6)
             on conflict(id) do update set status = 'open', version = ?5, doc = ?6",
            params![id, role.as_str(), issue, n, version, doc.to_string()],
        )?;
        append(
            &tx,
            &now,
            Actor::Coordinator(role),
            "ask.pushed",
            Some(id),
            Some(role),
            json!({ "version": version }),
        )?;
        tx.commit()?;
        Ok(Versioned {
            id: id.into(),
            version,
            doc,
        })
    }

    /// Freezes the ask while its coordinator records the decision: the page takes no new answer.
    pub fn close(&mut self, role: Role, id: &str, if_version: i64) -> Result<Versioned> {
        let now = self.now();
        let tx = self.conn.transaction()?;
        let live = read_ask(&tx, id)?.ok_or_else(|| Error::NotFound(id.into()))?;
        check_owner(id, &live, role)?;
        if live.doc.get("removedAt").is_some() {
            return Err(Error::Removed(id.into()));
        }
        if if_version != live.version {
            return Err(Error::Conflict {
                id: id.into(),
                current: live.version,
                given: if_version,
            });
        }
        let mut doc = live.doc;
        merge(&mut doc, json!({ "status": "closed", "closedAt": now }));
        let version = write_ask(&tx, id, &doc, live.version)?;
        append(
            &tx,
            &now,
            Actor::Coordinator(role),
            "ask.closed",
            Some(id),
            Some(role),
            json!({ "version": version }),
        )?;
        tx.commit()?;
        Ok(Versioned {
            id: id.into(),
            version,
            doc,
        })
    }

    /// Deletes an ask and its answer once the decision line is on the issue. Both versions must be the ones read:
    /// an answer that moved after the read gets its own decision line first.
    pub fn drop_ask(
        &mut self,
        role: Role,
        id: &str,
        ask_version: i64,
        answer_version: Option<i64>,
    ) -> Result<()> {
        let now = self.now();
        let tx = self.conn.transaction()?;
        let live = read_ask(&tx, id)?.ok_or_else(|| Error::NotFound(id.into()))?;
        check_owner(id, &live, role)?;
        if ask_version != live.version {
            return Err(Error::Conflict {
                id: id.into(),
                current: live.version,
                given: ask_version,
            });
        }
        let answer = read_answer(&tx, id)?.map(|a| a.version);
        if answer != answer_version {
            return Err(Error::AnswerMoved {
                id: id.into(),
                current: answer,
                given: answer_version,
            });
        }
        tx.execute("delete from answers where id = ?1", [id])?;
        tx.execute("delete from asks where id = ?1", [id])?;
        append(
            &tx,
            &now,
            Actor::Coordinator(role),
            "ask.dropped",
            Some(id),
            Some(role),
            json!({}),
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Drops every ask `role` left on a closed issue. The other role's stay.
    pub fn prune(&mut self, role: Role, issue: i64) -> Result<Vec<String>> {
        let ids: Vec<(String, i64)> = {
            let mut stmt = self
                .conn
                .prepare("select id, version from asks where issue = ?1 and coordinator = ?2")?;
            let rows = stmt.query_map(params![issue, role.as_str()], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut dropped = Vec::new();
        for (id, version) in ids {
            let answer = self.answer(&id)?.map(|a| a.version);
            self.drop_ask(role, &id, version, answer)?;
            dropped.push(id);
        }
        Ok(dropped)
    }

    // ---- owner writes ----

    /// The owner's answer from the page. It names the `createdAt` of the ask it was given to,
    /// so a late write or a stale draft never answers a re-pushed ask.
    pub fn answer_ask(&mut self, id: &str, input: AnswerIn) -> Result<Versioned> {
        let now = self.now();
        let tx = self.conn.transaction()?;
        let live = read_ask(&tx, id)?.ok_or_else(|| Error::NotFound(id.into()))?;
        if live.doc.get("removedAt").is_some() {
            return Err(Error::Removed(id.into()));
        }
        let status = str_field(&live.doc, "status").unwrap_or_default();
        if status != "open" {
            return Err(Error::NotOpen {
                id: id.into(),
                status: status.into(),
            });
        }
        let created = str_field(&live.doc, "createdAt").unwrap_or_default();
        if input.for_created_at != created {
            return Err(Error::StaleAnswer {
                id: id.into(),
                given: input.for_created_at,
                live: created.into(),
            });
        }
        let note = input.note.trim().to_string();
        match input.choice.as_deref() {
            None if note.is_empty() && input.marks.is_none() => {
                return Err(Error::Invalid(
                    "an answer without a choice carries a note or marks".into(),
                ));
            }
            Some(c) if c != "later" && !has_option(&live.doc, c) => {
                return Err(Error::Invalid(format!("{id} has no option {c}")));
            }
            _ => {}
        }
        let mut doc = json!({ "choice": input.choice, "note": note, "at": now, "for": created });
        if let Some(marks) = input.marks {
            doc["marks"] = marks;
        }
        let version = read_answer(&tx, id)?.map_or(1, |a| a.version + 1);
        tx.execute(
            "insert into answers(id, version, doc) values(?1, ?2, ?3)
             on conflict(id) do update set version = ?2, doc = ?3",
            params![id, version, doc.to_string()],
        )?;
        let role = Role::from_doc(str_field(&live.doc, "coordinator"));
        append(
            &tx,
            &now,
            Actor::Owner,
            "ask.answered",
            Some(id),
            Some(role),
            json!({ "version": version }),
        )?;
        tx.commit()?;
        Ok(Versioned {
            id: id.into(),
            version,
            doc,
        })
    }

    /// The owner deletes an ask. `removedAt` is the record: a close merged over it later leaves it in place.
    /// The answer goes with it; a removal is never handed to an agent as an answer.
    pub fn remove(&mut self, id: &str) -> Result<Versioned> {
        let now = self.now();
        let tx = self.conn.transaction()?;
        let live = read_ask(&tx, id)?.ok_or_else(|| Error::NotFound(id.into()))?;
        if live.doc.get("removedAt").is_some() {
            return Ok(live);
        }
        let from = match str_field(&live.doc, "status") {
            Some("closed") => "closed",
            _ => "open",
        };
        let mut doc = live.doc;
        merge(
            &mut doc,
            json!({ "status": "removed", "removedAt": now, "removedFrom": from }),
        );
        let version = write_ask(&tx, id, &doc, live.version)?;
        tx.execute("delete from answers where id = ?1", [id])?;
        let role = Role::from_doc(str_field(&doc, "coordinator"));
        append(
            &tx,
            &now,
            Actor::Owner,
            "ask.removed",
            Some(id),
            Some(role),
            json!({ "version": version, "from": from }),
        )?;
        tx.commit()?;
        Ok(Versioned {
            id: id.into(),
            version,
            doc,
        })
    }

    /// The owner's "send answers" button: one event listing the answered ids per role. It replaces the
    /// claude.ai comment that woke only the last publisher; each role's listener takes its own ids.
    pub fn submit(&mut self) -> Result<Event> {
        let mut per_role = Map::new();
        for role in [Role::Engineering, Role::Product] {
            let ids: Vec<Value> = self
                .answered(role)?
                .into_iter()
                .map(|a| Value::String(a.ask.id))
                .collect();
            if !ids.is_empty() {
                per_role.insert(role.as_str().into(), Value::Array(ids));
            }
        }
        let now = self.now();
        let tx = self.conn.transaction()?;
        let seq = append(
            &tx,
            &now,
            Actor::Owner,
            "answers.submitted",
            None,
            None,
            Value::Object(per_role.clone()),
        )?;
        tx.commit()?;
        Ok(Event {
            seq,
            at: now,
            actor: Actor::Owner.as_str().into(),
            kind: "answers.submitted".into(),
            subject: None,
            coordinator: None,
            payload: Value::Object(per_role),
        })
    }
}

/// Blobs: stored on put, removed only by rotation (ADR-0005).
impl Store {
    /// Stores `bytes` as a new blob, first evicting, oldest first, blobs no open ask names until it
    /// fits the quota. Refused with [`Error::BlobQuota`] when the open asks' blobs leave too little,
    /// and [`Error::DiskFull`] when the volume does; a refused put keeps nothing and evicts nothing.
    pub fn put_blob(&mut self, bytes: &[u8], declared_type: &str) -> Result<BlobMeta> {
        let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        let stored_at = self.now();
        let tx = self.conn.transaction()?;
        let victims = make_room(&tx, size, self.blob_quota)?;
        for victim in &victims {
            tx.execute("delete from blobs where id = ?1", [victim.to_string()])?;
        }
        let meta = BlobMeta {
            id: fresh_id(&tx)?,
            content_type: blobs::stored_type(declared_type).into(),
            size,
            stored_at,
        };
        tx.execute(
            "insert into blobs(id, content_type, size, stored_at) values(?1, ?2, ?3, ?4)",
            params![
                meta.id.to_string(),
                meta.content_type,
                i64::try_from(size).unwrap_or(i64::MAX),
                meta.stored_at
            ],
        )?;
        self.volume.write(meta.id, bytes)?;
        if let Err(e) = tx.commit() {
            let _ = self.volume.remove(meta.id);
            return Err(e.into());
        }
        for victim in victims {
            // A file left behind has no row; the next open removes it.
            let _ = self.volume.remove(victim);
        }
        Ok(meta)
    }

    /// The blob with its bytes; `None` for an id never stored or already rotated out.
    pub fn blob(&self, id: BlobId) -> Result<Option<Blob>> {
        let meta = self
            .conn
            .query_row(
                "select id, content_type, size, stored_at from blobs where id = ?1",
                [id.to_string()],
                blob_row,
            )
            .optional()?;
        let Some(meta) = meta else { return Ok(None) };
        let meta = blob_meta(meta)?;
        Ok(self.volume.read(id)?.map(|bytes| Blob { meta, bytes }))
    }

    /// Every blob, oldest first: what an export carries.
    pub fn blobs(&self) -> Result<Vec<BlobMeta>> {
        list_blobs(&self.conn)
    }

    /// Reads every ask, answer and event back as the board will: a row that doesn't parse is an error
    /// here, before an import puts the store in place, not later on the page.
    pub(crate) fn verify(&self) -> Result<()> {
        self.list(None, None)?;
        let mut stmt = self.conn.prepare("select id from answers")?;
        for id in stmt.query_map([], |r| r.get::<_, String>(0))? {
            self.answer(&id?)?;
        }
        let mut cursor = i64::MIN;
        while let Some(last) = self.events_since(cursor, 500)?.last() {
            cursor = last.seq;
        }
        Ok(())
    }

    /// After a crash between a file and its row: drops files without a row and rows without a file.
    fn recover_blobs(&mut self) -> Result<()> {
        let present: HashSet<BlobId> = self.volume.recover()?.into_iter().collect();
        let rows: HashSet<BlobId> = list_blobs(&self.conn)?.into_iter().map(|b| b.id).collect();
        for id in present.difference(&rows) {
            // Best effort: a leftover that won't go is wasted space, not a reason to refuse to start.
            let _ = self.volume.remove(*id);
        }
        let tx = self.conn.transaction()?;
        for id in rows.difference(&present) {
            tx.execute("delete from blobs where id = ?1", [id.to_string()])?;
        }
        tx.commit()?;
        Ok(())
    }
}

fn migrate(conn: &mut Connection) -> Result<()> {
    let v: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if !(0..=SCHEMA_VERSION).contains(&v) {
        return Err(Error::Invalid(format!(
            "database schema {v} is not one this build knows (up to {SCHEMA_VERSION})"
        )));
    }
    migrate_between(conn, v, SCHEMA_VERSION)
}

/// Brings a database at schema `from` to `to`. An import builds the archive's own schema first, so its
/// rows go through the same migrations a live database does.
pub(crate) fn migrate_between(conn: &mut Connection, from: i64, to: i64) -> Result<()> {
    for (version, sql) in (1..=to).zip(MIGRATIONS).filter(|(v, _)| *v > from) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    Ok(())
}

type BlobRow = (String, String, i64, String);

fn blob_row(r: &rusqlite::Row) -> rusqlite::Result<BlobRow> {
    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
}

fn blob_meta((id, content_type, size, stored_at): BlobRow) -> Result<BlobMeta> {
    let id = BlobId::parse(&id)
        .ok_or_else(|| Error::Invalid(format!("blob row {id:?} is not an id")))?;
    Ok(BlobMeta {
        id,
        content_type,
        size: u64::try_from(size).unwrap_or_default(),
        stored_at,
    })
}

pub(crate) fn list_blobs(conn: &Connection) -> Result<Vec<BlobMeta>> {
    let mut stmt = conn
        .prepare("select id, content_type, size, stored_at from blobs order by stored_at, rowid")?;
    let rows = stmt.query_map([], blob_row)?;
    rows.map(|r| blob_meta(r?)).collect()
}

/// The blobs to evict so `size` more bytes fit `quota`: oldest first, skipping any an open ask names.
fn make_room(conn: &Connection, size: u64, quota: u64) -> Result<Vec<BlobId>> {
    let pinned = open_refs(conn)?;
    let all = list_blobs(conn)?;
    let mut used: u64 = all.iter().map(|b| b.size).sum();
    let fits = |used: u64| used.checked_add(size).is_some_and(|total| total <= quota);
    let mut victims = Vec::new();
    for blob in all.iter().filter(|b| !pinned.contains(&b.id)) {
        if fits(used) {
            break;
        }
        victims.push(blob.id);
        used -= blob.size;
    }
    if !fits(used) {
        return Err(Error::BlobQuota {
            size,
            room: quota.saturating_sub(used),
        });
    }
    Ok(victims)
}

/// A random id no row holds yet.
fn fresh_id(conn: &Connection) -> Result<BlobId> {
    loop {
        let id = BlobId::random();
        let taken: bool = conn.query_row(
            "select exists(select 1 from blobs where id = ?1)",
            [id.to_string()],
            |r| r.get(0),
        )?;
        if !taken {
            return Ok(id);
        }
    }
}

/// Every blob an open ask names. Closed and removed asks' blobs, and dropped asks', can go.
pub(crate) fn open_refs(conn: &Connection) -> Result<HashSet<BlobId>> {
    let mut stmt = conn.prepare("select doc from asks where status = 'open'")?;
    let mut refs = HashSet::new();
    for doc in stmt.query_map([], |r| r.get::<_, String>(0))? {
        blobs::refs_in(&serde_json::from_str(&doc?)?, &mut refs);
    }
    Ok(refs)
}

fn read_ask(conn: &Connection, id: &str) -> Result<Option<Versioned>> {
    let row = conn
        .query_row("select version, doc from asks where id = ?1", [id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })
        .optional()?;
    row.map(|(version, doc)| {
        Ok(Versioned {
            id: id.into(),
            version,
            doc: serde_json::from_str(&doc)?,
        })
    })
    .transpose()
}

fn read_answer(conn: &Connection, id: &str) -> Result<Option<Versioned>> {
    let row = conn
        .query_row(
            "select version, doc from answers where id = ?1",
            [id],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()?;
    row.map(|(version, doc)| {
        Ok(Versioned {
            id: id.into(),
            version,
            doc: serde_json::from_str(&doc)?,
        })
    })
    .transpose()
}

fn write_ask(tx: &Transaction, id: &str, doc: &Value, live_version: i64) -> Result<i64> {
    let version = live_version + 1;
    let status = str_field(doc, "status").unwrap_or("open");
    tx.execute(
        "update asks set status = ?2, version = ?3, doc = ?4 where id = ?1",
        params![id, status, version, doc.to_string()],
    )?;
    Ok(version)
}

fn check_owner(id: &str, live: &Versioned, role: Role) -> Result<()> {
    let owner = Role::from_doc(str_field(&live.doc, "coordinator"));
    if owner == role {
        Ok(())
    } else {
        Err(Error::WrongRole {
            id: id.into(),
            owner: owner.as_str().into(),
            caller: role.as_str().into(),
        })
    }
}

fn has_option(doc: &Value, key: &str) -> bool {
    doc.get("options")
        .and_then(Value::as_array)
        .is_some_and(|opts| opts.iter().any(|o| str_field(o, "key") == Some(key)))
}

fn merge(doc: &mut Value, patch: Value) {
    if let (Some(d), Value::Object(p)) = (doc.as_object_mut(), patch) {
        d.extend(p);
    }
}

fn append(
    tx: &Transaction,
    at: &str,
    actor: Actor,
    kind: &str,
    subject: Option<&str>,
    coordinator: Option<Role>,
    payload: Value,
) -> Result<i64> {
    tx.execute(
        "insert into events(at, actor, kind, subject, coordinator, payload) values(?1, ?2, ?3, ?4, ?5, ?6)",
        params![at, actor.as_str(), kind, subject, coordinator.map(Role::as_str), payload.to_string()],
    )?;
    Ok(tx.last_insert_rowid())
}

#[cfg(test)]
mod tests {
    use super::{civil_from_days, format_rfc3339_millis, now_utc, Store};
    use crate::Error;

    /// A real `SQLITE_FULL`: the database may not grow past its current pages.
    #[test]
    fn a_full_database_refuses_a_blob_put_and_keeps_nothing() {
        let mut s = Store::open_in_memory().unwrap();
        let pages: i64 = s
            .conn
            .pragma_query_value(None, "page_count", |r| r.get(0))
            .unwrap();
        s.conn.pragma_update(None, "max_page_count", pages).unwrap();
        let mut stored = 0;
        let err = loop {
            match s.put_blob(b"x", "image/png") {
                Ok(_) => stored += 1,
                Err(e) => break e,
            }
            assert!(stored < 10_000, "the page cap never filled");
        };
        assert!(matches!(err, Error::DiskFull(_)), "{err}");
        assert_eq!(s.blobs().unwrap().len(), stored);
        assert_eq!(
            s.volume.recover().unwrap().len(),
            stored,
            "bytes kept without a row"
        );
    }

    #[test]
    fn formats_known_instants() {
        let cases = [
            (0, 0, "1970-01-01T00:00:00.000Z"),
            (1_796_769_398, 123, "2026-12-08T22:36:38.123Z"),
            (951_782_400, 7, "2000-02-29T00:00:00.007Z"),
            (1_709_164_800, 0, "2024-02-29T00:00:00.000Z"),
            (4_107_542_400, 0, "2100-03-01T00:00:00.000Z"),
            (1_798_761_599, 999, "2026-12-31T23:59:59.999Z"),
            (253_402_300_799, 999, "9999-12-31T23:59:59.999Z"),
        ];
        for (secs, millis, want) in cases {
            assert_eq!(format_rfc3339_millis(secs, millis), want, "{secs}.{millis}");
        }
    }

    /// Walks day by day from the epoch with plain month lengths, so a slip in the closed-form
    /// arithmetic at any month, leap or century boundary in 1970..2500 fails here.
    #[test]
    fn civil_from_days_matches_a_day_by_day_walk() {
        let leap =
            |y: u64| (y.is_multiple_of(4) && !y.is_multiple_of(100)) || y.is_multiple_of(400);
        let (mut y, mut m, mut d) = (1970, 1, 1);
        for days in 0..(530 * 366) {
            assert_eq!(civil_from_days(days), (y, m, d), "day {days}");
            let len = match m {
                2 if leap(y) => 29,
                2 => 28,
                4 | 6 | 9 | 11 => 30,
                _ => 31,
            };
            d += 1;
            if d > len {
                (d, m) = (1, m + 1);
                if m > 12 {
                    (m, y) = (1, y + 1);
                }
            }
        }
    }

    #[test]
    fn now_has_the_stored_shape() {
        let now = now_utc();
        let shape: String = now
            .chars()
            .map(|c| if c.is_ascii_digit() { '9' } else { c })
            .collect();
        assert_eq!(shape, "9999-99-99T99:99:99.999Z", "{now}");
        assert!(now.as_str() > "2026-01-01", "{now}");
    }
}
