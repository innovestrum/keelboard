//! A refusal as its caller gets it (ADR-0009, ADR-0014): `code` is what the page or an agent acts on,
//! `message` says it in words, and some carry what the caller needs next.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{json, Map, Value};

use super::json_response;
use crate::error::Error;
use crate::http::CallError;

/// A message can quote what was sent, and an agent pays for every word it reads.
const MAX_MESSAGE_CHARS: usize = 1000;

#[derive(Debug)]
pub(super) struct Refused {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
    /// Beside `code` and `message` in the reply.
    pub more: Map<String, Value>,
}

impl Refused {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        let mut message = message.into();
        if let Some((end, _)) = message.char_indices().nth(MAX_MESSAGE_CHARS) {
            message.truncate(end);
        }
        Refused {
            status,
            code,
            message,
            more: Map::new(),
        }
    }

    pub fn internal(cause: &dyn std::fmt::Display) -> Self {
        eprintln!("keelboard: api: {cause}");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "the board failed; its log says why",
        )
    }

    pub fn with(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.more.insert(name.into(), value.into());
        self
    }

    pub fn body(self) -> Value {
        let mut body = self.more;
        body.insert("code".into(), self.code.into());
        body.insert("message".into(), self.message.into());
        body.into()
    }
}

/// The same for a program that finds out by itself what the board would refuse.
pub(crate) fn refusal_of(e: Error) -> (u16, Map<String, Value>) {
    let refused = Refused::from(e);
    let status = refused.status.as_u16();
    let body = refused.body();
    (status, body.as_object().cloned().unwrap_or_default())
}

impl IntoResponse for Refused {
    fn into_response(self) -> Response {
        (self.status, json_response(&self.body())).into_response()
    }
}

impl From<Error> for Refused {
    fn from(e: Error) -> Self {
        if e.is_busy() {
            return Self::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "busy",
                "another program holds the database: not saved, try again",
            );
        }
        let Some((status, code)) = named(&e) else {
            return Self::internal(&e);
        };
        let e = e.with_short_id();
        let message = match &e {
            // Reworded: a removal gets it too.
            Error::StaleAnswer { id, given, live } => {
                format!("{id} now holds the ask created at {live}, not the one from {given}")
            }
            // Without the other role's name: an agent learns nothing about another role's ask.
            Error::WrongRole { id, .. } => {
                format!(
                    "ask {id} isn't this role's, and the role is the one the token was made for"
                )
            }
            _ => e.to_string(),
        };
        next_step(e).into_iter().fold(
            Self::new(status, code, message),
            |refused, (name, value)| refused.with(name, value),
        )
    }
}

/// `None` is a failure of the board, not a refusal.
fn named(e: &Error) -> Option<(StatusCode, &'static str)> {
    Some(match e {
        Error::Invalid(_) => (StatusCode::UNPROCESSABLE_ENTITY, "invalid"),
        Error::NoEvidence => (StatusCode::UNPROCESSABLE_ENTITY, "no_evidence"),
        Error::TooLong { .. } => (StatusCode::UNPROCESSABLE_ENTITY, "too_long"),
        Error::UnknownFile { .. } => (StatusCode::UNPROCESSABLE_ENTITY, "unknown_file"),
        Error::UnknownTemplate { .. } => (StatusCode::UNPROCESSABLE_ENTITY, "unknown_template"),
        Error::NewerInterface { .. } => (StatusCode::UNPROCESSABLE_ENTITY, "newer_interface"),
        Error::TooBig { .. } | Error::AnswerDataTooBig { .. } | Error::TemplateTooBig { .. } => {
            (StatusCode::PAYLOAD_TOO_LARGE, "too_big")
        }
        Error::NeedsPasskey(_) => (StatusCode::FORBIDDEN, "needs_passkey"),
        Error::OnlyOnPage(_) => (StatusCode::FORBIDDEN, "only_on_page"),
        Error::WrongRole { .. } | Error::OtherSession(_) => (StatusCode::FORBIDDEN, "wrong_role"),
        Error::Taken(_) => (StatusCode::CONFLICT, "taken"),
        Error::InChat(_) => (StatusCode::CONFLICT, "in_chat"),
        Error::NoSession => (StatusCode::CONFLICT, "no_session"),
        Error::NotFound(_) | Error::NoTemplate { .. } => (StatusCode::NOT_FOUND, "not_found"),
        Error::Removed(_) => (StatusCode::GONE, "removed"),
        Error::StaleAnswer { .. } => (StatusCode::CONFLICT, "stale"),
        Error::AskCorrected { .. } => (StatusCode::CONFLICT, "ask_corrected"),
        Error::NotOpen { status, .. } if status == "draft" => (StatusCode::CONFLICT, "draft"),
        Error::NotOpen { .. } => (StatusCode::CONFLICT, "closed"),
        Error::NotDraft { .. } => (StatusCode::CONFLICT, "not_draft"),
        Error::NotEnded { .. } => (StatusCode::CONFLICT, "not_ended"),
        Error::EndMoved { .. } => (StatusCode::CONFLICT, "end_moved"),
        Error::IdUsed(_) => (StatusCode::CONFLICT, "id_used"),
        Error::VersionRequired { .. } | Error::TemplateExists { .. } => {
            (StatusCode::CONFLICT, "version_required")
        }
        Error::Conflict { .. } | Error::TemplateMoved { .. } => {
            (StatusCode::CONFLICT, "version_moved")
        }
        Error::CreatedAtChanged(_) => (StatusCode::CONFLICT, "created_at_changed"),
        Error::ReplacesChanged(_) => (StatusCode::CONFLICT, "replaces_changed"),
        Error::AnswerMoved { .. } => (StatusCode::CONFLICT, "answer_moved"),
        Error::NotAnswered(_) => (StatusCode::CONFLICT, "not_answered"),
        Error::AlreadySettled { .. } => (StatusCode::CONFLICT, "already_settled"),
        Error::Answered { .. } => (StatusCode::CONFLICT, "answered"),
        Error::BlobQuota { .. } => (StatusCode::INSUFFICIENT_STORAGE, "quota_full"),
        Error::DiskFull(_) => (StatusCode::INSUFFICIENT_STORAGE, "disk_full"),
        Error::Db(_) | Error::Io(_) | Error::Json(_) => return None,
    })
}

/// What the caller has to know to go on, besides the answer: that one needs the ask to read well.
fn next_step(e: Error) -> Vec<(&'static str, Value)> {
    match e {
        Error::VersionRequired { current, .. }
        | Error::Conflict { current, .. }
        | Error::TemplateExists { current, .. }
        | Error::TemplateMoved { current, .. }
        | Error::AskCorrected { current, .. } => vec![("version", current.into())],
        Error::TooLong { texts, .. } => vec![("texts", json!(texts))],
        Error::UnknownFile { field, .. } => vec![("field", field.into())],
        Error::AlreadySettled { at, record, .. } => {
            vec![("at", at.into()), ("record", record.into())]
        }
        _ => vec![],
    }
}

impl From<CallError> for Refused {
    fn from(e: CallError) -> Self {
        match e {
            CallError::Closed => Self::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "stopping",
                "the board is stopping: not saved, try again",
            ),
            CallError::Task(_) => Self::internal(&e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The refusals no test over a socket can cause: they need a full disk or a broken database.
    #[test]
    fn a_failed_write_says_what_the_page_can_do() {
        let full = Refused::from(Error::DiskFull("no space".into()));
        assert_eq!(
            (full.status, full.code),
            (StatusCode::INSUFFICIENT_STORAGE, "disk_full")
        );
        let broken = Refused::from(Error::Db(rusqlite::Error::InvalidQuery));
        assert_eq!(
            (broken.status, broken.code),
            (StatusCode::INTERNAL_SERVER_ERROR, "internal")
        );
        assert!(!broken.message.contains("Query"), "{}", broken.message);
        assert_eq!(Refused::from(CallError::Closed).code, "stopping");
    }
}
