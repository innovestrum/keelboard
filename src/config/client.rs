//! What a caller of the board needs from the environment, on the agent's machine: where the board is, and the
//! role's name or its token (ADR-0015, ADR-0019).

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use axum::http::Uri;
use serde_json::{json, Value};
use thiserror::Error;

use super::{variables, ConfigError, Settings};
use crate::client::{Caller, Class, Token, TokenError};
use crate::http::LOOPBACK;
use crate::model::{slug, Role};
use crate::project::{self, Member, Place, Project};

pub const URL: &str = "KEELBOARD_URL";
/// Not `KEELBOARD_ROLE`: that belongs to the agent harness of this repository.
pub const ROLE_NAME: &str = "KEELBOARD_ROLE_NAME";
pub const TOKEN: &str = "KEELBOARD_TOKEN";
pub const TOKEN_FILE: &str = "KEELBOARD_TOKEN_FILE";

/// The folder of the project, from Claude Code's plugin. The role is named after it, and without a connection or
/// another variable nothing is sent.
pub const PROJECT_DIR: &str = "KEELBOARD_PROJECT_DIR";
/// `1` from a plugin whose hook waits for the answers to what a session has put up itself.
const PLUGIN_WAITS: &str = "KEELBOARD_PLUGIN_WAITS";

const LEFT_OUT: &str = "keelboard isn't in this folder: the owner has left it out, or it is no project. `keelboard join` in it is theirs to call";
const NOT_YET: &str = "this project isn't on the board yet. The next session of Claude Code puts it there, or `keelboard start` in its folder";

/// Each of them says who the caller is.
const CALLER: [&str; 3] = [ROLE_NAME, TOKEN, TOKEN_FILE];

const DEFAULT_URL: &str = "http://127.0.0.1:8080";

/// A board on this computer. One behind HTTPS comes with hosting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub host: String,
    pub port: u16,
}

#[derive(Debug)]
pub struct ClientConfig {
    pub address: Address,
    pub caller: Caller,
    /// Nobody has set who calls: the role is named after the project, until the agent says its own (ADR-0026).
    pub is_open: bool,
}

#[derive(Debug, Error)]
pub enum ClientConfigError {
    #[error(transparent)]
    Env(#[from] ConfigError),
    #[error(transparent)]
    Token(#[from] TokenError),
    /// Not quoted: it can be a token.
    #[error("{ROLE_NAME} is no name of a role: up to 32 lower-case letters, digits and -, starting with a letter, and not `owner`")]
    RoleName,
    /// Not quoted: an address can have a password in it.
    #[error("{URL} is no address of a board: {DEFAULT_URL} is one, with nothing after the port")]
    Url,
    #[error("{URL} is https, and this version can't speak that yet")]
    Https,
    #[error("{URL}: only localhost, 127.0.0.1 and [::1] work. Over plain http to another computer anybody on the way could read the token")]
    NotThisComputer,
    #[error("{0}")]
    NotConnected(&'static str),
    #[error("this project can't be written down: {0}")]
    Unwritten(String),
    /// Something else may have its port by now, another project's board for example.
    #[error("{0} isn't running. It starts with the next session of Claude Code here, or with `keelboard start`")]
    NotRunning(String),
    #[error("the board didn't start: {0}")]
    NotStarted(String),
    #[error("the board is still starting")]
    Starting,
}

impl ClientConfigError {
    /// In the form of every other failure of a call.
    pub fn to_json(&self) -> Value {
        let code = match self {
            ClientConfigError::Token(_) => "bad_token",
            ClientConfigError::NotConnected(_) => "not_connected",
            ClientConfigError::NotRunning(_)
            | ClientConfigError::NotStarted(_)
            | ClientConfigError::Starting => "not_running",
            _ => "bad_setting",
        };
        json!({ "code": code, "message": self.to_string() })
    }

    pub fn class(&self) -> Class {
        match self {
            ClientConfigError::NotRunning(_) | ClientConfigError::Starting => Class::Away,
            _ => Class::Setup,
        }
    }
}

impl Address {
    /// `host:port`, as in a `Host` header.
    pub fn authority(&self) -> String {
        match self.host.contains(':') {
            true => format!("[{}]:{}", self.host, self.port),
            false => format!("{}:{}", self.host, self.port),
        }
    }

    fn parse(url: &str) -> Result<Self, ClientConfigError> {
        let uri: Uri = url.parse().map_err(|_| ClientConfigError::Url)?;
        let (Some(scheme), Some(authority)) = (uri.scheme_str(), uri.authority()) else {
            return Err(ClientConfigError::Url);
        };
        if scheme == "https" {
            return Err(ClientConfigError::Https);
        }
        let plain = !authority.as_str().contains('@') && uri.path() == "/" && uri.query().is_none();
        if scheme != "http" || !plain {
            return Err(ClientConfigError::Url);
        }
        let host = authority.host();
        let bare = host.strip_prefix('[').and_then(|h| h.strip_suffix(']'));
        let host = bare.unwrap_or(host).to_ascii_lowercase();
        // One address has many spellings, and the board knows one.
        let host = host.parse::<IpAddr>().map_or(host, |ip| ip.to_string());
        if !LOOPBACK.contains(&&*host) {
            return Err(ClientConfigError::NotThisComputer);
        }
        // Not `Authority::port`, which has none for one that is too high.
        let port = match authority.as_str().strip_prefix(authority.host()) {
            Some("") => Some(80),
            rest => rest.and_then(|rest| rest.strip_prefix(':')?.parse().ok()),
        };
        let port = port.ok_or(ClientConfigError::Url)?;
        Ok(Address { host, port })
    }
}

impl ClientConfig {
    /// The board of the project that this is called in, or the one that the variables name. With the plugin every
    /// project comes here, and one that nobody has said anything about is on the board from now on.
    pub fn from_env() -> Result<Self, ClientConfigError> {
        let vars = given()?;
        let Some(folder) = vars.get(PROJECT_DIR).map(PathBuf::from) else {
            let here = project::place(&std::env::current_dir().unwrap_or_default());
            return match here {
                Place::Own(project) => Self::on_its_own(vars, &project),
                Place::Member(member) => Self::on_the_board(vars, &member),
                // An agent that says who it is, as before there were projects.
                _ => Self::from_vars(&vars),
            };
        };
        let here = match project::place(&folder) {
            // Such as `claude -p` in a fresh checkout, if it says itself which board it is for. With a token it is
            // in the board's own project anyway.
            Place::New(_) if is_attended() || (goes_elsewhere(&vars) && !names_a_token(&vars)) => {
                let entered = project::enter(&folder);
                entered.map_err(|e| ClientConfigError::Unwritten(e.to_string()))?
            }
            here => here,
        };
        Self::at(here, vars)
    }

    /// For the project of `folder`, for somebody who only looks: nothing is written down.
    pub fn for_project(folder: &Path) -> Result<Self, ClientConfigError> {
        Self::at(project::place(folder), given()?)
    }

    fn at(here: Place, vars: HashMap<String, String>) -> Result<Self, ClientConfigError> {
        match here {
            Place::Own(project) => Self::on_its_own(vars, &project),
            Place::Member(member) => Self::on_the_board(vars, &member),
            Place::New(folder) if goes_elsewhere(&vars) => {
                let would_be = project::would_be(folder);
                let member = would_be.map_err(|e| ClientConfigError::Unwritten(e.to_string()))?;
                Self::on_the_board(vars, &member)
            }
            // A name alone would be one of the board's own project, and any repository can bring one along.
            Place::Nowhere if names_a_token(&vars) => Self::from_vars(&vars),
            Place::New(_) => Err(ClientConfigError::NotConnected(NOT_YET)),
            Place::LeftOut | Place::Nowhere => Err(ClientConfigError::NotConnected(LEFT_OUT)),
        }
    }

    /// A variable goes before the same setting of the project, and one of the three that say who the caller is
    /// before all three. Which project it is no variable says: a project can bring variables along.
    fn on_its_own(
        mut vars: HashMap<String, String>,
        project: &Project,
    ) -> Result<Self, ClientConfigError> {
        if !vars.contains_key(URL) && project.is_ours() && !project.is_running() {
            return Err(ClientConfigError::NotRunning(project.whose()));
        }
        fill(&mut vars, project.for_a_caller());
        Self::from_vars(&vars)
    }

    /// With a token it is the role that the token was made for, in the board's own project: the owner has given it
    /// out. A repository can't bring one along, only the path of a file that it would have to guess.
    fn on_the_board(
        mut vars: HashMap<String, String>,
        member: &Member,
    ) -> Result<Self, ClientConfigError> {
        if !goes_elsewhere(&vars) {
            let board = project::the_board();
            let board = board.filter(|board| !board.is_ours() || board.is_running());
            let board =
                board.ok_or_else(|| ClientConfigError::NotRunning("the board".to_owned()))?;
            vars.extend(board.address().map(|url| (URL.into(), url)));
        }
        fill(&mut vars, member.for_a_caller());
        let config = Self::from_vars(&vars)?;
        let caller = config.caller.of(Some(member.key().clone()));
        Ok(ClientConfig { caller, ..config })
    }

    pub(super) fn from_vars(vars: &HashMap<String, String>) -> Result<Self, ClientConfigError> {
        // An empty value is what an unset variable in a script leaves behind.
        let var = |name: &str| vars.get(name).map(|v| v.trim()).filter(|v| !v.is_empty());
        let address = Address::parse(var(URL).unwrap_or(DEFAULT_URL))?;
        let is_open = CALLER.iter().all(|name| var(name).is_none());
        let caller = match (var(ROLE_NAME), var(TOKEN_FILE), var(TOKEN)) {
            (None, None, None) => match var(PROJECT_DIR) {
                Some(dir) => Caller::Role(role_of(Path::new(dir))),
                None => return Err(TokenError::Missing.into()),
            },
            (Some(name), None, None) => {
                Caller::Role(Role::new(name).map_err(|_| ClientConfigError::RoleName)?)
            }
            (Some(_), _, _) => return Err(TokenError::NameAndToken.into()),
            (None, Some(_), Some(_)) => return Err(TokenError::Two.into()),
            (None, Some(path), None) => Caller::Token(Token::from_file(Path::new(path))?),
            (None, None, Some(token)) => Caller::Token(Token::parse(token, TOKEN)?),
        };
        Ok(ClientConfig {
            address,
            caller,
            is_open,
        })
    }
}

/// The settings of the project, where no variable says something else.
fn fill(vars: &mut HashMap<String, String>, settings: Settings) {
    let names_a_caller = CALLER.iter().any(|name| vars.contains_key(*name));
    vars.remove(PROJECT_DIR);
    for (name, value) in settings {
        if !(names_a_caller && CALLER.contains(&&*name)) {
            vars.entry(name).or_insert(value);
        }
    }
}

fn names_a_token(vars: &HashMap<String, String>) -> bool {
    vars.contains_key(TOKEN) || vars.contains_key(TOKEN_FILE)
}

/// The variables that say something.
fn given() -> Result<HashMap<String, String>, ConfigError> {
    let mut vars = variables()?;
    vars.retain(|_, value| !value.trim().is_empty());
    Ok(vars)
}

/// Whether the session has a board of its own choice: it names one, or has a token, which is one board's.
fn goes_elsewhere(vars: &HashMap<String, String>) -> bool {
    vars.contains_key(URL) || names_a_token(vars)
}

/// The folder whose project an MCP server has to put on the board by itself (ADR-0016). None if the plugin has started
/// it, whatever client that is in, or if somebody has said which board it is for, or as whom it goes to one that it
/// doesn't know.
pub(crate) fn folder_to_join() -> Result<Option<PathBuf>, ClientConfigError> {
    let vars = given()?;
    // Set by the plugin in any case, also to nothing.
    if std::env::var_os(PROJECT_DIR).is_some() || goes_elsewhere(&vars) {
        return Ok(None);
    }
    let folder = std::env::current_dir().unwrap_or_default();
    match project::place(&folder) {
        // A name says nothing of a board, and can be there for all projects: the owner's word goes before it.
        Place::Own(_) | Place::Member(_) | Place::LeftOut => Ok(Some(folder)),
        _ if vars.contains_key(ROLE_NAME) => Ok(None),
        Place::New(_) => Ok(Some(folder)),
        Place::Nowhere => {
            let shared = project::other_apps();
            let shared = shared.map_err(|e| ClientConfigError::Unwritten(e.to_string()))?;
            Ok(Some(shared))
        }
    }
}

/// The folder of the session that the plugin's hooks run in, and whether that goes to a board of its own choice.
pub(crate) fn plugin_project() -> Option<(PathBuf, bool)> {
    let vars = given().ok()?;
    let folder = vars.get(PROJECT_DIR)?;
    Some((folder.into(), goes_elsewhere(&vars)))
}

/// Whether somebody is at the session of Claude Code that has started this. `claude -p` would wait for a hook
/// in the background, and nobody could answer. An older version says only how it was started.
///
/// One that goes on in the background counts, though Claude Code says that nobody is there: it ends its turn and stays,
/// and the owner answers on the board (ADR-0029).
pub(crate) fn is_attended() -> bool {
    if is_in_background() {
        return true;
    }
    match std::env::var("CLAUDE_CODE_SESSION_ATTENDED") {
        Ok(attended) => attended != "0",
        Err(_) => {
            !std::env::var("CLAUDE_CODE_ENTRYPOINT").is_ok_and(|from| from.starts_with("sdk"))
        }
    }
}

/// Whether this was started by a session in a window of Claude's desktop app.
pub(crate) fn is_in_app() -> bool {
    std::env::var("CLAUDE_CODE_ENTRYPOINT").is_ok_and(|from| from == "claude-desktop")
}

/// What such a session starts has the first of the two as well, and a `claude -p` among it says so in the second.
pub(crate) fn is_in_background() -> bool {
    let is_job = std::env::var_os("CLAUDE_JOB_DIR").is_some();
    is_job && std::env::var("CLAUDE_CODE_ENTRYPOINT").is_ok_and(|from| from == "cli")
}

/// Whether the plugin that has started this hook has one that waits for the answers to a session's own asks.
pub(crate) fn plugin_waits() -> bool {
    std::env::var_os(PLUGIN_WAITS).is_some_and(|waits| waits == "1")
}

/// Of a board's address.
pub(crate) fn port_of(url: &str) -> Option<u16> {
    Address::parse(url).ok().map(|address| address.port)
}

/// `Garden Shop` is `garden-shop`. A name without a letter that a role can have leaves `claude`.
pub(crate) fn role_of(dir: &Path) -> Role {
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    let role = Role::new(slug(&name)).or_else(|_| Role::new("claude"));
    role.expect("this name is well-formed")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token() -> String {
        format!("kbr_{}", "a".repeat(64))
    }

    fn at(url: &str) -> Result<Address, ClientConfigError> {
        let vars = [(URL.into(), url.into()), (TOKEN.into(), token())];
        ClientConfig::from_vars(&vars.into()).map(|c| c.address)
    }

    #[test]
    fn a_token_goes_over_plain_http_to_this_computer_only() {
        for (url, authority) in [
            ("", "127.0.0.1:8080"),
            ("http://localhost:8099/", "localhost:8099"),
            ("HTTP://LocalHost", "localhost:80"),
            ("http://127.0.0.1:1", "127.0.0.1:1"),
            ("http://[::1]:8080", "[::1]:8080"),
            ("http://[0:0:0:0:0:0:0:1]:8080", "[::1]:8080"),
        ] {
            assert_eq!(at(url).unwrap().authority(), authority, "{url}");
        }
        for url in [
            "http://192.168.1.5:8080",
            "http://board.example:8080",
            "http://localhost.evil.example",
            "http://127.0.0.1.evil.example",
            "http://0.0.0.0:8080",
            // This computer, but the board answers to no such name.
            "http://127.0.0.2:8080",
            "http://[::ffff:10.0.0.1]:1",
        ] {
            let refused = at(url).unwrap_err();
            assert!(
                matches!(refused, ClientConfigError::NotThisComputer),
                "{url}: {refused}"
            );
        }
        let https = at("https://127.0.0.1:8080").unwrap_err();
        assert!(matches!(https, ClientConfigError::Https));
        for url in [
            "127.0.0.1:8080",
            "localhost",
            "ftp://localhost",
            "http://me:SECRET@localhost:8080",
            "http://localhost@evil.example",
            "http://localhost:99999",
            "http://localhost:",
            "http://localhost/api",
            "http://localhost/?x",
            "http://",
            "http://local host",
        ] {
            let refused = at(url).unwrap_err();
            assert!(
                matches!(refused, ClientConfigError::Url),
                "{url}: {refused}"
            );
            assert!(!format!("{refused} {refused:?}").contains("SECRET"));
        }
    }

    #[test]
    fn one_token_is_named_and_only_one() {
        let of = |vars: &[(&str, &str)]| {
            let vars = vars.iter().map(|(k, v)| ((*k).into(), (*v).into()));
            ClientConfig::from_vars(&vars.collect())
        };
        let refused = |vars: &[(&str, &str)]| match of(vars) {
            Err(ClientConfigError::Token(e)) => e,
            other => panic!("{other:?}"),
        };
        assert!(of(&[(TOKEN, &token())]).is_ok());
        assert!(matches!(refused(&[]), TokenError::Missing));
        assert!(matches!(refused(&[(TOKEN, "")]), TokenError::Missing));
        let both = [(TOKEN, &*token()), (TOKEN_FILE, "t")];
        assert!(matches!(refused(&both), TokenError::Two));
        let nowhere = [(TOKEN_FILE, "/no/such/file")];
        assert!(matches!(refused(&nowhere), TokenError::Unreadable { .. }));
    }

    #[test]
    fn a_role_is_named_or_proven_and_never_both() {
        let of = |vars: &[(&str, &str)]| {
            let vars = vars.iter().map(|(k, v)| ((*k).into(), (*v).into()));
            ClientConfig::from_vars(&vars.collect())
        };
        for by_token in [(TOKEN, &*token()), (TOKEN_FILE, "t")] {
            let both = [(ROLE_NAME, "engineering"), by_token];
            let refused = of(&both).unwrap_err();
            let ClientConfigError::Token(TokenError::NameAndToken) = refused else {
                panic!("{refused}");
            };
        }
        let named = of(&[(ROLE_NAME, " engineering "), (TOKEN, "")]).unwrap();
        let role = Role::new("engineering").unwrap();
        assert_eq!(named.caller, Caller::Role(role));
        for bad in ["Engineering", "owner", "a b", &token()] {
            let refused = of(&[(ROLE_NAME, bad)]).unwrap_err();
            assert!(matches!(refused, ClientConfigError::RoleName), "{bad}");
            assert!(!format!("{refused} {refused:?}").contains("kbr_"));
        }
    }

    #[test]
    fn a_role_is_named_after_the_project_only_if_nothing_else_says_it() {
        let of = |vars: &[(&str, &str)]| {
            let vars = vars.iter().map(|(k, v)| ((*k).into(), (*v).into()));
            match ClientConfig::from_vars(&vars.collect()).map(|config| config.caller) {
                Ok(Caller::Role(role)) => role.to_string(),
                other => format!("{other:?}"),
            }
        };
        for (dir, role) in [
            ("/Users/me/Garden Shop", "garden-shop"),
            ("/work/146_plugin.v2/", "plugin-v2"),
            ("/work/--x--", "x"),
            ("/work/owner", "claude"),
            ("/work/магазин", "claude"),
            ("/", "claude"),
            (
                "/work/a-very-long-name-of-a-folder-that-goes-on",
                "a-very-long-name-of-a-folder-tha",
            ),
            (
                "/work/a-very-long-name-of-a-folder-at-x",
                "a-very-long-name-of-a-folder-at",
            ),
        ] {
            assert_eq!(of(&[(PROJECT_DIR, dir)]), role, "{dir}");
        }
        let named = [(PROJECT_DIR, "/work/shop"), (ROLE_NAME, "engineering")];
        assert_eq!(of(&named), "engineering");
        let token = token();
        assert!(of(&[(PROJECT_DIR, "/work/shop"), (TOKEN, &token)]).contains("Token"));
        assert!(of(&[(PROJECT_DIR, " ")]).contains("Missing"));
    }
}
