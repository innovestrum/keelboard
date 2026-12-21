//! keelboard: a self-contained escalation board for AI agents.
//!
//! The store holds asks, the owner's answers and the event log they project from; the server puts
//! it behind HTTP, with the attachments asks name. `api` is what the board page calls. The page itself, the MCP server and the wake listeners build on both in later steps.

pub mod api;
pub mod archive;
pub mod blobs;
pub mod cli;
pub mod config;
mod data_dir;
pub mod error;
pub mod http;
pub mod model;
pub mod server;
pub mod store;

pub use api::Api;
pub use archive::ArchiveError;
pub use blobs::{Blob, BlobId, BlobMeta, Volume};
pub use config::{Config, ConfigError};
pub use error::{Error, Result};
pub use model::{Actor, AnswerIn, Answered, Event, Role, Versioned};
pub use server::{Limits, ServerError, Stopped};
pub use store::Store;
