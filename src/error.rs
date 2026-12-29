use std::io;

use thiserror::Error;

use crate::model::{short_id, LongText, Versioned};

/// Every refusal the store can return. Each maps to one retry rule for the caller,
/// so none of them is a generic "failed".
#[derive(Debug, Error)]
pub enum Error {
    #[error("invalid: {0}")]
    Invalid(String),
    /// An ask or answer over [`crate::store::MAX_DOC_BYTES`]; bigger data goes in as a file.
    #[error("{id} takes {size} bytes of JSON, the limit is {limit}")]
    TooBig {
        id: String,
        size: usize,
        limit: usize,
    },
    /// The data a template put into an answer is over [`crate::store::MAX_ANSWER_DATA_BYTES`]. Nothing is cut:
    /// half of an answer looks like an answer.
    #[error("{id}: /data takes {size} bytes of JSON, the limit in an answer is {limit}")]
    AnswerDataTooBig {
        id: String,
        size: usize,
        limit: usize,
    },
    /// Texts no owner would read to the end; what is merely long is accepted with a warning.
    #[error("{id}: {}", list(texts))]
    TooLong { id: String, texts: Vec<LongText> },
    /// TODO(#71): the passkey exists → its check replaces this refusal.
    #[error("ask {0} is sensitive, and this board has no passkey yet to answer it with")]
    NeedsPasskey(String),
    #[error("no ask {0}")]
    NotFound(String),
    /// An ask that has left the board had this id: a new ask takes a new one.
    #[error("the id {0} was used before: take a new one")]
    IdUsed(String),
    /// A write to an existing doc must name the version it read (ADR-0117: nobody overwrites what they haven't read).
    #[error("ask {id} exists at version {current}: name it to overwrite")]
    VersionRequired { id: String, current: i64 },
    #[error("ask {id} is at version {current}, not {given}")]
    Conflict {
        id: String,
        current: i64,
        given: i64,
    },
    /// The answer moved since it was read: record the new one, then settle that.
    #[error("answer {id} is at version {}: read it before settling", current.version)]
    AnswerMoved {
        id: String,
        current: Box<Versioned>,
        given: Option<i64>,
    },
    #[error("ask {0} has no answer to settle: none yet, only \"later\", or reopened by the owner")]
    NotAnswered(String),
    /// The board takes a role's word for what the owner said elsewhere only with something to look at.
    #[error(
        "say where the answer is from: the owner's own words as the quote, a link to them, or both"
    )]
    NoEvidence,
    /// Somebody of the same role was first, perhaps this caller before it lost the reply: `record`
    /// tells. Only the first one may act on the answer.
    #[error("ask {id} was settled at {at}")]
    AlreadySettled {
        id: String,
        at: String,
        record: Option<String>,
    },
    /// The owner has decided, so the ask can't be withdrawn or replaced: settle the answer or, if it is
    /// marked `reopened`, wait for the new one.
    #[error("ask {id} was answered")]
    Answered { id: String, answer: Box<Versioned> },
    #[error("ask {id} belongs to {owner}, not {caller}")]
    WrongRole {
        id: String,
        owner: String,
        caller: String,
    },
    /// What the owner says to it is for that session, and only that one says what they have said elsewhere.
    #[error("ask {0} was put up by another session: only that one can put it off")]
    OtherSession(String),
    /// It stood in the chat of the caller's session, whose hooks would still end it.
    #[error("another session has taken ask {0} over, and the owner's answer goes to that one")]
    Taken(String),
    /// Without one a caller has all asks of its role, and nobody to take them from.
    #[error("your calls name no session of Claude Code, so there is nothing to take over: inbox has all answers of your role")]
    NoSession,
    #[error("ask {id} is {status}")]
    NotOpen { id: String, status: String },
    /// Its role doesn't know yet how it ended, and deleting it would leave nothing to tell.
    #[error("ask {id} is {status}: only a settled or withdrawn one can be deleted")]
    NotEnded { id: String, status: String },
    /// It was reopened and has ended once more since the owner saw it: that end is another one, with
    /// another answer.
    #[error("ask {id} ended at {live}, not at {given}")]
    EndMoved {
        id: String,
        given: String,
        live: String,
    },
    /// It was published, so the owner has it: a draft push or a review comes too late.
    #[error("ask {id} is {status}, no longer a draft")]
    NotDraft { id: String, status: String },
    /// The owner removed it: never an answer, resume nobody with it.
    #[error("ask {0} was removed by the owner")]
    Removed(String),
    /// An answer names the `createdAt` of the ask it was given to; a re-pushed ask is a new ask.
    #[error("answer for {id} was given to the ask created at {given}, the live one was created at {live}")]
    StaleAnswer {
        id: String,
        given: String,
        live: String,
    },
    /// Its role has corrected the ask since the owner saw it: an option may say something else now.
    #[error(
        "ask {id} was corrected, now at version {current}, and the answer is to version {given}"
    )]
    AskCorrected {
        id: String,
        /// Of the last push, see [`crate::Store::pushed_version`].
        current: i64,
        given: i64,
    },
    #[error("a re-push of {0} must keep its createdAt")]
    CreatedAtChanged(String),
    /// The older ask is closed when the new one goes up, so a correction comes too late to name one.
    #[error("a correction of {0} must keep its replaces")]
    ReplacesChanged(String),
    /// Never stored here, gone, only in asks of other roles, or an `upload:<n>` that didn't come with the
    /// push. Which of them isn't said.
    #[error("{id}: {field} names a file that this board doesn't have, that isn't this role's or that didn't come with the push")]
    UnknownFile {
        id: String,
        /// A JSON pointer, as in [`LongText`].
        field: String,
    },
    /// The project's set has no template under that name (ADR-0017). An agent that reads this has a question to ask,
    /// and is to go on with it.
    #[error(
        "{id}: /template: {name} isn't a template of this project. Take one that is, {}, or send the ask without template and data",
        names(known)
    )]
    UnknownTemplate {
        id: String,
        name: String,
        known: Vec<String>,
    },
    /// The owner may have to do something first, elsewhere, and only that session knows (ADR-0032).
    #[error("{0} waits in the chat of its session, and is answered there. What the owner is to decide here is an ask of its own")]
    InChat(String),
    /// Such an ask changes the project's set of templates, and nobody's word for the owner's is enough for that.
    #[error("{0} changes the project's templates: only the owner's own answer on the board's page counts")]
    OnlyOnPage(String),
    /// Not saved here, removed, or an older version that no ask and no answer on the board needs any more.
    #[error("no template {name}{}", version.map(|v| format!(" at version {v}: an older one goes with the last ask and the last answer made with it")).unwrap_or_default())]
    NoTemplate { name: String, version: Option<i64> },
    /// Two agents may have thought of one name.
    #[error("there is another template {name}, at version {current}: name that version to propose yours in its place, or take another name")]
    TemplateExists { name: String, current: i64 },
    #[error("template {name} is at version {current}, not {given}")]
    TemplateMoved {
        name: String,
        current: i64,
        given: i64,
    },
    #[error("template {name} takes {size} bytes, the limit is {limit}: bring large data as a file of the ask")]
    TemplateTooBig {
        name: String,
        size: usize,
        limit: usize,
    },
    /// It could use something that this board doesn't have.
    #[error("template {name} was written for interface {wanted}, and this keelboard has {known}: it needs a newer one")]
    NewerInterface {
        name: String,
        wanted: u32,
        known: u32,
    },
    /// The blobs of open asks and drafts leave too little of `KEELBOARD_BLOB_QUOTA_MIB` for the new ones;
    /// rotation never removes what one of them shows.
    #[error("{size} bytes of files do not fit: the files of open asks and drafts leave {room} bytes of the quota")]
    BlobQuota { size: u64, room: u64 },
    /// The volume ran out of space (or its disk quota) during a write; nothing of the write was kept.
    #[error("the volume is full: {0}")]
    DiskFull(String),
    #[error(transparent)]
    Db(rusqlite::Error),
    #[error(transparent)]
    Io(io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

impl Error {
    /// With the ask's id as its own project writes it: an agent knows no other.
    pub(crate) fn with_short_id(mut self) -> Self {
        if let Error::TooBig { id, .. }
        | Error::AnswerDataTooBig { id, .. }
        | Error::TooLong { id, .. }
        | Error::NeedsPasskey(id)
        | Error::NotFound(id)
        | Error::IdUsed(id)
        | Error::VersionRequired { id, .. }
        | Error::Conflict { id, .. }
        | Error::AnswerMoved { id, .. }
        | Error::NotAnswered(id)
        | Error::AlreadySettled { id, .. }
        | Error::Answered { id, .. }
        | Error::WrongRole { id, .. }
        | Error::OtherSession(id)
        | Error::Taken(id)
        | Error::NotOpen { id, .. }
        | Error::NotEnded { id, .. }
        | Error::EndMoved { id, .. }
        | Error::NotDraft { id, .. }
        | Error::Removed(id)
        | Error::StaleAnswer { id, .. }
        | Error::AskCorrected { id, .. }
        | Error::CreatedAtChanged(id)
        | Error::ReplacesChanged(id)
        | Error::UnknownFile { id, .. }
        | Error::OnlyOnPage(id)
        | Error::InChat(id)
        | Error::UnknownTemplate { id, .. } = &mut self
        {
            *id = short_id(id).to_owned();
        }
        self
    }

    /// Another connection held SQLite's write lock for longer than this one waits. Nothing was
    /// written, and the same call may pass a moment later.
    pub fn is_busy(&self) -> bool {
        matches!(self, Error::Db(e) if e.sqlite_error_code() == Some(rusqlite::ErrorCode::DatabaseBusy))
    }
}

fn list(texts: &[LongText]) -> String {
    let texts: Vec<_> = texts.iter().map(LongText::to_string).collect();
    texts.join("; ")
}

fn names(known: &[String]) -> String {
    match known {
        [] => "none yet".into(),
        _ => known.join(", "),
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        match e.sqlite_error_code() {
            Some(rusqlite::ErrorCode::DiskFull) => Error::DiskFull(e.to_string()),
            _ => Error::Db(e),
        }
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => {
                Error::DiskFull(e.to_string())
            }
            _ => Error::Io(e),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::ffi;

    #[test]
    fn disk_full_is_told_apart_from_other_failures() {
        let sqlite = |code| rusqlite::Error::SqliteFailure(ffi::Error::new(code), None);
        assert!(matches!(
            Error::from(sqlite(ffi::SQLITE_FULL)),
            Error::DiskFull(_)
        ));
        assert!(matches!(
            Error::from(sqlite(ffi::SQLITE_BUSY)),
            Error::Db(_)
        ));
        for kind in [io::ErrorKind::StorageFull, io::ErrorKind::QuotaExceeded] {
            assert!(matches!(
                Error::from(io::Error::from(kind)),
                Error::DiskFull(_)
            ));
        }
        let denied = io::Error::from(io::ErrorKind::PermissionDenied);
        assert!(matches!(Error::from(denied), Error::Io(_)));
    }
}
