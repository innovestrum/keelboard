use std::fmt;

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

/// What the owner sends from the page.
#[derive(Debug, Clone, Default)]
pub struct AnswerIn {
    pub choice: Option<String>,
    pub note: String,
    /// The `createdAt` of the ask the owner saw.
    pub for_created_at: String,
    /// The project's own data, as on an ask: stored and returned, never interpreted.
    pub project: Option<Map<String, Value>>,
}

/// An ask with the answer given to it, if there is one: what its role reads, settles or takes back.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Exchange {
    pub ask: Versioned,
    pub answer: Option<Versioned>,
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
