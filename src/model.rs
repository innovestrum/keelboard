use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A coordinator role. Each reads, closes and prunes only its own asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Engineering,
    Product,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Engineering => "engineering",
            Role::Product => "product",
        }
    }

    /// An ask from before routing carries no role and reads as engineering.
    pub fn from_doc(v: Option<&str>) -> Role {
        match v {
            Some("product") => Role::Product,
            _ => Role::Engineering,
        }
    }
}

/// Who writes. Agents act as a role; the owner answers, removes and submits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Actor {
    Coordinator(Role),
    Owner,
}

impl Actor {
    pub fn as_str(self) -> &'static str {
        match self {
            Actor::Coordinator(r) => r.as_str(),
            Actor::Owner => "owner",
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
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AnswerIn {
    pub choice: Option<String>,
    #[serde(default)]
    pub note: String,
    /// The `createdAt` of the ask the owner saw.
    #[serde(rename = "for")]
    pub for_created_at: String,
    #[serde(default)]
    pub marks: Option<Value>,
}

/// An open ask with the answer given to it, as `answers_take` hands it to its role.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Answered {
    pub ask: Versioned,
    pub answer: Versioned,
}

/// One line of the append-only log. `seq` is the cursor agents and the page resume from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    pub seq: i64,
    pub at: String,
    pub actor: String,
    pub kind: String,
    pub subject: Option<String>,
    pub coordinator: Option<String>,
    pub payload: Value,
}
