//! Each project's set of templates (ADR-0017), and which one an ask keeps. What gets into a set or out of it is in
//! [`super::proposals`]. An ask of a saved template has its version in `templateVersion`, an answer made with it in
//! `template`, and an older version stays for as long as one of them needs it. keelboard's own aren't stored: they
//! are version 0 of their names, in every set.
//!
//! In the event log the name of a template stands in the payload: a subject is always an ask.

use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde_json::{json, Value};

use super::{is_id, merge, proposals, str_field, Store};
use crate::error::{Error, Result};
use crate::model::{project_in, ProjectKey, Role, TemplateFile, TemplateInfo, Versioned};
use crate::templates::file::{stamped, Sheet, INTERFACE, MAX_TEMPLATE_BYTES};
use crate::templates::{data_lacks, Templates};

/// Only the board writes it into an ask.
pub(super) const VERSION_FIELD: &str = "templateVersion";
/// The version of one that is built into the program.
pub(super) const OURS: i64 = 0;
/// A list has all templates, and an agent pays for every word of it.
const MAX_ABOUT_CHARS: usize = 300;
const MAX_EXAMPLE_BYTES: usize = 2 * 1024;

/// Whose set it is, as the tables have it: the board's own project has no key there.
pub(super) fn set_of(role: &Role) -> &str {
    role.project().map_or("", ProjectKey::as_str)
}

/// The same for the ask `id`.
fn set_for(id: &str) -> &str {
    project_in(id).unwrap_or_default()
}

impl Store {
    /// The set of `role`'s project: what its pushes can name now, keelboard's own first.
    pub fn templates(&self, role: &Role) -> Result<Vec<TemplateInfo>> {
        let mut stmt = self.conn.prepare(
            "select name, version, html from templates where project = ?1 and is_current order by name",
        )?;
        // One file at a time, of which little is kept: together they may be larger than the memory there is.
        let saved = stmt.query_map([set_of(role)], |r| {
            Ok(info(r.get(0)?, r.get(1)?, r.get_ref(2)?.as_str()?))
        })?;
        let saved = saved.collect::<rusqlite::Result<Vec<_>>>()?;
        let is_saved = |name: &str| saved.iter().any(|saved| saved.name == name);
        let own = self.templates.names().filter(|name| !is_saved(name));
        let own = own.filter_map(|name| Some(info(name.into(), OURS, self.templates.html(name)?)));
        Ok(own.collect::<Vec<_>>().into_iter().chain(saved).collect())
    }

    /// The file of `name` in the set of `role`'s project; or `version` of it, an older or a proposed one, while
    /// something on the board needs that.
    pub fn template(&self, role: &Role, name: &str, version: Option<i64>) -> Result<TemplateFile> {
        let set = set_of(role);
        let current = current_version(&self.conn, &self.templates, set, name)?;
        let html = match version.or(current) {
            Some(version) => file_of(&self.conn, &self.templates, set, name, version)?
                .map(|html| (version, html)),
            None => None,
        };
        let (version, html) = html.ok_or_else(|| no_template(name, version))?;
        Ok(TemplateFile {
            name: name.into(),
            version,
            html: stamped(&html),
        })
    }

    /// What the example of the ask's template has and its `data` doesn't. Told, not refused: only the
    /// template knows what it can do without.
    pub fn data_lacks(&self, Versioned { id, doc: ask, .. }: &Versioned) -> Result<Vec<String>> {
        let Some(name) = str_field(ask, "template") else {
            return Ok(Vec::new());
        };
        let lacks = |example: &Value| data_lacks(example, ask.get("data"));
        if version_in(ask) == OURS {
            return Ok(self.templates.example(name).map(lacks).unwrap_or_default());
        }
        let html = file_of(
            &self.conn,
            &self.templates,
            set_for(id),
            name,
            version_in(ask),
        )?;
        let sheet = html.and_then(|html| Sheet::of(&html).ok());
        Ok(sheet.map(|sheet| lacks(&sheet.example)).unwrap_or_default())
    }

    /// The file of the template that the ask `id` keeps.
    pub(super) fn kept_template(&self, id: &str, ask: &Value) -> Result<String> {
        let Some(name) = str_field(ask, "template") else {
            return Err(Error::Invalid(format!("{id} has no template")));
        };
        // Missing if the ask came in an archive from a board that had others.
        let set = set_for(id);
        file_of(&self.conn, &self.templates, set, name, version_in(ask))?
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
    let (about, example, interface) = match Sheet::of(html) {
        Ok(sheet) => (sheet.about, sheet.example, sheet.interface),
        Err(e) => (format!("Can't be read: {e}"), json!({}), None),
    };
    let example_bytes = example.to_string().len();
    TemplateInfo {
        name,
        version,
        about: in_short(about),
        example: (example_bytes <= MAX_EXAMPLE_BYTES).then_some(example),
        example_bytes,
        interface: interface.unwrap_or(INTERFACE),
    }
}

pub(super) fn in_short(about: String) -> String {
    match about.char_indices().nth(MAX_ABOUT_CHARS) {
        // A new text: a cut one would keep the room of the whole title.
        Some((end, _)) => format!("{}…", &about[..end]),
        None => about,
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
    match current_version(conn, own, set_for(id), name)? {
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
    let current = current_version(conn, own, set_for(&live.id), name)?;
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
    proposals::sweep(tx)?;
    let is_in_set =
        "iif(instr(id, ':') > 0, substr(id, 1, instr(id, ':') - 1), '') = templates.project";
    let sql = format!(
        "delete from templates where not is_current
           and not exists(select 1 from asks where {is_in_set}
             and doc ->> '$.template' = name and doc ->> '$.templateVersion' = templates.version)
           and not exists(select 1 from answers where {is_in_set}
             and ((doc ->> '$.template.name' = name and doc ->> '$.template.version' = templates.version)
               or (doc ->> '$.later.template.name' = name
                   and doc ->> '$.later.template.version' = templates.version)))
           and not exists(select 1 from proposals p where p.project = templates.project
             and p.name = templates.name and p.instead_of = templates.version)"
    );
    tx.execute(&sql, [])?;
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
pub(super) fn check_file(name: &str, html: &str) -> Result<String> {
    if !is_id(name) {
        return Err(Error::Invalid(
            "the name of a template is up to 64 lower-case letters, digits and -, not starting with -"
                .into(),
        ));
    }
    check_html(name, html)
}

/// The same for the file alone, which `manage-templates try` checks before there is a board.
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

pub(super) fn check_version(name: &str, current: i64, given: Option<i64>) -> Result<()> {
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

/// `None` if the `set` has no template of that name.
pub(super) fn current_version(
    conn: &Connection,
    own: &Templates,
    set: &str,
    name: &str,
) -> Result<Option<i64>> {
    let saved = current_saved(conn, set, name)?;
    Ok(saved.or_else(|| own.html(name).map(|_| OURS)))
}

pub(super) fn current_saved(conn: &Connection, set: &str, name: &str) -> Result<Option<i64>> {
    let sql = "select version from templates where project = ?1 and name = ?2 and is_current";
    Ok(conn.query_row(sql, [set, name], |r| r.get(0)).optional()?)
}

pub(super) fn file_of(
    conn: &Connection,
    own: &Templates,
    set: &str,
    name: &str,
    version: i64,
) -> Result<Option<String>> {
    if version == OURS {
        return Ok(own.html(name).map(str::to_owned));
    }
    let sql = "select html from templates where project = ?1 and name = ?2 and version = ?3";
    let found = conn.query_row(sql, params![set, name, version], |r| r.get(0));
    Ok(found.optional()?)
}

fn version_in(ask: &Value) -> i64 {
    ask.get(VERSION_FIELD)
        .and_then(Value::as_i64)
        .unwrap_or(OURS)
}

/// The highest number that `name` ever had in the `set`: one that comes twice would mean two files. An event without
/// a project is from before there were sets, when each had it.
pub(super) fn last_version(conn: &Connection, set: &str, name: &str) -> Result<i64> {
    let sql = "select max(
                 (select coalesce(max(version), 0) from templates where project = ?1 and name = ?2),
                 (select coalesce(max(payload ->> '$.version'), 0) from events
                  where kind in ('template.saved', 'template.proposed') and payload ->> '$.template' = ?2
                    and coalesce(payload ->> '$.project', ?1) = ?1))";
    Ok(conn.query_row(sql, [set, name], |r| r.get(0))?)
}

fn unknown(conn: &Connection, own: &Templates, id: &str, name: &str) -> Result<Error> {
    let mut known: Vec<String> = own.names().map(str::to_owned).collect();
    let mut stmt = conn.prepare("select name from templates where project = ?1 and is_current")?;
    for name in stmt.query_map([set_for(id)], |r| r.get(0))? {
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

pub(super) fn no_template(name: &str, version: Option<i64>) -> Error {
    Error::NoTemplate {
        name: name.into(),
        version,
    }
}
