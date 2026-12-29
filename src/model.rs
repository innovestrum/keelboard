use std::collections::BTreeMap;
use std::fmt;

use crate::browser::Browser;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::error::Error;
use crate::waits;

/// Stands between a project and what is in it: `garden-shop:q1`. No name and no id can have it.
const OF: char = ':';

/// Tells a project from the others of one board (ADR-0025), in the pattern of a role's name. It is made from the
/// name of its folder, and stands in front of the ids of its asks.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProjectKey(String);

impl ProjectKey {
    pub fn new(name: impl Into<String>) -> Result<Self, Error> {
        let name = name.into();
        match is_name(&name) {
            true => Ok(ProjectKey(name)),
            false => Err(Error::Invalid(
                "a project is up to 32 lower-case letters, digits and -, starting with a letter"
                    .into(),
            )),
        }
    }

    /// `Garden Shop` is `garden-shop`. A name without a letter that a key can have gets one that is made of the
    /// whole name: the board and a caller each make it by themselves, and it has to be the same.
    pub fn of_name(name: &str) -> Self {
        Self::new(slug(name)).unwrap_or_else(|_| {
            let hash = Sha256::digest(name.trim().to_lowercase());
            let digits: String = hash[..4].iter().map(|byte| format!("{byte:02x}")).collect();
            ProjectKey(format!("project-{digits}"))
        })
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ProjectKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn is_name(name: &str) -> bool {
    name.len() <= 32
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.bytes().all(is_name_byte)
}

/// What is left of `name` in the letters of a role or a project.
pub(crate) fn slug(name: &str) -> String {
    let name = name.to_ascii_lowercase();
    let words = name.split(|c: char| !c.is_ascii_alphanumeric());
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    let name = words.join("-");
    let name = name.trim_start_matches(|c: char| !c.is_ascii_lowercase());
    name[..name.len().min(32)].trim_end_matches('-').to_owned()
}

/// Every ask that a hook of the plugin puts up has an id that begins with it.
pub(crate) const HOOK_PREFIX: &str = "claude-";

/// Whether the id is one that the hooks for Claude's questions in the chat give: `claude-`, 16 hex digits and a number.
pub(crate) fn is_of_hook(id: &str) -> bool {
    let rest = short_id(id).strip_prefix(HOOK_PREFIX);
    let rest = rest.and_then(|rest| rest.split_once('-'));
    rest.is_some_and(|(hash, n)| {
        hash.len() == 16
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
            && !n.is_empty()
            && n.bytes().all(|b| b.is_ascii_digit())
    })
}

/// The ask's id as its own project writes it.
pub(crate) fn short_id(id: &str) -> &str {
    id.split_once(OF).map_or(id, |(_, short)| short)
}

/// The project in front of an ask's id. None for one of the board's own project.
pub(crate) fn project_in(id: &str) -> Option<&str> {
    id.split_once(OF).map(|(project, _)| project)
}

/// The full id of the ask that is called `short` in the project of the ask `id`.
pub(crate) fn id_beside(id: &str, short: &str) -> String {
    match project_in(id) {
        Some(project) => format!("{project}{OF}{short}"),
        None => short.into(),
    }
}

/// The name an agent acts under, the project's own choice. Each role touches only its own asks.
///
/// `^[a-z][a-z0-9-]{0,31}$`, the schema's pattern: one spelling per name (no case, space or Unicode
/// lookalikes), safe in a URL, a log line and, with `-` for `_`, a variable name. `owner` is refused:
/// the event log writes the owner under it.
///
/// It belongs to a project, without one to the board's own: two of one name in two projects are two roles, and
/// neither reaches an ask of the other.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Role {
    project: Option<ProjectKey>,
    name: String,
}

impl Role {
    pub fn new(name: impl Into<String>) -> Result<Self, Error> {
        let name = name.into();
        if !is_name(&name) || name == OWNER {
            // Not quoted: it can be of any length.
            return Err(Error::Invalid(format!(
                "a role is up to 32 lower-case letters, digits and -, starting with a letter, and not `{OWNER}`"
            )));
        }
        Ok(Role {
            project: None,
            name,
        })
    }

    /// The role of this name in `project`.
    #[must_use]
    pub fn of(self, project: Option<ProjectKey>) -> Self {
        Role { project, ..self }
    }

    /// The name alone, as it stands in an ask.
    pub fn as_str(&self) -> &str {
        &self.name
    }

    pub fn project(&self) -> Option<&ProjectKey> {
        self.project.as_ref()
    }

    /// With its project, as a caller sends it and the store keeps it: `garden-shop:engineering`.
    pub fn key(&self) -> String {
        format!("{}{}", self.prefix(), self.name)
    }

    /// The same back from [`Role::key`].
    pub(crate) fn from_key(key: &str) -> Result<Self, Error> {
        let (project, name) = with_project(key)?;
        Ok(Role::new(name)?.of(project))
    }

    /// What stands in front of the ids of its project.
    pub(crate) fn prefix(&self) -> String {
        let project = self.project.as_ref();
        project.map_or(String::new(), |project| format!("{project}{OF}"))
    }

    /// The full id of the ask that this role calls `id`. It may write the whole of it, as it stands in the link to
    /// the page. Another project's ask isn't there for it.
    pub(crate) fn full_id(&self, id: &str) -> Result<String, Error> {
        let prefix = self.prefix();
        let short = id.strip_prefix(&prefix).unwrap_or(id);
        match short.contains(OF) {
            true => Err(Error::NotFound(short.into())),
            false => Ok(format!("{prefix}{short}")),
        }
    }
}

/// `garden-shop:engineering` is the project and what is said to be in it, `engineering` only that.
pub(crate) fn with_project(said: &str) -> Result<(Option<ProjectKey>, &str), Error> {
    Ok(match said.split_once(OF) {
        Some((project, rest)) => (Some(ProjectKey::new(project)?), rest),
        None => (None, said),
    })
}

impl TryFrom<String> for Role {
    type Error = Error;

    fn try_from(name: String) -> Result<Self, Error> {
        Role::new(name)
    }
}

impl From<Role> for String {
    fn from(role: Role) -> Self {
        role.name
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

/// What role names and ask ids are made of.
pub(crate) fn is_name_byte(b: u8) -> bool {
    matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-')
}

const OWNER: &str = "owner";

/// Not a role name either, so no role can pass for the board in the log.
const BOARD: &str = "@board";

/// Who writes. Agents act as a role; the owner answers, removes and reopens; the board itself clears
/// asks whose time is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Actor<'a> {
    Role(&'a Role),
    Owner,
    Board,
}

impl Actor<'_> {
    /// As the log has it: a role with its project.
    pub fn key(self) -> String {
        match self {
            Actor::Role(role) => role.key(),
            Actor::Owner => OWNER.into(),
            Actor::Board => BOARD.into(),
        }
    }
}

/// A stored doc with the version a later write must name.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Versioned {
    pub id: String,
    pub version: i64,
    pub doc: Value,
}

impl Versioned {
    /// Its role is still working on it: agents may read it, for the owner it doesn't exist.
    pub fn is_draft(&self) -> bool {
        self.doc.get("status").and_then(Value::as_str) == Some("draft")
    }

    /// What waits in a session's chat, a question at the end of a message or a permission prompt, as the plugin's hook
    /// puts it up, also if an agent has
    /// corrected it since and left its `refs`. What a dialog there asks names its `call`.
    pub(crate) fn is_from_message(&self) -> bool {
        let refs = &self.doc["refs"];
        is_of_hook(&self.id) && refs["session"].is_string() && refs["call"].is_null()
    }

    /// Of these, one about a permission prompt.
    pub(crate) fn is_from_prompt(&self) -> bool {
        self.is_from_message() && waits::is_for_permission(&self.doc["refs"])
    }
}

/// How the board knew the owner. It writes it down with what they did (ADR-0008).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerAuth {
    /// Signed in with the owner's key.
    OwnerKey,
    /// At the home door, which asks for no key (ADR-0019).
    Local,
}

impl OwnerAuth {
    pub fn as_str(self) -> &'static str {
        match self {
            OwnerAuth::OwnerKey => "owner-key",
            OwnerAuth::Local => "local",
        }
    }
}

/// How an answer came (ADR-0020). An answer without it is from a board that didn't write it down yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Via {
    /// The board's own page sent it, or a caller that says so.
    Page {
        #[serde(skip_serializing_if = "Option::is_none")]
        browser: Option<Browser>,
    },
    /// A program did, without the page.
    Direct,
    /// The owner gave it elsewhere, and this role has put it here (ADR-0021).
    Relayed {
        role: Role,
        /// Where the owner said it: an address, or a text.
        #[serde(skip_serializing_if = "Option::is_none")]
        link: Option<String>,
    },
}

/// What a role says the owner has answered elsewhere, or put off there, with its evidence: a quote, a link, or both.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Relayed {
    pub id: String,
    /// The version of the ask.
    pub version: i64,
    /// The key of an option. Without it the quote is the answer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub choice: Option<String>,
    /// In its place on an ask that takes `several`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub choices: Option<Vec<String>>,
    /// The owner's own words. They stand in the answer as its note.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// Where the decision was written down, as with a settling.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record: Option<String>,
    /// In place of an answer: they have said that they answer later. An older board doesn't know the field.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub later: bool,
}

/// What the owner sends from the page.
#[derive(Debug, Clone, Default)]
pub struct AnswerIn {
    pub choice: Option<String>,
    /// In its place on an ask that takes `several`: the keys, and none of them if it is empty.
    pub choices: Option<Vec<String>>,
    pub note: String,
    /// The `createdAt` of the ask the owner saw.
    pub for_created_at: String,
    /// The version of the ask the owner saw. A settling and a reopening since then don't matter, a
    /// correction does.
    pub ask_version: i64,
    /// What the ask's template made for this answer.
    pub prepared: Option<Prepared>,
    /// Never from what was sent. `None` is a caller in this process that asked for no key.
    pub auth: Option<OwnerAuth>,
    /// `None` if it isn't known.
    pub via: Option<Via>,
}

/// What a template adds to the owner's answer (ADR-0017): words and data that belong together.
#[derive(Debug, Clone, Default)]
pub struct Prepared {
    /// For the owner, who has read them before they are sent.
    pub words: String,
    /// For the agent, and the template's own memory: stored and returned, never interpreted.
    pub data: Map<String, Value>,
    /// The key of the option they were made for. Without it they go with any answer.
    pub words_for: Option<String>,
    /// The name of the template that made them.
    pub template: Option<String>,
    /// The version of the ask they were made for. The owner may keep them through a correction.
    pub made_for: Option<i64>,
}

/// What went wrong in an ask's template, as the owner's page saw it. Text of a program, so it is data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Problem {
    pub what: String,
    /// In the template's own file, counted from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    pub when: ProblemWhen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProblemWhen {
    #[serde(rename = "while loading")]
    Loading,
    #[serde(rename = "in use")]
    InUse,
}

/// All that is known of them, for the ask as it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problems {
    /// The version of the last push.
    pub ask_version: i64,
    pub seen: Vec<Problem>,
}

/// An ask with the answer given to it, if there is one: what its role reads, settles or takes back.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Exchange {
    pub ask: Versioned,
    pub answer: Option<Versioned>,
}

/// A text of an ask that is over `limit`. Both numbers count characters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LongText {
    /// Where it is in the ask, as a JSON pointer: `/options/0/label`.
    pub field: String,
    pub length: usize,
    pub limit: usize,
}

impl fmt::Display for LongText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let LongText {
            field,
            length,
            limit,
        } = self;
        write!(
            f,
            "{field} is {length} characters long, the limit is {limit}"
        )
    }
}

/// An ask that was pushed or published. The same call again returns the same.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pushed {
    pub ask: Versioned,
    /// The ask it took the place of, while that is on the board, with the owner's "later" if any.
    pub replaced: Option<Exchange>,
    /// Accepted, but longer than reads well on a phone.
    pub long: Vec<LongText>,
}

/// One line of the append-only log. `seq` is the cursor agents and the page resume from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    pub seq: i64,
    pub at: String,
    pub actor: String,
    pub kind: String,
    pub subject: Option<String>,
    /// The role whose ask it is about.
    pub role: Option<String>,
    pub payload: Value,
}

/// What the page knows of a project beside its asks (ADR-0025).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectInfo {
    pub key: ProjectKey,
    /// The name of its folder, or another one that the owner has given it. None until it has said that, and for the
    /// board's own project, whose name is in the board's settings.
    pub name: Option<String>,
    /// Where the refs of its asks lead, as in `KEELBOARD_REF_LINKS`.
    pub ref_links: BTreeMap<String, String>,
    /// Its place in the order in which the board has first seen them, from 0.
    pub seen: i64,
    /// Two of its name, which no other project has.
    pub letters: String,
}

/// A template that a push can name, without its file.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateInfo {
    pub name: String,
    /// 0 for one of keelboard's own.
    pub version: i64,
    /// Its `<title>`, up to 300 characters and then a "…".
    pub about: String,
    /// Of the `data` it takes. A name in it that ends in `?` may be left out. `None` if it is over 2 KiB.
    pub example: Option<Value>,
    pub example_bytes: usize,
    /// The version of the interface it was written for.
    pub interface: u32,
}

/// The file of a template, in one version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateFile {
    pub name: String,
    pub version: i64,
    pub html: String,
}
