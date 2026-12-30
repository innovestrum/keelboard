//! `manage-templates` and its six actions (ADR-0017). `guide` and `try` need no board, so they ask for no token either.

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use serde_json::Value;

use super::agent::{note, wrong, AgentCommand, Arguments, Parsed};
use crate::client::{try_template, Client, ClientError};
use crate::templates::guide;

const COMMANDS: &str = include_str!("template.txt");

#[derive(Debug, PartialEq, Eq)]
pub enum TemplateCommand {
    Guide,
    List,
    Try {
        file: PathBuf,
        data: Option<PathBuf>,
        out: Option<PathBuf>,
    },
    Save {
        name: String,
        file: PathBuf,
        version: Option<i64>,
        data: Option<PathBuf>,
    },
    Read {
        name: String,
        version: Option<i64>,
        out: Option<PathBuf>,
    },
    Remove {
        name: String,
        version: i64,
    },
}

pub(super) fn parse(mut args: Arguments) -> Parsed {
    use TemplateCommand::{Guide, List, Read, Remove, Save, Try};
    let version = args.number("--version")?;
    let mut path = |name| args.take(name).map(PathBuf::from);
    let (data, out) = (path("--data"), path("--out"));
    let words = args.all_words()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let command = match (&words[..], version, data, out) {
        (["guide"], None, None, None) => Guide,
        (["list"], None, None, None) => List,
        (["try", file], None, data, out) => Try {
            file: file.into(),
            data,
            out,
        },
        (["save", name, file], version, data, None) => Save {
            name: (*name).into(),
            file: file.into(),
            version,
            data,
        },
        (["read", name], version, None, out) => Read {
            name: (*name).into(),
            version,
            out,
        },
        (["remove", name], Some(version), None, None) => Remove {
            name: (*name).into(),
            version,
        },
        _ => {
            return wrong(
                "the command is: manage-templates guide | list | try <file.html> [--data <ask.json>] [--out <file>] \
                 | save <name> <file.html> [--data <ask.json>] [--version <n>] | read <name> [--version <n>] [--out <file>] \
                 | remove <name> --version <n>",
            )
        }
    };
    Ok(AgentCommand::Template(command))
}

impl TemplateCommand {
    /// What needs no board; `None` is for [`TemplateCommand::call`].
    pub(super) fn here(&self) -> Option<Result<Value, ClientError>> {
        match self {
            TemplateCommand::Try { file, data, out } => {
                Some(try_template(file, data.as_deref(), out.as_deref()))
            }
            _ => None,
        }
    }

    pub(super) fn call(self, client: &Client) -> Result<Value, ClientError> {
        match self {
            TemplateCommand::Save {
                name,
                file,
                version,
                data,
            } => client.save_template(&name, &file, version, data.as_deref()),
            TemplateCommand::Read { name, version, out } => {
                client.read_template(&name, version, out.as_deref())
            }
            TemplateCommand::Remove { name, version } => client.remove_template(&name, version),
            _ => client.templates(),
        }
    }
}

/// The one command that prints text and no JSON: it is read, not parsed.
pub(super) fn print_guide() -> ExitCode {
    let mut out = io::stdout().lock();
    match out
        .write_all(guide(COMMANDS).as_bytes())
        .and_then(|()| out.flush())
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            note(&format!("the guide could not be written out: {e}"));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_is_small() {
        let size = guide(COMMANDS).len();
        assert!(size <= 5 * 1024, "{size} bytes");
    }
}
