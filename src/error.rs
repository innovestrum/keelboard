use thiserror::Error;

/// Every refusal the store can return. Each maps to one retry rule for the caller,
/// so none of them is a generic "failed".
#[derive(Debug, Error)]
pub enum Error {
    #[error("invalid: {0}")]
    Invalid(String),
    #[error("no ask {0}")]
    NotFound(String),
    /// A write to an existing doc must name the version it read (ADR-0117: one role can't overwrite the other's ask).
    #[error("ask {id} exists at version {current}: name it to overwrite")]
    VersionRequired { id: String, current: i64 },
    #[error("ask {id} is at version {current}, not {given}")]
    Conflict {
        id: String,
        current: i64,
        given: i64,
    },
    /// The answer moved since it was read: re-read it before dropping the ask.
    #[error("answer {id} is at version {current:?}, not {given:?}")]
    AnswerMoved {
        id: String,
        current: Option<i64>,
        given: Option<i64>,
    },
    #[error("ask {id} belongs to {owner}, not {caller}")]
    WrongRole {
        id: String,
        owner: String,
        caller: String,
    },
    #[error("ask {id} is {status}")]
    NotOpen { id: String, status: String },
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
    #[error("a re-push of {0} must keep its createdAt")]
    CreatedAtChanged(String),
    #[error(transparent)]
    Db(#[from] rusqlite::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
