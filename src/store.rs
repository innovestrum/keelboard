//! The board's state: an append-only event log plus the `asks` and `answers` tables it projects to.
//! Every write appends its event and updates the projection in one transaction, so a reader never
//! sees one without the other. The refusals are ADR-0001's, the ask format is ADR-0008's.
//! Blobs are the exception: attachments, not board state, so they stay out of the log; the ask that
//! names one is the event (ADR-0005).

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension, Params, Transaction, TransactionBehavior};
use serde_json::{json, Value};

use crate::asker::Asker;
use crate::blobs::{self, Blob, BlobId, BlobMeta, DirVolume, MemVolume, Upload, Volume};
use crate::config::DEFAULT_BLOB_QUOTA;
use crate::error::{Error, Result};
use crate::model::{
    id_beside, is_name_byte, short_id, Actor, Event, OwnerAuth, Pushed, Role, Versioned,
};
use crate::templates::{Templates, GALLERY};

mod agents;
mod answers;
mod drafts;
mod ending;
mod files;
mod in_chat;
mod lengths;
mod marks;
mod problems;
mod projects;
pub mod proposals;
mod relay;
mod rules;
pub(crate) mod templates;
mod whose;

pub use crate::templates::file::MAX_TEMPLATE_BYTES;
pub use answers::{MAX_ANSWER_DATA_BYTES, MAX_WORDS_CHARS};
pub use ending::{MAX_REMARK_CHARS, MEMORY_DAYS};
use files::NewFile;
pub use rules::MAX_RULE_CHARS;
pub(crate) use whose::Owed;

/// The blob directory, next to the database file.
pub const BLOBS_DIR: &str = "blobs";
/// The most JSON one ask, or one answer, may take as stored.
pub const MAX_DOC_BYTES: usize = 64 * 1024;
/// How many mistakes in an ask one refusal names, and the most it says about each.
const MAX_TOLD: usize = 5;
const MAX_TOLD_CHARS: usize = 200;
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

/// The ask format of ADR-0008. Fields that left the core move into `project` as they are. `->` keeps
/// a value's own JSON text, so nothing is decoded and written anew.
const MIGRATION_3: &str = "
update asks set doc = json_set(
  json_remove(doc, '$.ask', '$.coordinator', '$.issue', '$.pr', '$.from', '$.images', '$.audio', '$.maps'),
  '$.question', doc -> '$.ask',
  '$.role', coordinator,
  '$.project', json_remove(doc, '$.title', '$.ask', '$.status', '$.createdAt', '$.coordinator',
    '$.context', '$.options', '$.recommended', '$.closedAt', '$.removedAt', '$.removedFrom')
);
update answers
  set doc = json_set(json_remove(doc, '$.marks'), '$.project', json_object('marks', doc -> '$.marks'))
  where doc -> '$.marks' is not null;
drop index asks_issue;
alter table asks drop column issue;
alter table asks drop column n;
alter table asks rename column coordinator to role;
alter table events rename column coordinator to role;
";

/// The states of ADR-0012. A closed ask is open again: its role was still recording the decision, so
/// it has to find the ask. As settled, one closed over a week ago would go at the first start.
const MIGRATION_4: &str = "
update asks set
  status = iif(doc -> '$.removedAt' is null, 'open', 'removed'),
  doc = json_set(json_remove(doc, '$.closedAt', '$.removedFrom'),
    '$.status', iif(doc -> '$.removedAt' is null, 'open', 'removed'))
  where status <> 'open' or doc -> '$.removedAt' is not null;
";

/// Drafts (ADR-0012) need no change to the data. The number alone keeps out an older build, which
/// would show them to the owner.
const MIGRATION_5: &str = "";

/// `project` is `data` (ADR-0017), with the content it has: what a project kept there, and the marks of old
/// answers. No format before this one had a field `data`. Problems of templates are the board's own, one row
/// for an ask.
const MIGRATION_6: &str = "
update asks set doc = json_set(json_remove(doc, '$.project'), '$.data', doc -> '$.project')
  where doc -> '$.project' is not null;
update answers set doc = json_set(json_remove(doc, '$.project'), '$.data', doc -> '$.project')
  where doc -> '$.project' is not null;
create table problems(
  id text primary key,
  version integer not null,
  seen text not null
);
";

/// The templates that agents save (ADR-0017): every version of one that something on the board needs, and of each
/// name one that a push can name.
const MIGRATION_7: &str = "
create table templates(
  name text not null,
  version integer not null,
  is_current integer not null,
  html text not null,
  primary key(name, version)
);
create unique index templates_current on templates(name) where is_current;
";

/// Several options in one answer (ADR-0008) need no change to the data. The number alone keeps out an older build,
/// which would drop `choices` without a word and take the answer for one in the owner's own words.
const MIGRATION_8: &str = "";

/// Projects (ADR-0025). The asks that are there stay as they are: they belong to the board's own project, which has
/// nothing in front of an id. The number also keeps out an older build, which would take two roles of one name in
/// two projects for one. A project is there from its first ask or from when it says its name, whichever comes first:
/// the order and the letters that it gets then stay.
const MIGRATION_9: &str = "
create table projects(
  key text primary key,
  seen integer not null,
  letters text not null,
  name text,
  ref_links text not null default '{}'
);
";

/// Sessions (ADR-0026). An ask from before has none, so it is its role's, as it was. The number also keeps out an
/// older build, which would give the answers of one session to all of its role.
const MIGRATION_10: &str = "
alter table asks add column session text;
alter table asks add column no_role integer not null default 0;
alter table asks add column who text;
";

/// A set of templates for each project (ADR-0017), and what waits for the owner's word on it. Until now all projects
/// had one: whatever is saved goes into the set of each, so that none loses what it could use. One that never said its
/// name is known by what its roles have done. `''` is the board's
/// own project.
const MIGRATION_11: &str = "
create table sets(
  project text not null,
  name text not null,
  version integer not null,
  is_current integer not null,
  html text not null,
  primary key(project, name, version)
);
insert into sets(project, name, version, is_current, html)
  select of.project, name, version, is_current, html from templates, (
    select '' as project
    union select key from projects where name is not null
    union select substr(actor, 1, instr(actor, ':') - 1) from events where instr(actor, ':') > 0
  ) as of;
drop table templates;
alter table sets rename to templates;
create unique index templates_current on templates(project, name) where is_current;
create table proposals(
  ask text primary key,
  project text not null,
  name text not null,
  version integer not null,
  taken integer,
  instead_of integer,
  example text
);
";

/// The owner's rule for a project (ADR-0028): the words, by the ask that brought them before the owner. `taken` is the
/// order of the yes, as in `proposals`, and `''` the board's own project.
const MIGRATION_12: &str = "
create table rules(
  ask text primary key,
  project text not null,
  words text not null,
  taken integer
);
";

/// Applied in order, each in its own transaction with the `user_version` it brings the database to.
const MIGRATIONS: [&str; 12] = [
    MIGRATION_1,
    MIGRATION_2,
    MIGRATION_3,
    MIGRATION_4,
    MIGRATION_5,
    MIGRATION_6,
    MIGRATION_7,
    MIGRATION_8,
    MIGRATION_9,
    MIGRATION_10,
    MIGRATION_11,
    MIGRATION_12,
];
pub(crate) const SCHEMA_VERSION: i64 = 12;

type Clock = Box<dyn Fn() -> String + Send>;

pub struct Store {
    conn: Connection,
    clock: Clock,
    volume: Box<dyn Volume>,
    blob_quota: u64,
    templates: Templates,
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

/// `^[a-z0-9][a-z0-9-]{0,63}$`: the project picks ids, the board keeps them safe in a URL and a log line.
pub(crate) fn is_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && !id.starts_with('-') && id.bytes().all(is_name_byte)
}

/// The doc as it is stored, if it fits [`MAX_DOC_BYTES`] and reads back: serde_json parses 128 levels
/// at most, and one ask nested deeper would fail every list of the board.
fn stored_json(id: &str, doc: &Value) -> Result<String> {
    let json = doc.to_string();
    if json.len() > MAX_DOC_BYTES {
        return Err(Error::TooBig {
            id: id.into(),
            size: json.len(),
            limit: MAX_DOC_BYTES,
        });
    }
    serde_json::from_str::<Value>(&json).map_err(|e| Error::Invalid(format!("{id}: {e}")))?;
    Ok(json)
}

/// Comes before every other check of a push, so that no error quotes an id of unbounded length.
fn check_id(id: &str) -> Result<()> {
    if is_id(id) {
        return Ok(());
    }
    Err(Error::Invalid(
        "an ask id is up to 64 lower-case letters, digits and -, not starting with -".into(),
    ))
}

/// What a push would say of `ask`, for one that no board has seen. The board fills in the three fields here, and
/// `files` are left out, because only a push gives them their addresses.
pub(crate) fn check_unpushed(mut ask: serde_json::Map<String, Value>) -> Result<()> {
    ask.remove("files");
    for (field, filled) in [
        ("role", "engineering"),
        ("status", "open"),
        ("createdAt", "2026-01-01T00:00:00Z"),
    ] {
        ask.entry(field).or_insert_with(|| filled.into());
    }
    let role = ask["role"].as_str().unwrap_or_default();
    let role = Role::new(role)?;
    check_pushed(&role, "try", &ask.into()).map(drop)
}

/// What `role` may push: an open ask or a draft of its own, in the format. The size comes first, so no
/// error quotes input of unbounded length.
fn check_pushed(role: &Role, id: &str, doc: &Value) -> Result<String> {
    let json = stored_json(id, doc)?;
    lengths::check_lengths(id, doc)?;
    let errors: Vec<String> = validator()
        .iter_errors(doc)
        .take(MAX_TOLD)
        .map(|e| told(&e))
        .collect();
    if !errors.is_empty() {
        return Err(Error::Invalid(errors.join("; ")));
    }
    check_owner(id, doc, role)?;
    if !matches!(str_field(doc, "status"), Some("open" | "draft")) {
        return Err(Error::Invalid("a pushed ask is open or a draft".into()));
    }
    if is_sensitive(doc) {
        return Err(Error::NeedsPasskey(id.into()));
    }
    if str_field(doc, "replaces") == Some(id) {
        return Err(Error::Invalid("an ask can't replace itself".into()));
    }
    for field in [
        "settledAt",
        "withdrawnAt",
        "withdrawReason",
        "replacedBy",
        "removedAt",
        templates::VERSION_FIELD,
    ] {
        if doc.get(field).is_some() {
            return Err(Error::Invalid(format!("only the board writes {field}")));
        }
    }
    check_options(doc)?;
    Ok(json)
}

/// What is wrong and where, without the text itself. A field the format doesn't have is named, and that
/// name can be as long as the whole ask.
fn told(e: &jsonschema::ValidationError) -> String {
    let told = match e.instance_path().as_str() {
        "" => e.masked().to_string(),
        field => format!("{field}: {}", e.masked()),
    };
    told.chars().take(MAX_TOLD_CHARS).collect()
}

/// Each option answers under its own key, and the recommendation is one of them.
fn check_options(doc: &Value) -> Result<()> {
    let mut seen = HashSet::new();
    if let Some(twice) = option_keys(doc).find(|k| !seen.insert(*k)) {
        return Err(Error::Invalid(format!("two options have the key {twice}")));
    }
    if is_several(doc) && seen.is_empty() {
        return Err(Error::Invalid(
            "several is there and no options to choose from".into(),
        ));
    }
    match str_field(doc, "recommended") {
        Some(key) if !seen.contains(key) => Err(Error::Invalid(format!(
            "recommended names no option: {key}"
        ))),
        _ => Ok(()),
    }
}

fn option_keys(doc: &Value) -> impl Iterator<Item = &str> {
    let options = doc.get("options").and_then(Value::as_array);
    options
        .into_iter()
        .flatten()
        .filter_map(|o| str_field(o, "key"))
}

/// The owner may choose any number of the options.
pub(crate) fn is_several(doc: &Value) -> bool {
    doc.get("several") == Some(&Value::Bool(true))
}

fn is_sensitive(doc: &Value) -> bool {
    doc.get("sensitive") == Some(&Value::Bool(true))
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
        // A deleted text is overwritten, not left in a free page of the file.
        conn.pragma_update(None, "secure_delete", "ON")?;
        // SQLite waits for the write lock only at the start of a transaction: one that has read is
        // refused at once. Even a reader can hold that lock for a moment (ADR-0006).
        conn.set_transaction_behavior(TransactionBehavior::Immediate);
        migrate(&mut conn)?;
        let mut store = Store {
            conn,
            clock: Box::new(now_utc),
            volume,
            blob_quota: DEFAULT_BLOB_QUOTA,
            templates: Templates::default(),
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

    /// Those an ask may name beside the saved ones.
    pub fn with_templates(mut self, templates: Templates) -> Self {
        self.templates = templates;
        self
    }

    /// Tests pin the clock; production reads the system time in UTC.
    pub fn with_clock(mut self, clock: impl Fn() -> String + Send + 'static) -> Self {
        self.clock = Box::new(clock);
        self
    }

    /// Makes a call that meets another connection's write lock fail at once, where SQLite would
    /// otherwise block its thread: for a caller that waits and tries again by itself.
    pub(crate) fn fail_when_busy(&self) -> Result<()> {
        Ok(self.conn.busy_timeout(Duration::ZERO)?)
    }

    pub(crate) fn now(&self) -> String {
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

    /// The version that the last push gave the ask. From there to its own version it is the same text:
    /// a settling and a reopening move that one too.
    pub fn pushed_version(&self, ask: &Versioned) -> Result<i64> {
        pushed_version(&self.conn, ask)
    }

    /// Asks of one role (or all), optionally of one status, in the order they arrived.
    pub fn list(&self, role: Option<&Role>, status: Option<&str>) -> Result<Vec<Versioned>> {
        let mut stmt = self.conn.prepare(
            "select id, version, doc from asks
             where (?1 is null or role = ?1) and (?2 is null or status = ?2)
             order by rowid",
        )?;
        let rows = stmt.query_map(params![role.map(Role::key), status], |r| {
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

    /// The `seq` of the last event, 0 before the first: where the board stands.
    pub fn cursor(&self) -> Result<i64> {
        let sql = "select coalesce(max(seq), 0) from events";
        Ok(self.conn.query_row(sql, [], |r| r.get(0))?)
    }

    /// The same for the owner's page, which must not learn from it that agents are at work on a draft. A template
    /// changes nothing there: an ask keeps the one it has.
    pub fn page_cursor(&self) -> Result<i64> {
        let sql = "select coalesce((select seq from events
                                    where kind not glob 'draft.*' and kind not glob 'template.*'
                                    order by seq desc limit 1), 0)";
        Ok(self.conn.query_row(sql, [], |r| r.get(0))?)
    }

    /// The ask as its last push left it, and the file of its template: what the owner's page puts into a
    /// frame. `created` and `version` name the ask the owner sees, as in an answer, so that marks made for
    /// one text never stand in another one. An ask that has ended still shows.
    pub fn framed(&self, id: &str, created: &str, version: i64) -> Result<(Value, String)> {
        let mut doc = self.seen_ask(id, created, version)?;
        let html = self.kept_template(id, &doc)?;
        proposals::put_example(&self.conn, id, &mut doc)?;
        Ok((doc, html))
    }

    /// Whether the template that [`Store::framed`] shows may load `blob`: the ask's `data` names it.
    pub fn is_framed_data(
        &self,
        id: &str,
        created: &str,
        version: i64,
        blob: BlobId,
    ) -> Result<bool> {
        let doc = self.seen_ask(id, created, version)?;
        let mut files = HashSet::new();
        blobs::refs_in(&doc["data"], &mut files);
        Ok(doc.get("template").is_some() && files.contains(&blob))
    }

    /// The same for the `files` of the ask that a browser can show. Our `gallery` draws them, with them as its
    /// `data` in place of the ask's own.
    pub fn framed_files(&self, id: &str, created: &str, version: i64) -> Result<(Value, String)> {
        let mut doc = self.seen_ask(id, created, version)?;
        let mut items = Vec::new();
        for file in doc["files"].as_array().into_iter().flatten() {
            let blob = str_field(file, "url").and_then(BlobId::from_url);
            if blob.map_or(Ok(false), |blob| self.is_shown(blob))? {
                items.push(json!({ "file": file["url"], "caption": file["name"] }));
            }
        }
        if items.is_empty() {
            return Err(Error::Invalid(format!(
                "{} has no file to show",
                short_id(id)
            )));
        }
        doc["data"] = json!({ "items": items });
        let gallery = self.templates.html(GALLERY);
        Ok((doc, gallery.expect("it is one of our own").into()))
    }

    /// Whether [`Store::framed_files`] shows `blob`.
    pub fn is_framed_file(
        &self,
        id: &str,
        created: &str,
        version: i64,
        blob: BlobId,
    ) -> Result<bool> {
        let doc = self.seen_ask(id, created, version)?;
        let mut files = doc["files"].as_array().into_iter().flatten();
        let is_named =
            files.any(|file| str_field(file, "url").and_then(BlobId::from_url) == Some(blob));
        Ok(is_named && self.is_shown(blob)?)
    }

    fn is_shown(&self, blob: BlobId) -> Result<bool> {
        Ok(self
            .blob_type(blob)?
            .is_some_and(|stored| blobs::is_inline(&stored)))
    }

    /// Whether what [`Store::framed`] or, with `files`, [`Store::framed_files`] gives for `ask` is code of
    /// keelboard's own.
    pub fn is_framed_by_ours(&self, ask: &Value, files: bool) -> bool {
        match files {
            true => self.templates.is_ours(GALLERY),
            false => self.is_kept_from_us(ask),
        }
    }

    fn seen_ask(&self, id: &str, created: &str, version: i64) -> Result<Value> {
        let ask = shown_ask(&self.conn, id)?;
        let live = str_field(&ask.doc, "createdAt").unwrap_or_default();
        if live != created {
            return Err(Error::StaleAnswer {
                id: id.into(),
                given: created.into(),
                live: live.into(),
            });
        }
        let current = pushed_version(&self.conn, &ask)?;
        if version != current {
            return Err(Error::AskCorrected {
                id: id.into(),
                current,
                given: version,
            });
        }
        Ok(ask.doc)
    }

    pub fn events_since(&self, cursor: i64, limit: i64) -> Result<Vec<Event>> {
        let mut stmt = self.conn.prepare(
            "select seq, at, actor, kind, subject, role, payload from events where seq > ?1 order by seq limit ?2",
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
            let (seq, at, actor, kind, subject, role, payload) = r?;
            Ok(Event {
                seq,
                at,
                actor,
                kind,
                subject,
                role,
                payload: serde_json::from_str(&payload)?,
            })
        })
        .collect()
    }

    // ---- role writes ----

    /// Puts an ask on the board, or a draft beside it, under an id no ask has had before. An ask that
    /// `replaces` another one withdraws that in the same step. The same content again changes
    /// nothing and succeeds, so a push whose reply was lost can be repeated. Other content under a live
    /// id is a correction: it names the version it read and keeps `createdAt`. No push deletes a file:
    /// the next one may name it.
    pub fn push(
        &mut self,
        by: impl Into<Asker>,
        id: &str,
        doc: Value,
        if_version: Option<i64>,
    ) -> Result<Pushed> {
        self.push_with_files(by, id, doc, if_version, &[])
    }

    /// The same with files the board doesn't have yet: the ask names them `upload:0`, `upload:1`, by their
    /// place in `uploads`, and is stored with the URLs they get. Ask and files are one write, so a refused
    /// push leaves no file, and a repeated one stores no second copy.
    pub fn push_with_files(
        &mut self,
        by: impl Into<Asker>,
        id: &str,
        mut doc: Value,
        if_version: Option<i64>,
        uploads: &[Upload],
    ) -> Result<Pushed> {
        let mut by = by.into();
        let id = &*by.role.full_id(id)?;
        self.keep_role(&mut by, id, &mut doc)?;
        let role = &by.role;
        check_id(short_id(id))?;
        proposals::refuse_push(&self.conn, id)?;
        let new = files::take_in(&self.conn, id, &mut doc, uploads)?;
        let json = check_pushed(role, short_id(id), &doc)?;
        let now = self.now();
        let tx = self.conn.transaction()?;
        let is_draft = str_field(&doc, "status") == Some("draft");
        let version = match read_ask(&tx, id)? {
            None if is_used(&tx, id)? => return Err(Error::IdUsed(id.into())),
            None => {
                if !is_draft {
                    drafts::replace_older(&tx, &now, &by, id, &doc)?;
                }
                1
            }
            Some(live) => {
                check_state(role, &live, is_draft)?;
                // As it reads back: a float may differ in its last bit from the one pushed.
                let pushed = serde_json::from_str(&json)?;
                let old = templates::as_pushed(&live.doc);
                if files::same_content(&tx, &*self.volume, &new, &pushed, &old)?
                    && !templates::is_renewal(&tx, &self.templates, &live, if_version)?
                {
                    return drafts::pushed(&tx, live);
                }
                check_correction(role, &live, &doc, if_version)?;
                live.version + 1
            }
        };
        agents::check_files(&tx, &by, id, &doc, &new)?;
        if let Some(project) = role.project() {
            marks::meet(&tx, project.as_str(), project.as_str())?;
        }
        templates::keep_current(&tx, &self.templates, id, &mut doc)?;
        problems::forget(&tx, id)?;
        let ask = Versioned {
            id: id.into(),
            version,
            doc,
        };
        put_ask(&tx, &by, &ask)?;
        let kind = if is_draft {
            "draft.pushed"
        } else {
            "ask.pushed"
        };
        let payload = templates::pushed_payload(version, &ask.doc);
        append(&tx, &now, Actor::Role(role), kind, Some(&ask), payload)?;
        templates::sweep(&tx)?;
        let out = drafts::pushed(&tx, ask)?;
        // After the ask is written: room is made for its new files, and never at the cost of an old one
        // that it names.
        files::commit_with(tx, &mut *self.volume, self.blob_quota, &now, &new)?;
        Ok(out)
    }

    /// An ask keeps the role that it was put up with. A session may have said its own only after that.
    fn keep_role(&self, by: &mut Asker, id: &str, doc: &mut Value) -> Result<()> {
        let live = whose::whose(&self.conn, id)?;
        if let Some(live) = live.filter(|live| live.role != by.role && by.owns(live)) {
            doc["role"] = live.role.as_str().into();
            by.role = live.role;
        }
        Ok(())
    }

    // ---- owner writes ----

    /// The owner takes an open ask off the board. `removedAt` is the record, and stays when its role
    /// acknowledges it. The answer goes; a removal is never handed to an agent as an answer.
    pub fn remove(&mut self, id: &str, auth: Option<OwnerAuth>) -> Result<Versioned> {
        let live = shown_ask(&self.conn, id)?;
        if self.is_in_chat(&live)? {
            check_open(&live)?;
            // Its session has nothing to settle, and no use for the news.
            return self.dismiss(live);
        }
        let now = self.now();
        let tx = self.conn.transaction()?;
        let live = shown_ask(&tx, id)?;
        if live.doc.get("removedAt").is_some() {
            return Ok(live);
        }
        check_open(&live)?;
        let mut doc = live.doc;
        merge(&mut doc, json!({ "status": "removed", "removedAt": now }));
        let version = write_ask(&tx, id, &doc, live.version)?;
        tx.execute("delete from answers where id = ?1", [id])?;
        problems::forget(&tx, id)?;
        proposals::decide(&tx, &now, id, false)?;
        templates::sweep(&tx)?;
        let mut payload = json!({ "version": version });
        name_auth(&mut payload, auth);
        let ask = Versioned {
            id: id.into(),
            version,
            doc,
        };
        append(&tx, &now, Actor::Owner, "ask.removed", Some(&ask), payload)?;
        tx.commit()?;
        Ok(ask)
    }
}

/// Blobs: stored on put, removed by rotation (ADR-0005), with the last ask that names
/// them, or after seven days if none does (ADR-0012).
impl Store {
    /// Where [`Upload::stage`] can write the files of a push before the store is locked for it.
    pub fn staging(&self) -> Option<PathBuf> {
        self.volume.staging()
    }

    /// Stores `bytes` as a new blob, first evicting blobs no open ask or draft names until it fits the quota,
    /// the one that has been without an open ask for longest going first. Refused with
    /// [`Error::BlobQuota`] when the blobs of those leave too little, and [`Error::DiskFull`] when
    /// the volume does; a refused put keeps nothing and evicts nothing.
    pub fn put_blob(&mut self, bytes: &[u8], declared_type: &str) -> Result<BlobMeta> {
        let stored_at = self.now();
        let tx = self.conn.transaction()?;
        let file = NewFile::new(fresh_id(&tx)?, declared_type, bytes);
        let meta = file.meta(&stored_at);
        files::commit_with(tx, &mut *self.volume, self.blob_quota, &stored_at, &[file])?;
        Ok(meta)
    }

    /// The bytes of blobs whose rows are gone. A file left behind can't be loaded any more, and the
    /// next open removes it.
    fn remove_files(&mut self, ids: impl IntoIterator<Item = BlobId>) {
        files::delete(&mut *self.volume, ids);
    }

    /// The blob with its bytes; `None` for an id never stored or already rotated out.
    pub fn blob(&self, id: BlobId) -> Result<Option<Blob>> {
        let Some(meta) = self.blob_info(id)? else {
            return Ok(None);
        };
        let whole = 0..meta.size;
        self.blob_part(meta, whole)
    }

    /// The blob `meta` with only `part` of its bytes. A file that hasn't the stored size is an error: it is
    /// damaged, and what it holds isn't what the range means.
    pub fn blob_part(&self, meta: BlobMeta, part: Range<u64>) -> Result<Option<Blob>> {
        let bytes = self.volume.read_part(meta.id, meta.size, part)?;
        Ok(bytes.map(|bytes| Blob { meta, bytes }))
    }

    /// What is known of a blob without its bytes; `None` as in [`Store::blob`].
    pub fn blob_info(&self, id: BlobId) -> Result<Option<BlobMeta>> {
        let meta = self
            .conn
            .query_row(
                "select id, content_type, size, stored_at from blobs where id = ?1",
                [id.to_string()],
                blob_row,
            )
            .optional()?;
        meta.map(blob_meta).transpose()
    }

    /// The type a blob is stored with; `None` as in [`Store::blob`].
    pub fn blob_type(&self, id: BlobId) -> Result<Option<String>> {
        let sql = "select content_type from blobs where id = ?1";
        let row = self.conn.query_row(sql, [id.to_string()], |r| r.get(0));
        Ok(row.optional()?)
    }

    /// Every blob, oldest first: what an export carries.
    pub fn blobs(&self) -> Result<Vec<BlobMeta>> {
        list_blobs(&self.conn)
    }

    /// Reads every ask, answer and event back as the board will: a row that doesn't parse is an error
    /// here, before an import puts the store in place, not later on the page.
    pub(crate) fn verify(&self) -> Result<()> {
        self.list(None, None)?;
        whose::known(&self.conn)?;
        let mut stmt = self.conn.prepare("select id from answers")?;
        for id in stmt.query_map([], |r| r.get::<_, String>(0))? {
            self.answer(&id?)?;
        }
        let mut stmt = self.conn.prepare("select id from problems")?;
        for id in stmt.query_map([], |r| r.get::<_, String>(0))? {
            self.problems(&id?)?;
        }
        self.projects()?;
        proposals::check_kept(&self.conn)?;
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

/// The blobs to evict so `size` more bytes fit `quota`, never one an open ask or a draft names.
fn make_room(conn: &Connection, size: u64, quota: u64) -> Result<Vec<BlobId>> {
    let mut used: u64 = list_blobs(conn)?.iter().map(|b| b.size).sum();
    let fits = |used: u64| used.checked_add(size).is_some_and(|total| total <= quota);
    let mut victims = Vec::new();
    for blob in evictable(conn)? {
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

/// What rotation may take, the blob that has been without an open ask for longest first: since its
/// last ask ended or, if no ask names it, since it was stored. So a file uploaded for the next push
/// outlasts those of asks that had ended before.
fn evictable(conn: &Connection) -> Result<Vec<BlobMeta>> {
    let mut since = HashMap::new();
    let mut stmt = conn.prepare(&format!(
        "select {ENDED_AT}, doc from asks where status not in ('open', 'draft') order by 1"
    ))?;
    let ended = stmt.query_map([], |r| {
        Ok((r.get::<_, Option<String>>(0)?, r.get::<_, String>(1)?))
    })?;
    for ask in ended {
        let (at, doc) = ask?;
        let mut named = HashSet::new();
        blobs::refs_in_ask(&serde_json::from_str(&doc)?, &mut named);
        since.extend(named.into_iter().map(|id| (id, at.clone())));
    }
    let pinned = open_refs(conn)?;
    let mut found = list_blobs(conn)?;
    found.retain(|b| !pinned.contains(&b.id));
    found.sort_by_cached_key(|b| match since.get(&b.id) {
        Some(ended) => ended.clone().unwrap_or_default(),
        None => b.stored_at.clone(),
    });
    Ok(found)
}

/// When an ask stopped being open; an acknowledged removal counts from its acknowledgement.
const ENDED_AT: &str =
    "coalesce(doc ->> '$.settledAt', doc ->> '$.withdrawnAt', doc ->> '$.removedAt')";

/// A random id no row holds yet.
fn fresh_id(conn: &Connection) -> Result<BlobId> {
    loop {
        let id = BlobId::random()?;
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

/// Every blob an open ask or a draft names: the ones that never leave the volume.
pub(crate) fn open_refs(conn: &Connection) -> Result<HashSet<BlobId>> {
    refs_of(
        conn,
        "select doc from asks where status in ('open', 'draft')",
        [],
    )
}

fn refs_of(conn: &Connection, sql: &str, given: impl Params) -> Result<HashSet<BlobId>> {
    let mut refs = HashSet::new();
    let mut stmt = conn.prepare(sql)?;
    for doc in stmt.query_map(given, |r| r.get::<_, String>(0))? {
        blobs::refs_in_ask(&serde_json::from_str(&doc?)?, &mut refs);
    }
    Ok(refs)
}

/// Whether any ask ever had this id: the event log names every one, and is never cut.
fn is_used(conn: &Connection, id: &str) -> Result<bool> {
    let sql = "select exists(select 1 from events where subject = ?1)";
    Ok(conn.query_row(sql, [id], |r| r.get(0))?)
}

/// See [`Store::pushed_version`]. The event log knows it: a publish is in it with the version of the draft.
fn pushed_version(conn: &Connection, ask: &Versioned) -> Result<i64> {
    let sql = "select payload ->> '$.version' from events
               where subject = ?1 and kind = 'ask.pushed' order by seq desc limit 1";
    let pushed = conn.query_row(sql, [&ask.id], |r| r.get(0)).optional()?;
    Ok(pushed.unwrap_or(ask.version))
}

fn live_ask(conn: &Connection, id: &str) -> Result<Versioned> {
    read_ask(conn, id)?.ok_or_else(|| Error::NotFound(id.into()))
}

/// The ask as the owner may act on it: a draft isn't on the owner's board.
fn shown_ask(conn: &Connection, id: &str) -> Result<Versioned> {
    let ask = live_ask(conn, id)?;
    if ask.is_draft() {
        return Err(Error::NotFound(id.into()));
    }
    Ok(ask)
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

/// Writes a pushed ask of `by`, a new one or a corrected one.
fn put_ask(tx: &Transaction, by: &Asker, ask: &Versioned) -> Result<()> {
    tx.execute(
        "insert into asks(id, role, status, version, doc, session, no_role, who)
         values(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         on conflict(id) do update set version = ?4, doc = ?5, session = ?6",
        params![
            ask.id,
            by.role.key(),
            if ask.is_draft() { "draft" } else { "open" },
            ask.version,
            ask.doc.to_string(),
            by.from.session,
            by.from.no_role,
            by.from.name
        ],
    )?;
    Ok(())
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

/// `doc` is `role`'s own ask.
fn check_owner(id: &str, doc: &Value, role: &Role) -> Result<()> {
    let owner = str_field(doc, "role").unwrap_or_default();
    if owner == role.as_str() {
        Ok(())
    } else {
        Err(Error::WrongRole {
            id: id.into(),
            owner: owner.into(),
            caller: role.to_string(),
        })
    }
}

/// Not settled, withdrawn or removed.
fn check_open(ask: &Versioned) -> Result<()> {
    if ask.doc.get("removedAt").is_some() {
        return Err(Error::Removed(ask.id.clone()));
    }
    match str_field(&ask.doc, "status").unwrap_or_default() {
        "open" => Ok(()),
        status => Err(Error::NotOpen {
            id: ask.id.clone(),
            status: status.into(),
        }),
    }
}

/// A push reaches an open ask or, as a draft, a draft. One becomes the other only by [`Store::publish`]:
/// a push could change what was reviewed.
fn check_state(role: &Role, live: &Versioned, is_draft: bool) -> Result<()> {
    if str_field(&live.doc, "status") == Some("open") && !is_draft {
        return Ok(());
    }
    check_owner(&live.id, &live.doc, role)?;
    match (live.is_draft(), is_draft) {
        (true, true) => Ok(()),
        (false, true) => check_open(live).and_then(|()| drafts::check_draft(live)),
        _ => check_open(live),
    }
}

/// `doc` may take the place of `live`, an open ask or a draft.
fn check_correction(role: &Role, live: &Versioned, doc: &Value, given: Option<i64>) -> Result<()> {
    let given = given.ok_or(Error::VersionRequired {
        id: live.id.clone(),
        current: live.version,
    })?;
    check_owner(&live.id, &live.doc, role)?;
    check_version(live, given)?;
    if str_field(&live.doc, "createdAt") != str_field(doc, "createdAt") {
        return Err(Error::CreatedAtChanged(live.id.clone()));
    }
    if !live.is_draft() && live.doc.get("replaces") != doc.get("replaces") {
        return Err(Error::ReplacesChanged(live.id.clone()));
    }
    Ok(())
}

fn check_version(live: &Versioned, given: i64) -> Result<()> {
    if given == live.version {
        return Ok(());
    }
    Err(Error::Conflict {
        id: live.id.clone(),
        current: live.version,
        given,
    })
}

/// "Later" is stored as an answer, but the ask still waits for one.
fn is_decision(answer: &Versioned) -> bool {
    str_field(&answer.doc, "choice") != Some("later")
}

fn merge(doc: &mut Value, patch: Value) {
    if let (Some(d), Value::Object(p)) = (doc.as_object_mut(), patch) {
        d.extend(p);
    }
}

fn name_auth(doc: &mut Value, auth: Option<OwnerAuth>) {
    if let Some(auth) = auth {
        doc["auth"] = auth.as_str().into();
    }
}

/// `about` is the ask, if the event is about one.
fn append(
    tx: &Transaction,
    at: &str,
    actor: Actor,
    kind: &str,
    about: Option<&Versioned>,
    payload: Value,
) -> Result<i64> {
    let subject = about.map(|ask| &ask.id);
    // With its project, as `Role::key` has it.
    let role = about.and_then(|ask| Some(id_beside(&ask.id, str_field(&ask.doc, "role")?)));
    tx.execute(
        "insert into events(at, actor, kind, subject, role, payload) values(?1, ?2, ?3, ?4, ?5, ?6)",
        params![at, actor.key(), kind, subject, role, payload.to_string()],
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
