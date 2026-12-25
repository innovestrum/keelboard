//! The templates that agents save (ADR-0017), and which one an ask keeps. An ask of a saved template has its
//! version in `templateVersion`, an answer made with it in `template`, and an older version stays for as long as
//! one of them needs it. keelboard's own aren't stored: they are version 0 of their names.
//!
//! In the event log the name of a template stands in the payload: a subject is always an ask.

use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde_json::{json, Value};

use super::{append, is_id, merge, str_field, Store};
use crate::error::{Error, Result};
use crate::model::{Actor, Role, TemplateFile, TemplateInfo, Versioned};
use crate::templates::file::{is_same, stamped, Sheet, INTERFACE, MAX_TEMPLATE_BYTES};
use crate::templates::{data_lacks, Templates};

/// Only the board writes it into an ask.
pub(super) const VERSION_FIELD: &str = "templateVersion";
/// The version of one that is built into the program.
const OURS: i64 = 0;
/// A list has all templates, and an agent pays for every word of it.
const MAX_ABOUT_CHARS: usize = 300;
const MAX_EXAMPLE_BYTES: usize = 2 * 1024;

impl Store {
    /// The templates that a push can name now, keelboard's own first.
    pub fn templates(&self) -> Result<Vec<TemplateInfo>> {
        let mut stmt = self
            .conn
            .prepare("select name, version, html from templates where is_current order by name")?;
        // One file at a time, of which little is kept: together they may be larger than the memory there is.
        let saved = stmt.query_map([], |r| {
            Ok(info(r.get(0)?, r.get(1)?, r.get_ref(2)?.as_str()?))
        })?;
        let saved = saved.collect::<rusqlite::Result<Vec<_>>>()?;
        let is_saved = |name: &str| saved.iter().any(|saved| saved.name == name);
        let own = self.templates.names().filter(|name| !is_saved(name));
        let own = own.filter_map(|name| Some(info(name.into(), OURS, self.templates.html(name)?)));
        Ok(own.collect::<Vec<_>>().into_iter().chain(saved).collect())
    }

    /// The file of `name`: the current one, or an older `version` while something on the board needs it.
    pub fn template(&self, name: &str, version: Option<i64>) -> Result<TemplateFile> {
        let current = current_version(&self.conn, &self.templates, name)?;
        let html = match version.or(current) {
            Some(version) => {
                file_of(&self.conn, &self.templates, name, version)?.map(|html| (version, html))
            }
            None => None,
        };
        let (version, html) = html.ok_or_else(|| no_template(name, version))?;
        Ok(TemplateFile {
            name: name.into(),
            version,
            html: stamped(&html),
        })
    }

    /// Saves `html` under `name` for every ask that is pushed from now on, and returns its version. The same file
    /// again changes nothing. To replace another one, any role may, and names the version it knows.
    pub fn save_template(
        &mut self,
        role: &Role,
        name: &str,
        html: &str,
        if_version: Option<i64>,
    ) -> Result<i64> {
        let kept = check_file(name, html)?;
        let now = self.now();
        let tx = self.conn.transaction()?;
        match (current_version(&tx, &self.templates, name)?, if_version) {
            (Some(current), given) => {
                let old = file_of(&tx, &self.templates, name, current)?;
                if old.is_some_and(|old| is_same(&stamped(&old), html)) {
                    return Ok(current);
                }
                check_version(name, current, given)?;
            }
            // A mistyped name would become a second template.
            (None, Some(_)) => return Err(no_template(name, None)),
            (None, None) => {}
        }
        let version = last_version(&tx, name)? + 1;
        tx.execute(
            "update templates set is_current = 0 where name = ?1",
            [name],
        )?;
        tx.execute(
            "insert into templates(name, version, is_current, html) values(?1, ?2, 1, ?3)",
            params![name, version, kept],
        )?;
        log(&tx, &now, role, "template.saved", name, version)?;
        sweep(&tx)?;
        tx.commit()?;
        Ok(version)
    }

    /// No push can name it from now on. Asks that are up keep it. A removal that is sent again succeeds.
    pub fn remove_template(&mut self, role: &Role, name: &str, version: i64) -> Result<()> {
        let now = self.now();
        let tx = self.conn.transaction()?;
        match current_saved(&tx, name)? {
            Some(current) => check_version(name, current, Some(version))?,
            None if is_removed(&tx, name, version)? => return Ok(()),
            None if self.templates.html(name).is_some() => {
                return Err(Error::Invalid(format!(
                    "{name} is keelboard's own and stays. To put another in its place, save it as {name} with version {OURS}"
                )))
            }
            None => return Err(no_template(name, None)),
        }
        tx.execute(
            "update templates set is_current = 0 where name = ?1",
            [name],
        )?;
        log(&tx, &now, role, "template.removed", name, version)?;
        sweep(&tx)?;
        tx.commit()?;
        Ok(())
    }

    /// What the example of the ask's template has and its `data` doesn't. Told, not refused: only the
    /// template knows what it can do without.
    pub fn data_lacks(&self, ask: &Value) -> Result<Vec<String>> {
        let Some(name) = str_field(ask, "template") else {
            return Ok(Vec::new());
        };
        let lacks = |example: &Value| data_lacks(example, ask.get("data"));
        if version_in(ask) == OURS {
            return Ok(self.templates.example(name).map(lacks).unwrap_or_default());
        }
        let html = file_of(&self.conn, &self.templates, name, version_in(ask))?;
        let sheet = html.and_then(|html| Sheet::of(&html).ok());
        Ok(sheet.map(|sheet| lacks(&sheet.example)).unwrap_or_default())
    }

    /// The file of the template that the ask `id` keeps.
    pub(super) fn kept_template(&self, id: &str, ask: &Value) -> Result<String> {
        let Some(name) = str_field(ask, "template") else {
            return Err(Error::Invalid(format!("{id} has no template")));
        };
        // Missing if the ask came in an archive from a board that had others.
        file_of(&self.conn, &self.templates, name, version_in(ask))?
            .map_or_else(|| Err(unknown(&self.conn, &self.templates, id, name)?), Ok)
    }

    /// Whether the code of the ask's template is keelboard's own. A file that was saved under one of our names isn't.
    pub(super) fn is_kept_from_us(&self, ask: &Value) -> bool {
        let name = str_field(ask, "template");
        version_in(ask) == OURS && name.is_some_and(|name| self.templates.is_ours(name))
    }
}

/// One that can't be read says so in its place, so that it takes no other out of the list.
fn info(name: String, version: i64, html: &str) -> TemplateInfo {
    let (mut about, example, interface) = match Sheet::of(html) {
        Ok(sheet) => (sheet.about, sheet.example, sheet.interface),
        Err(e) => (format!("Can't be read: {e}"), json!({}), None),
    };
    if let Some((end, _)) = about.char_indices().nth(MAX_ABOUT_CHARS) {
        // A new text: a cut one would keep the room of the whole title.
        about = format!("{}…", &about[..end]);
    }
    let example_bytes = example.to_string().len();
    TemplateInfo {
        name,
        version,
        about,
        example: (example_bytes <= MAX_EXAMPLE_BYTES).then_some(example),
        example_bytes,
        interface: interface.unwrap_or(INTERFACE),
    }
}

/// The template of an ask, as agents and the log have it: a version only if it was saved.
pub(crate) fn named_in(ask: &Value) -> Option<Value> {
    let mut named = json!({ "name": str_field(ask, "template")? });
    if version_in(ask) != OURS {
        named["version"] = version_in(ask).into();
    }
    Some(named)
}

/// The ask as its role has written it, to compare it with another push or to push it again.
pub(crate) fn as_pushed(ask: &Value) -> Value {
    let mut ask = ask.clone();
    if let Some(fields) = ask.as_object_mut() {
        fields.remove(VERSION_FIELD);
    }
    ask
}

/// Gives `doc` the current version of its template. Asked of a new push only: an ask that is up keeps its own.
pub(super) fn keep_current(
    conn: &Connection,
    own: &Templates,
    id: &str,
    doc: &mut Value,
) -> Result<()> {
    let Some(name) = str_field(doc, "template") else {
        return Ok(());
    };
    match current_version(conn, own, name)? {
        None => Err(unknown(conn, own, id, name)?),
        Some(OURS) => Ok(()),
        Some(version) => {
            merge(doc, json!({ VERSION_FIELD: version }));
            Ok(())
        }
    }
}

/// Whether a push of the same ask at its live version means the template: there is another one by now, and
/// without this an agent that has mended it would have to change a word of the ask.
pub(super) fn is_renewal(
    conn: &Connection,
    own: &Templates,
    live: &Versioned,
    if_version: Option<i64>,
) -> Result<bool> {
    let Some(name) = str_field(&live.doc, "template").filter(|_| if_version == Some(live.version))
    else {
        return Ok(false);
    };
    let current = current_version(conn, own, name)?;
    Ok(current.is_some_and(|current| current != version_in(&live.doc)))
}

/// What the payload of `ask.pushed` says: the version of the ask and, if it was saved, its template.
pub(super) fn pushed_payload(version: i64, ask: &Value) -> Value {
    let mut payload = json!({ "version": version });
    if version_in(ask) != OURS {
        payload["template"] = named_in(ask).into();
    }
    payload
}

/// The template `name` as the ask `id` had it at `ask_version`. The log knows it: the ask may have been corrected
/// since the owner marked something.
pub(super) fn as_of(conn: &Connection, id: &str, name: &str, ask_version: i64) -> Result<Value> {
    let sql = "select payload ->> '$.template.version' from events
               where payload ->> '$.template.name' = ?3 and seq = (select max(seq) from events
                            where subject = ?1 and kind = 'ask.pushed' and payload ->> '$.version' <= ?2)";
    let version = conn.query_row(sql, params![id, ask_version, name], |r| r.get::<_, i64>(0));
    let mut named = json!({ "name": name });
    if let Some(version) = version.optional()? {
        named["version"] = version.into();
    }
    Ok(named)
}

/// Deletes the versions that nothing needs any more. In the write that takes the last need away.
pub(super) fn sweep(tx: &Transaction) -> Result<()> {
    tx.execute(
        "delete from templates where not is_current
           and not exists(select 1 from asks
             where doc ->> '$.template' = name and doc ->> '$.templateVersion' = templates.version)
           and not exists(select 1 from answers
             where (doc ->> '$.template.name' = name and doc ->> '$.template.version' = templates.version)
                or (doc ->> '$.later.template.name' = name
                    and doc ->> '$.later.template.version' = templates.version))",
        [],
    )?;
    Ok(())
}

/// Every saved template reads back as a list and a push need it. One for a newer interface may be there: the page says
/// so where it would stand.
pub(crate) fn check_saved(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare("select name, version, html from templates")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let (name, version, html): (String, i64, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
        if !is_id(&name) || version <= OURS {
            return Err(Error::Invalid(
                "a template has no proper name or version".into(),
            ));
        }
        Sheet::of(&html)?;
    }
    Ok(())
}

/// The rules for what an agent saves, in the order in which it can mend them. Returns the file as it is kept.
fn check_file(name: &str, html: &str) -> Result<String> {
    if !is_id(name) {
        return Err(Error::Invalid(
            "the name of a template is up to 64 lower-case letters, digits and -, not starting with -"
                .into(),
        ));
    }
    check_html(name, html)
}

/// The same for the file alone, which `template try` checks before there is a board.
pub(crate) fn check_html(name: &str, html: &str) -> Result<String> {
    let fits = |html: &str| match html.len() {
        size if size > MAX_TEMPLATE_BYTES => Err(Error::TemplateTooBig {
            name: name.into(),
            size,
            limit: MAX_TEMPLATE_BYTES,
        }),
        _ => Ok(()),
    };
    fits(html)?;
    let written_for = Sheet::of(html)?.interface;
    if let Some(wanted) = written_for.filter(|wanted| *wanted > INTERFACE) {
        return Err(Error::NewerInterface {
            name: name.into(),
            wanted,
            known: INTERFACE,
        });
    }
    // With the board's own line too: what `read` gives can be saved again.
    let kept = stamped(html);
    fits(&kept)?;
    Sheet::of(&kept)?;
    Ok(kept)
}

fn check_version(name: &str, current: i64, given: Option<i64>) -> Result<()> {
    let name = name.to_owned();
    match given {
        Some(given) if given == current => Ok(()),
        Some(given) => Err(Error::TemplateMoved {
            name,
            current,
            given,
        }),
        None => Err(Error::TemplateExists { name, current }),
    }
}

/// `None` if the board has no template of that name.
fn current_version(conn: &Connection, own: &Templates, name: &str) -> Result<Option<i64>> {
    let saved = current_saved(conn, name)?;
    Ok(saved.or_else(|| own.html(name).map(|_| OURS)))
}

fn current_saved(conn: &Connection, name: &str) -> Result<Option<i64>> {
    let sql = "select version from templates where name = ?1 and is_current";
    Ok(conn.query_row(sql, [name], |r| r.get(0)).optional()?)
}

fn file_of(conn: &Connection, own: &Templates, name: &str, version: i64) -> Result<Option<String>> {
    if version == OURS {
        return Ok(own.html(name).map(str::to_owned));
    }
    let sql = "select html from templates where name = ?1 and version = ?2";
    let found = conn.query_row(sql, params![name, version], |r| r.get(0));
    Ok(found.optional()?)
}

fn version_in(ask: &Value) -> i64 {
    ask.get(VERSION_FIELD)
        .and_then(Value::as_i64)
        .unwrap_or(OURS)
}

/// The highest number that `name` ever had: one that comes twice would mean two files.
fn last_version(conn: &Connection, name: &str) -> Result<i64> {
    let sql = "select max(
                 (select coalesce(max(version), 0) from templates where name = ?1),
                 (select coalesce(max(payload ->> '$.version'), 0) from events
                  where kind = 'template.saved' and payload ->> '$.template' = ?1))";
    Ok(conn.query_row(sql, [name], |r| r.get(0))?)
}

/// Whether the last thing that happened to `name` is the removal of that version.
fn is_removed(conn: &Connection, name: &str, version: i64) -> Result<bool> {
    let sql = "select kind = 'template.removed' and payload ->> '$.version' = ?2 from events
               where kind in ('template.saved', 'template.removed') and payload ->> '$.template' = ?1
               order by seq desc limit 1";
    let removed = conn.query_row(sql, params![name, version], |r| r.get(0));
    Ok(removed.optional()?.unwrap_or(false))
}

fn unknown(conn: &Connection, own: &Templates, id: &str, name: &str) -> Result<Error> {
    let mut known: Vec<String> = own.names().map(str::to_owned).collect();
    let mut stmt = conn.prepare("select name from templates where is_current")?;
    for name in stmt.query_map([], |r| r.get(0))? {
        known.push(name?);
    }
    known.sort_unstable();
    known.dedup();
    Ok(Error::UnknownTemplate {
        id: id.into(),
        name: name.into(),
        known,
    })
}

fn no_template(name: &str, version: Option<i64>) -> Error {
    Error::NoTemplate {
        name: name.into(),
        version,
    }
}

fn log(
    tx: &Transaction,
    at: &str,
    role: &Role,
    kind: &str,
    name: &str,
    version: i64,
) -> Result<()> {
    let payload = json!({ "template": name, "version": version });
    append(tx, at, Actor::Role(role), kind, None, None, payload).map(drop)
}
