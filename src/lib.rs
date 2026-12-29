//! keelboard: a self-contained escalation board for AI agents.
//!
//! The store holds asks, the owner's answers and the event log they project from; the server puts
//! it behind HTTP, with the attachments asks name. `page` is the owner's default page and `api` what
//! it calls. `client` makes the agents' calls, for the command line in `cli`, the MCP server in `mcp` and
//! Claude Code's hook in `hook`. `project` knows which board a project of this computer has, and `wake` has a closed
//! session go on once the owner has answered.

pub mod access;
pub mod api;
pub mod archive;
mod asker;
pub mod backup;
pub mod blobs;
pub mod browser;
pub mod cli;
pub mod client;
pub mod config;
mod data_dir;
pub mod error;
pub mod hook;
pub mod http;
mod language;
pub mod listening;
pub mod mcp;
pub mod model;
mod page;
pub mod project;
pub mod server;
mod session;
pub mod store;
mod templates;
mod waits;
mod wake;

pub use access::{Access, AccessError, Holder, Secret, SignIns};
pub use api::{Api, Door};
pub use archive::ArchiveError;
pub use asker::{Asker, Origin, Said, Whose};
pub use backup::{BackupError, Backups, Health};
pub use blobs::{Blob, BlobId, BlobMeta, Upload, Volume};
pub use client::{Client, ClientError};
pub use config::{ClientConfig, Config, ConfigError};
pub use error::{Error, Result};
pub use language::Language;
pub use model::{
    Actor, AnswerIn, Event, Exchange, LongText, OwnerAuth, Prepared, Problem, ProblemWhen,
    Problems, ProjectKey, Pushed, Relayed, Role, TemplateFile, TemplateInfo, Versioned, Via,
};
pub use server::{Limits, ServerError, Stopped};
pub use store::Store;
pub use templates::Templates;
