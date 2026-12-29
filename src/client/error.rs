//! Why a call failed: what the agent does next ([`Class`]), and the exact case in `code`, the board's own
//! or one of ours.

use std::io;

use serde_json::{json, Map, Value};
use thiserror::Error;

use super::token::TokenError;

/// What to do about a failure. The numbers are the exit codes (ADR-0015); a new `code` of the board falls
/// into one of them by its status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// The board or this computer is at fault.
    Failed = 1,
    /// What was sent is wrong: mend it.
    Mend = 2,
    /// Nothing wrong with the call, but the board refuses it as things stand.
    Refused = 3,
    /// No reply, or no room now: later.
    Away = 4,
    /// Address, token, permission or an older board: that takes a person.
    Setup = 5,
}

/// The board's own refusal.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub status: u16,
    pub code: String,
    /// All it brings, `code` and `message` included.
    pub body: Map<String, Value>,
}

#[derive(Debug, Error)]
pub enum ClientError {
    #[error(transparent)]
    Token(#[from] TokenError),
    #[error("{}", .0.message())]
    Refused(Refusal),
    #[error("no board answers at {address}: {source}")]
    Unreachable { address: String, source: io::Error },
    #[error("the board at {address} got the call, but its reply didn't come through ({source}). It may have been done. The same again is safe")]
    NoReply { address: String, source: io::Error },
    #[error("what answers at {address} is no keelboard: {why}")]
    NotABoard { address: String, why: String },
    #[error("{0}")]
    Ask(String),
    #[error("{path}: {why}")]
    File { path: String, why: String },
    #[error("{path} could not be saved: {source}")]
    Save { path: String, source: io::Error },
}

impl Refusal {
    pub fn message(&self) -> &str {
        let message = self.body.get("message").and_then(Value::as_str);
        message.unwrap_or_default()
    }

    /// Whether the same call can succeed a moment later.
    pub(super) fn is_passing(&self) -> bool {
        matches!(&*self.code, "busy" | "stopping")
    }

    fn class(&self) -> Class {
        match (&*self.code, self.status) {
            ("unknown_call", _) => Class::Setup,
            // Leave that id alone. Its token is fine.
            ("wrong_role", _) => Class::Refused,
            ("disk_full", _) => Class::Failed,
            (_, 400 | 413 | 415 | 422) => Class::Mend,
            (_, 401 | 403) => Class::Setup,
            (_, 404 | 409 | 410 | 507) => Class::Refused,
            (_, 408 | 503) => Class::Away,
            _ => Class::Failed,
        }
    }
}

impl ClientError {
    /// What the board would refuse, found out before it is asked.
    pub(super) fn refused(error: crate::Error) -> Self {
        let (status, body) = crate::api::refusal_of(error);
        let code = body.get("code").and_then(Value::as_str);
        let code = code.unwrap_or_default().to_owned();
        ClientError::Refused(Refusal { status, code, body })
    }

    pub fn class(&self) -> Class {
        match self {
            ClientError::Refused(refusal) => refusal.class(),
            ClientError::Ask(_) | ClientError::File { .. } => Class::Mend,
            ClientError::Unreachable { .. } | ClientError::NoReply { .. } => Class::Away,
            ClientError::Token(_) | ClientError::NotABoard { .. } => Class::Setup,
            ClientError::Save { .. } => Class::Failed,
        }
    }

    /// The board's, or one it doesn't use itself.
    pub fn code(&self) -> &str {
        match self {
            ClientError::Refused(refusal) => &refusal.code,
            ClientError::Token(_) => "bad_token",
            ClientError::Unreachable { .. } => "unreachable",
            ClientError::NoReply { .. } => "no_reply",
            ClientError::NotABoard { .. } => "not_a_board",
            ClientError::Ask(_) => "bad_ask",
            ClientError::File { .. } => "bad_file",
            ClientError::Save { .. } => "not_saved",
        }
    }

    /// As the board says a refusal: `code`, `message` and what the caller needs next.
    pub fn to_json(&self) -> Value {
        match self {
            ClientError::Refused(refusal) => refusal.body.clone().into(),
            _ => json!({ "code": self.code(), "message": self.to_string() }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every code of ADR-0014's table, and one that no board has yet.
    #[test]
    fn each_refusal_has_the_class_of_what_the_agent_does_next() {
        let table = [
            (400, "malformed bad_cursor bad_query", Class::Mend),
            (401, "no_token no_role", Class::Setup),
            (403, "not_a_role needs_passkey", Class::Setup),
            (403, "wrong_role", Class::Refused),
            (404, "not_found", Class::Refused),
            (404, "unknown_call", Class::Setup),
            (408, "too_slow", Class::Away),
            (
                409,
                "version_required version_moved id_used created_at_changed replaces_changed draft \
                 not_draft closed not_answered answer_moved answered already_settled taken \
                 no_session in_chat from_later",
                Class::Refused,
            ),
            (410, "removed", Class::Refused),
            (413, "too_big uploads_too_big", Class::Mend),
            (
                422,
                "invalid no_evidence too_long unknown_file unknown_template newer_interface from_later",
                Class::Mend,
            ),
            (500, "internal", Class::Failed),
            (503, "busy stopping", Class::Away),
            (507, "quota_full", Class::Refused),
            (507, "disk_full", Class::Failed),
        ];
        for (status, codes, class) in table {
            for code in codes.split(' ') {
                let refusal = Refusal {
                    status,
                    code: code.into(),
                    body: Map::new(),
                };
                assert_eq!(refusal.class(), class, "{status} {code}");
            }
        }
    }
}
