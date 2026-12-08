//! keelboard: a self-contained escalation board for AI agents.
//!
//! This crate holds the store: asks, the owner's answers and the event log they project from.
//! The HTTP page, the MCP server and the wake listeners build on it in later steps.

pub mod error;
pub mod model;
pub mod store;

pub use error::{Error, Result};
pub use model::{Actor, AnswerIn, Answered, Event, Role, Versioned};
pub use store::Store;
