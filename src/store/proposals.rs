//! What gets into a project's set of templates or out of it (ADR-0017): an agent proposes it, and the owner says yes
//! or no in an ordinary ask that shows it. The set goes by the answer that stands. Nothing but an answer from the
//! board's page counts, and the texts of such an ask are the board's: no agent can say what "yes" means.

use rusqlite::{params, Connection, OptionalExtension, ToSql, Transaction};
use serde_json::{json, Map, Value};

use super::templates::{self, current_saved, current_version, set_of, OURS};
use super::{
    agents, append, check_pushed, drafts, files, is_decision, is_used, marks, merge, put_ask,
    read_answer, read_ask, rules, Store,
};
use crate::asker::Asker;
use crate::blobs::{path_in, Upload};
use crate::error::{Error, Result};
use crate::language::Language;
use crate::model::{short_id, Actor, Pushed, Versioned};
use crate::templates::as_data;
use crate::templates::document::TEXTS;
use crate::templates::file::{is_same, stamped, Sheet};

/// The option that brings the change.
pub(super) const YES: &str = "a";
pub(super) const NO: &str = "b";

/// A template as an agent proposes it.
#[derive(Debug, Clone, Copy, Default)]
pub struct NewTemplate<'a> {
    pub name: &'a str,
    pub html: &'a str,
    /// The one that is there, to put this in its place.
    pub if_version: Option<i64>,
    /// An ask to show it with, `data` and all. Without it the template shows its own example.
    pub example: Option<&'a Map<String, Value>>,
    /// The files that the example names, as in [`Store::push_with_files`].
    pub uploads: &'a [Upload],
}

/// What a proposal has led to.
#[derive(Debug, Clone, PartialEq)]
pub struct Proposed {
    /// Of the template that it is about.
    pub version: i64,
    /// The ask that is before the owner. `None` if the set is like this already.
    pub ask: Option<Pushed>,
}

/// A row of the table.
struct Proposal {
    project: String,
    name: String,
    /// [`OURS`] takes the saved one out: then keelboard's own of that name is back, if there is one.
    version: i64,
    /// While the owner's yes stands: which one it is among those for this name, in the order they came.
    taken: Option<i64>,
    /// What stood there before it. `None` beside `taken` once a later yes can't be taken back any more.
    instead_of: Option<i64>,
    /// What the template gets in place of the ask's own texts, as JSON.
    example: Option<String>,
}

/// A proposal on its way to the owner.
struct Wish<'a> {
    by: &'a Asker,
    name: &'a str,
    version: i64,
    doc: Value,
    example: Option<String>,
    new: &'a [files::NewFile<'a>],
}

impl Store {
    /// Asks the owner whether the template may come into the set of `by`'s project. The same again gives the same
    /// ask, and another file or example takes the place of one that the owner hasn't answered.
    pub fn propose_template(
        &mut self,
        by: impl Into<Asker>,
        template: NewTemplate,
        language: Language,
    ) -> Result<Proposed> {
        let by = by.into();
        let NewTemplate { name, html, .. } = template;
        let kept = templates::check_file(name, html)?;
        let set = set_of(&by.role);
        let now = self.now();
        let tx = self.conn.transaction()?;
        let current = current_version(&tx, &self.templates, set, name)?;
        if let Some(version) = current {
            let old = templates::file_of(&tx, &self.templates, set, name, version)?;
            if old.is_some_and(|old| is_same(&stamped(&old), html)) {
                return Ok(Proposed { version, ask: None });
            }
            templates::check_version(name, version, template.if_version)?;
        } else if template.if_version.is_some() {
            // A mistyped name would become a second template.
            return Err(templates::no_template(name, None));
        }
        let words = Words::of(language, name);
        let mut sheet = Sheet::of(&kept)?;
        sheet.about = templates::in_short(sheet.about);
        let (example, data) = example_for(&template, &sheet, &words)?;
        let mut doc = match current {
            None => words.ask("new", None),
            Some(_) => words.ask("changed", None),
        };
        doc["context"] = json!([words.about(&sheet.about), words.say("example")]);
        doc["template"] = name.into();
        doc["data"] = data;
        let new = files::take_in(&tx, name, &mut doc, template.uploads)?;
        let example = Some(example.to_string());
        let pending = pending(&tx, &by, name)?;
        if let Some((known, live)) = &pending {
            let file = templates::file_of(&tx, &self.templates, set, name, known.version)?;
            if known.version != OURS
                && known.example == example
                && file.is_some_and(|file| is_same(&file, &kept))
                && files::same_content(&tx, &*self.volume, &new, &doc["data"], &live.doc["data"])?
            {
                return known.again(&tx, live.clone());
            }
        }
        let version = templates::last_version(&tx, set, name)? + 1;
        tx.execute(
            "insert into templates(project, name, version, is_current, html) values(?1, ?2, ?3, 0, ?4)",
            params![set, name, version, kept],
        )?;
        let wish = Wish {
            by: &by,
            name,
            version,
            doc,
            example,
            new: &new,
        };
        let ask = wish.put_up(&tx, &now, pending.map(|(_, live)| live))?;
        files::commit_with(tx, &mut *self.volume, self.blob_quota, &now, &new)?;
        Ok(Proposed {
            version,
            ask: Some(ask),
        })
    }

    /// Asks the owner whether the saved template `name` may go out of the set of `by`'s project. One that is out
    /// already is what the agent wants.
    pub fn propose_removal(
        &mut self,
        by: impl Into<Asker>,
        name: &str,
        version: i64,
        language: Language,
    ) -> Result<Proposed> {
        let by = by.into();
        let set = set_of(&by.role);
        let now = self.now();
        let tx = self.conn.transaction()?;
        let is_ours = self.templates.html(name).is_some();
        let pending = pending(&tx, &by, name)?;
        match current_saved(&tx, set, name)? {
            Some(current) => templates::check_version(name, current, Some(version))?,
            None if pending.as_ref().is_some_and(|(known, _)| known.version == version) => {
                return Err(Error::Invalid(format!(
                    "{name} at version {version} still waits for the owner: withdraw its ask"
                )))
            }
            None if version > OURS && version <= templates::last_version(&tx, set, name)? => {
                return Ok(Proposed { version, ask: None })
            }
            None if is_ours => {
                return Err(Error::Invalid(format!(
                    "{name} is keelboard's own and stays. To propose another in its place, save it as {name} with version {OURS}"
                )))
            }
            None => return Err(templates::no_template(name, None)),
        }
        if let Some((known, live)) = pending.as_ref().filter(|(known, _)| known.version == OURS) {
            let again = known.again(&tx, live.clone())?;
            return Ok(Proposed { version, ..again });
        }
        let doc = Words::of(language, name).ask("out", is_ours.then_some("outOurs"));
        let wish = Wish {
            by: &by,
            name,
            version: OURS,
            doc,
            example: None,
            new: &[],
        };
        let ask = wish.put_up(&tx, &now, pending.map(|(_, live)| live))?;
        tx.commit()?;
        Ok(Proposed {
            version,
            ask: Some(ask),
        })
    }

    /// The options that the template of the ask `id` gets, if that is a proposal: they aren't the ask's own.
    pub(crate) fn proposed_options(&self, id: &str) -> Result<Option<Value>> {
        let example = find(&self.conn, id)?.and_then(|proposal| proposal.example);
        let Some(example) = example else {
            return Ok(None);
        };
        let mut example: Map<String, Value> = serde_json::from_str(&example)?;
        example.retain(|field, _| matches!(&**field, "options" | "recommended" | "several"));
        Ok(Some(example.into()))
    }
}

impl Proposal {
    /// It is before the owner already.
    fn again(&self, conn: &Connection, live: Versioned) -> Result<Proposed> {
        Ok(Proposed {
            version: self.version,
            ask: Some(drafts::pushed(conn, live)?),
        })
    }
}

/// An ask of the board's own words on its way to the owner, in place of the `older` one if there is any.
pub(super) struct Wanted<'a> {
    pub by: &'a Asker,
    pub id: String,
    pub doc: Value,
    pub older: Option<Versioned>,
}

/// It is among the asks, and nobody has been told yet.
pub(super) struct Put(Versioned);

impl std::ops::Deref for Put {
    type Target = Versioned;

    fn deref(&self) -> &Versioned {
        &self.0
    }
}

impl Wanted<'_> {
    pub fn put(self, tx: &Transaction, now: &str, new: &[files::NewFile]) -> Result<Put> {
        self.put_with(tx, now, new, json!({}))
    }

    /// `marks` are fields that only the board writes, so no check of a push sees them.
    fn put_with(
        self,
        tx: &Transaction,
        now: &str,
        new: &[files::NewFile],
        marks: Value,
    ) -> Result<Put> {
        let Wanted {
            by,
            id,
            mut doc,
            older,
        } = self;
        let role = &by.role;
        doc["role"] = role.as_str().into();
        doc["createdAt"] = now.into();
        if let Some(older) = older {
            doc["replaces"] = short_id(&older.id).into();
            drafts::replace_older(tx, now, by, &id, &doc)?;
        }
        check_pushed(role, short_id(&id), &doc)?;
        agents::check_files(tx, by, &id, &doc, new)?;
        merge(&mut doc, marks);
        if let Some(project) = role.project() {
            marks::meet(tx, project.as_str(), project.as_str())?;
        }
        let ask = Versioned {
            id,
            version: 1,
            doc,
        };
        put_ask(tx, by, &ask)?;
        Ok(Put(ask))
    }
}

impl Put {
    pub fn tell(self, tx: &Transaction, now: &str, by: &Asker) -> Result<Pushed> {
        let Put(ask) = self;
        let payload = templates::pushed_payload(ask.version, &ask.doc);
        let by = Actor::Role(&by.role);
        append(tx, now, by, "ask.pushed", Some(&ask), payload)?;
        templates::sweep(tx)?;
        drafts::pushed(tx, ask)
    }
}

impl Wish<'_> {
    /// Writes the ask and what it is about, in place of the `older` one if there is any.
    fn put_up(self, tx: &Transaction, now: &str, older: Option<Versioned>) -> Result<Pushed> {
        let Wish {
            by,
            name,
            version,
            doc,
            ..
        } = self;
        let role = &by.role;
        let wanted = Wanted {
            by,
            id: fresh_id(tx, by, name, version)?,
            doc,
            older,
        };
        let marks = match version {
            OURS => json!({}),
            version => json!({ templates::VERSION_FIELD: version }),
        };
        let ask = wanted.put_with(tx, now, self.new, marks)?;
        tx.execute(
            "insert into proposals(ask, project, name, version, example) values(?1, ?2, ?3, ?4, ?5)",
            params![ask.id, set_of(role), name, version, self.example],
        )?;
        log(
            tx,
            now,
            Actor::Role(role),
            "template.proposed",
            (set_of(role), name, version),
        )?;
        ask.tell(tx, now, by)
    }
}

/// `template-seats-2`, or with more behind it if that was there. A long name is cut: an id has 64 letters.
fn fresh_id(conn: &Connection, by: &Asker, name: &str, version: i64) -> Result<String> {
    let end = if version == OURS {
        "-out".to_owned()
    } else {
        format!("-{version}")
    };
    let mut again = 1;
    loop {
        let end = match again {
            1 => end.clone(),
            _ => format!("{end}-{again}"),
        };
        let room = 64 - "template-".len() - end.len();
        let id = format!("template-{}{end}", &name[..name.len().min(room)]);
        let id = by.role.full_id(&id)?;
        if !is_used(conn, &id)? {
            return Ok(id);
        }
        again += 1;
    }
}

/// The proposal for `name` that `by` has before the owner, without a decision so far.
fn pending(conn: &Connection, by: &Asker, name: &str) -> Result<Option<(Proposal, Versioned)>> {
    let sql = "select ask from proposals p join asks a on a.id = p.ask
               where project = ?1 and name = ?2 and status = 'open' order by a.rowid desc";
    let ask = pending_of(conn, by, sql, &[&set_of(&by.role), &name])?;
    Ok(match ask {
        Some(ask) => find(conn, &ask.id)?.zip(Some(ask)),
        None => None,
    })
}

/// The first ask of those that `sql` gives which is `by`'s own and has no decision so far.
pub(super) fn pending_of(
    conn: &Connection,
    by: &Asker,
    sql: &str,
    params: &[&dyn ToSql],
) -> Result<Option<Versioned>> {
    let mut stmt = conn.prepare(sql)?;
    for id in stmt.query_map(params, |r| r.get::<_, String>(0))? {
        let id = id?;
        let is_own = super::whose::whose(conn, &id)?.is_some_and(|whose| by.owns(&whose));
        let is_decided = read_answer(conn, &id)?.is_some_and(|answer| is_decision(&answer));
        if is_own && !is_decided {
            return read_ask(conn, &id);
        }
    }
    Ok(None)
}

fn find(conn: &Connection, ask: &str) -> Result<Option<Proposal>> {
    let sql =
        "select project, name, version, taken, instead_of, example from proposals where ask = ?1";
    let found = conn.query_row(sql, [ask], |r| {
        Ok(Proposal {
            project: r.get(0)?,
            name: r.get(1)?,
            version: r.get(2)?,
            taken: r.get(3)?,
            instead_of: r.get(4)?,
            example: r.get(5)?,
        })
    });
    Ok(found.optional()?)
}

/// Has the set follow what the owner now says to the ask `id`, if that is a proposal. A yes that is taken back, also
/// after a reopening, brings back what stood there before it, unless a later yes stands in its place.
pub(super) fn decide(tx: &Transaction, now: &str, id: &str, is_yes: bool) -> Result<()> {
    rules::decide(tx, now, id, is_yes)?;
    let Some(proposal) = find(tx, id)? else {
        return Ok(());
    };
    let Proposal {
        project,
        name,
        version,
        ..
    } = &proposal;
    let current = current_saved(tx, project, name)?.unwrap_or(OURS);
    let next = match (is_yes, proposal.taken, proposal.instead_of) {
        // The same yes with another note is no new one.
        (true, Some(_), _) | (false, None, _) => return Ok(()),
        (true, None, _) => {
            tx.execute(
                "update proposals set instead_of = ?2, taken = (select coalesce(max(taken), 0) + 1
                   from proposals where project = ?3 and name = ?4) where ask = ?1",
                params![id, current, project, name],
            )?;
            *version
        }
        (false, Some(taken), before) => {
            tx.execute(
                "update proposals set taken = null, instead_of = null where ask = ?1",
                [id],
            )?;
            let Some(before) = before else {
                return Ok(());
            };
            // The next one must not bring back what the owner has just refused.
            let is_under_another = tx.execute(
                "update proposals set instead_of = ?4 where project = ?1 and name = ?2
                   and taken = (select min(taken) from proposals
                                where project = ?1 and name = ?2 and taken > ?3)",
                params![project, name, taken, before],
            )? > 0;
            if is_under_another {
                current
            } else {
                before
            }
        }
    };
    if next != current {
        tx.execute(
            "update templates set is_current = 0 where project = ?1 and name = ?2",
            [project, name],
        )?;
        tx.execute(
            "update templates set is_current = 1 where project = ?1 and name = ?2 and version = ?3",
            params![project, name, next],
        )?;
        log(tx, now, Actor::Owner, "template.set", (project, name, next))?;
    }
    templates::sweep(tx)
}

/// A proposal is of use for as long as the owner can answer its ask, or reopen it. Once a yes has left the board
/// nothing takes it back, and so nothing under it can come back either.
pub(super) fn sweep(tx: &Transaction) -> Result<()> {
    rules::sweep(tx)?;
    tx.execute(
        "update proposals set instead_of = null
         where taken < (select max(p.taken) from proposals p
                        where p.project = proposals.project and p.name = proposals.name
                          and not exists(select 1 from asks where id = p.ask))",
        [],
    )?;
    let sql = "delete from proposals where not exists(select 1 from asks where id = ask)";
    tx.execute(sql, [])?;
    Ok(())
}

/// Its texts are the board's, and so is what its options mean.
pub(super) fn refuse_push(conn: &Connection, id: &str) -> Result<()> {
    let (about, change) = match find(conn, id)? {
        Some(_) => ("a template", "save the template again"),
        None if rules::proposed(conn, id)?.is_some() => {
            ("the project's rule", "change it with rule set")
        }
        None => return Ok(()),
    };
    Err(Error::Invalid(format!(
        "{} is about {about}: {change}, or withdraw it",
        short_id(id)
    )))
}

/// For an answer that didn't come from the board's page.
pub(super) fn refuse_elsewhere(conn: &Connection, id: &str) -> Result<()> {
    match find(conn, id)?.is_some() || rules::proposed(conn, id)?.is_some() {
        true => Err(Error::OnlyOnPage(id.into())),
        false => Ok(()),
    }
}

/// Puts the example into `doc`, in place of the texts and options that ask for the owner's yes: the template would
/// draw buttons for these.
pub(super) fn put_example(conn: &Connection, id: &str, doc: &mut Value) -> Result<()> {
    let example = find(conn, id)?.and_then(|proposal| proposal.example);
    let (Some(example), Some(doc)) = (example, doc.as_object_mut()) else {
        return Ok(());
    };
    doc.retain(|field, _| !TEXTS.contains(&&**field));
    doc.extend(serde_json::from_str::<Map<String, Value>>(&example)?);
    Ok(())
}

/// Every one reads back as the page needs it.
pub(super) fn check_kept(conn: &Connection) -> Result<()> {
    rules::check_kept(conn)?;
    let mut stmt = conn.prepare("select example from proposals where example is not null")?;
    for example in stmt.query_map([], |r| r.get::<_, String>(0))? {
        serde_json::from_str::<Map<String, Value>>(&example?)?;
    }
    Ok(())
}

/// The texts and options of the example, and its data.
fn example_for(template: &NewTemplate, sheet: &Sheet, words: &Words) -> Result<(Value, Value)> {
    let mut example = template.example.cloned().unwrap_or_default();
    let data = match example.remove("data") {
        Some(data) => data,
        None if names_a_file(&sheet.example) => {
            return Err(Error::Invalid(format!(
                "{}: its example names files, and the owner needs to see real ones: send an ask that has them along (`ask` in the tool, --data <ask.json>)",
                template.name
            )))
        }
        None => as_data(&sheet.example),
    };
    let mut own = words.example(&sheet.about);
    if let Some(own) = own.as_object_mut() {
        // A question without options is one that has none.
        if example.contains_key("question") {
            own.remove("options");
        }
        example = std::mem::take(own).into_iter().chain(example).collect();
    }
    let mut whole = example.clone();
    whole.insert("data".into(), data.clone());
    super::check_unpushed(whole)?;
    example.retain(|field, _| TEXTS.contains(&&**field));
    Ok((example.into(), data))
}

fn names_a_file(example: &Value) -> bool {
    path_in(example).is_some()
        || match example {
            Value::Array(items) => items.iter().any(names_a_file),
            Value::Object(fields) => fields.values().any(names_a_file),
            _ => false,
        }
}

/// `about` is the set, the name and the version there.
fn log(
    tx: &Transaction,
    now: &str,
    actor: Actor,
    kind: &str,
    (project, name, version): (&str, &str, i64),
) -> Result<()> {
    let payload = json!({ "project": project, "template": name, "version": version });
    append(tx, now, actor, kind, None, payload).map(drop)
}

/// What such an ask says, in the language of the owner's page.
struct Words<'a> {
    all: Map<String, Value>,
    name: &'a str,
}

impl<'a> Words<'a> {
    fn of(language: Language, name: &'a str) -> Self {
        Words {
            all: language.words(),
            name,
        }
    }

    fn say(&self, what: &str) -> String {
        let text = self.all.get(&format!("proposal.{what}"));
        let text = text.and_then(Value::as_str).unwrap_or_default();
        text.replacen("{name}", self.name, 1)
    }

    /// The last word is the author's, so nothing in it is taken for a gap.
    fn about(&self, about: &str) -> String {
        self.say("about").replacen("{about}", about, 1)
    }

    /// `then` says what follows from the yes, if it isn't the usual.
    fn ask(&self, what: &str, then: Option<&str>) -> Value {
        let then = then.unwrap_or(what);
        json!({
            "title": self.say(what),
            "question": self.say(&format!("{what}.question")),
            "status": "open",
            "options": [
                { "key": YES, "label": self.say(&format!("{what}.yes")), "detail": self.say(&format!("{then}.then")) },
                { "key": NO, "label": self.say("no"), "detail": self.say("no.then") }
            ]
        })
    }

    fn example(&self, about: &str) -> Value {
        json!({
            "title": about,
            "question": self.say("example.question"),
            "options": [
                { "key": "a", "label": self.say("example.first") },
                { "key": "b", "label": self.say("example.second") }
            ]
        })
    }
}
