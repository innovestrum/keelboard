use std::fmt;

use crate::browser::Browser;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::Error;

/// The name an agent acts under, the project's own choice. Each role touches only its own asks.
///
/// `^[a-z][a-z0-9-]{0,31}$`, the schema's pattern: one spelling per name (no case, space or Unicode
/// lookalikes), safe in a URL, a log line and, with `-` for `_`, a variable name. `owner` is refused:
/// the event log writes the owner under it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Role(String);

impl Role {
    pub fn new(name: impl Into<String>) -> Result<Self, Error> {
        let name = name.into();
        let well_formed = name.len() <= 32
            && name.starts_with(|c: char| c.is_ascii_lowercase())
            && name.bytes().all(is_name_byte);
        if !well_formed || name == OWNER {
            // Not quoted: it can be of any length.
            return Err(Error::Invalid(format!(
                "a role is up to 32 lower-case letters, digits and -, starting with a letter, and not `{OWNER}`"
            )));
        }
        Ok(Role(name))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Role {
    type Error = Error;

    fn try_from(name: String) -> Result<Self, Error> {
        Role::new(name)
    }
}

impl From<Role> for String {
    fn from(role: Role) -> Self {
        role.0
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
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

impl<'a> Actor<'a> {
    pub fn as_str(self) -> &'a str {
        match self {
            Actor::Role(r) => r.as_str(),
            Actor::Owner => OWNER,
            Actor::Board => BOARD,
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

/// What a role says the owner has answered elsewhere, with its evidence: a quote, a link, or both.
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
