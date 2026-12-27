//! The settings of a board of this computer and of a project on it (ADR-0022, ADR-0025): the same variables,
//! written down in place of an environment.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use thiserror::Error;

use super::client::{ClientConfig, ClientConfigError, ROLE_NAME, TOKEN_FILE, URL};
use super::{
    Config, ConfigError, ALLOWED_HOSTS, AUTO_SEND_SECS, BACKUP_DIR, BIND, BLOB_QUOTA_MIB,
    BODY_TIMEOUT_SECS, DRAIN_SECS, HEADER_TIMEOUT_SECS, LANGUAGE, MAX_CONNECTIONS, MAX_PUSH_MIB,
    OUTSIDE_PORT, PANE, PORT, PROJECT_NAME, REF_LINKS, WAKE, WRITE_TIMEOUT_SECS,
};

pub type Settings = BTreeMap<String, String>;

/// Not among them: where the data is, which is given; where the home door listens, which has no key; and a
/// token, which belongs in a file.
const KNOWN: [&str; 21] = [
    ALLOWED_HOSTS,
    AUTO_SEND_SECS,
    BACKUP_DIR,
    BIND,
    BLOB_QUOTA_MIB,
    BODY_TIMEOUT_SECS,
    DRAIN_SECS,
    HEADER_TIMEOUT_SECS,
    LANGUAGE,
    MAX_CONNECTIONS,
    MAX_PUSH_MIB,
    OUTSIDE_PORT,
    PANE,
    PORT,
    PROJECT_NAME,
    REF_LINKS,
    ROLE_NAME,
    TOKEN_FILE,
    URL,
    WAKE,
    WRITE_TIMEOUT_SECS,
];

/// What a project has for itself on the board for all of them.
const OF_A_MEMBER: [&str; 5] = [PANE, PROJECT_NAME, REF_LINKS, ROLE_NAME, WAKE];
/// Who calls: no matter of a board that many call.
const OF_A_CALLER: [&str; 2] = [ROLE_NAME, TOKEN_FILE];

#[derive(Debug, Error)]
pub enum ConnectionError {
    /// Its value isn't repeated: it can be a token.
    #[error("{0} is no setting of a connection. It takes these: {known}", known = KNOWN.join(", "))]
    Unknown(String),
    #[error("{0} is no setting of one project on the board for all: those are {known}. `keelboard board` changes the board, and `keelboard connect` gives the project one of its own", known = OF_A_MEMBER.join(", "))]
    NotOfAMember(String),
    #[error("{0} is a setting of a project, not of the board for all of them: `keelboard join` in the project takes it")]
    NotOfTheBoard(&'static str),
    #[error("{0} takes a whole path, from the / on: the board runs in another folder")]
    NotWhole(&'static str),
    #[error("{0}=0 is a port that changes, and this one is written down")]
    AnyPort(&'static str),
    #[error(transparent)]
    Board(#[from] ConfigError),
    #[error(transparent)]
    Caller(#[from] ClientConfigError),
}

/// The same for the board of all projects.
pub(crate) fn check_board(settings: &Settings) -> Result<(), ConnectionError> {
    let mut callers = OF_A_CALLER.into_iter();
    match callers.find(|name| settings.contains_key(*name)) {
        Some(name) => Err(ConnectionError::NotOfTheBoard(name)),
        None => check_connection(settings),
    }
}

/// The same for one of the projects on it.
pub(crate) fn check_member(settings: &Settings) -> Result<(), ConnectionError> {
    let mut names = settings.keys();
    match names.find(|name| !OF_A_MEMBER.contains(&&***name)) {
        Some(name) => Err(ConnectionError::NotOfAMember(name.clone())),
        None => check_connection(settings),
    }
}

/// Whether a board can start with `settings`, and a caller find it.
pub(crate) fn check_connection(settings: &Settings) -> Result<(), ConnectionError> {
    let mut names = settings.keys();
    if let Some(unknown) = names.find(|name| !KNOWN.contains(&&***name)) {
        return Err(ConnectionError::Unknown(unknown.clone()));
    }
    let value = |name: &str| settings.get(name).map(String::as_str);
    for name in [BACKUP_DIR, TOKEN_FILE] {
        if value(name).is_some_and(|path| !Path::new(path).is_absolute()) {
            return Err(ConnectionError::NotWhole(name));
        }
    }
    for name in [PORT, OUTSIDE_PORT] {
        if value(name).and_then(|port| port.parse().ok()) == Some(0) {
            return Err(ConnectionError::AnyPort(name));
        }
    }
    Config::from_vars(settings.clone())?;
    let mut caller: HashMap<_, _> = settings.clone().into_iter().collect();
    caller.insert(super::PROJECT_DIR.into(), "/project".into());
    ClientConfig::from_vars(&caller)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checked(name: &str, value: &str) -> Result<(), String> {
        let settings = Settings::from([(name.into(), value.into())]);
        check_connection(&settings).map_err(|e| e.to_string())
    }

    #[test]
    fn a_connection_takes_what_a_board_and_a_caller_know_and_opens_no_door() {
        for (name, value) in [
            (PORT, "8082"),
            (LANGUAGE, "uk"),
            (URL, "http://127.0.0.1:8080"),
            (ROLE_NAME, "engineering"),
            (BACKUP_DIR, "/backups"),
        ] {
            assert_eq!(checked(name, value), Ok(()), "{name}");
        }
        for (name, value) in [
            (super::super::HOME_BIND, "0.0.0.0"),
            (super::super::DATA_DIR, "/elsewhere"),
            (super::super::client::TOKEN, "kbr_secret"),
            ("KEELBOARD_LANGAUGE", "uk"),
        ] {
            let refused = checked(name, value).unwrap_err();
            assert!(
                refused.starts_with(&format!("{name} is no setting")),
                "{refused}"
            );
            assert!(!refused.contains("kbr_"), "{refused}");
        }
        for (name, value) in [
            (PORT, "0"),
            (PORT, "x"),
            (OUTSIDE_PORT, "0"),
            (LANGUAGE, "xx"),
            (URL, "http://192.168.1.5:8080"),
            (ROLE_NAME, "Owner!"),
            (BACKUP_DIR, "backups"),
            (TOKEN_FILE, "~/token"),
        ] {
            assert!(checked(name, value).is_err(), "{name}={value}");
        }
    }
}
