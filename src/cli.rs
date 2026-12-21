//! The command line: no arguments serve the board, `export` and `import` move one.

use std::ffi::OsString;
use std::path::PathBuf;

use thiserror::Error;

use crate::archive::{self, ArchiveError};
use crate::config::{Config, ConfigError};
use crate::server::{self, ServerError};

pub const USAGE: &str = "\
usage: keelboard                  serve the board
       keelboard export <file>    write the whole board to a new file; the server may be running
       keelboard import <file>    restore an export into an empty data dir
KEELBOARD_* environment variables configure all three (README, Configure).";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Serve,
    Export(PathBuf),
    Import(PathBuf),
    Help,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UsageError {
    #[error("unknown command {0:?}")]
    Unknown(OsString),
    #[error("{0} takes one file")]
    OneFile(&'static str),
}

/// Why a command failed; `main` prints it and exits 1.
#[derive(Debug, Error)]
pub enum CommandError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Server(#[from] ServerError),
    #[error("export: {0}")]
    Export(ArchiveError),
    #[error("import: {0}")]
    Import(ArchiveError),
}

impl Command {
    /// Parses the arguments after the program name.
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, UsageError> {
        let mut args = args.into_iter();
        let Some(name) = args.next() else {
            return Ok(Command::Serve);
        };
        match name.to_str() {
            Some("export") => one_file("export", args).map(Command::Export),
            Some("import") => one_file("import", args).map(Command::Import),
            Some("help" | "--help" | "-h") => Ok(Command::Help),
            _ => Err(UsageError::Unknown(name)),
        }
    }

    pub fn run(self) -> Result<(), CommandError> {
        match self {
            Command::Help => println!("{USAGE}"),
            Command::Serve => {
                server::run(&Config::from_env()?)?;
            }
            Command::Export(file) => {
                let dir = Config::from_env()?.data_dir;
                let exported = archive::export(&dir, &file).map_err(CommandError::Export)?;
                for id in exported.damaged {
                    eprintln!(
                        "keelboard: blob {id} is missing or damaged in {}, exported without it",
                        dir.display()
                    );
                }
                println!("exported {} to {}", dir.display(), file.display());
                println!("{}", exported.summary);
            }
            Command::Import(file) => {
                let config = Config::from_env()?;
                let dir = config.data_dir;
                let summary = archive::import(&dir, config.blob_quota, &file)
                    .map_err(CommandError::Import)?;
                println!("imported {} into {}", file.display(), dir.display());
                println!("{summary}");
            }
        }
        Ok(())
    }
}

/// A leading `-` is refused, so `export --help` doesn't write a file of that name; `./-x` still works.
fn one_file(
    command: &'static str,
    mut args: impl Iterator<Item = OsString>,
) -> Result<PathBuf, UsageError> {
    match (args.next(), args.next()) {
        (Some(file), None) if !file.is_empty() && !file.as_encoded_bytes().starts_with(b"-") => {
            Ok(file.into())
        }
        _ => Err(UsageError::OneFile(command)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command, UsageError> {
        Command::parse(args.iter().map(OsString::from))
    }

    #[test]
    fn no_arguments_serve() {
        assert_eq!(parse(&[]), Ok(Command::Serve));
    }

    #[test]
    fn export_and_import_take_exactly_one_file() {
        assert_eq!(parse(&["export", "b"]), Ok(Command::Export("b".into())));
        assert_eq!(parse(&["import", "b"]), Ok(Command::Import("b".into())));
        for args in [
            &["export"][..],
            &["export", ""],
            &["export", "a", "b"],
            &["export", "--help"],
        ] {
            assert_eq!(parse(args), Err(UsageError::OneFile("export")), "{args:?}");
        }
        assert_eq!(parse(&["import"]), Err(UsageError::OneFile("import")));
    }

    #[test]
    fn anything_else_is_refused_not_served() {
        for name in ["serve", "Export", "-v", ""] {
            assert_eq!(parse(&[name]), Err(UsageError::Unknown(name.into())));
        }
    }
}
