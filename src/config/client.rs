//! What a caller of the board needs from the environment, on the agent's machine: where the board is, and the
//! role's name or its token (ADR-0015, ADR-0019).

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::Path;

use axum::http::Uri;
use serde_json::{json, Value};
use thiserror::Error;

use super::{variables, ConfigError};
use crate::client::{Caller, Token, TokenError};
use crate::http::LOOPBACK;
use crate::model::Role;

pub const URL: &str = "KEELBOARD_URL";
/// Not `KEELBOARD_ROLE`: that belongs to the agent harness of this repository.
pub const ROLE_NAME: &str = "KEELBOARD_ROLE_NAME";
pub const TOKEN: &str = "KEELBOARD_TOKEN";
pub const TOKEN_FILE: &str = "KEELBOARD_TOKEN_FILE";

/// The folder of the project, from Claude Code's plugin: without a name and a token the role is named after it.
pub const PROJECT_DIR: &str = "KEELBOARD_PROJECT_DIR";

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
}

impl ClientConfigError {
    /// In the form of every other failure of a call. What it needs is a person.
    pub fn to_json(&self) -> Value {
        let code = match self {
            ClientConfigError::Token(_) => "bad_token",
            _ => "bad_setting",
        };
        json!({ "code": code, "message": self.to_string() })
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
    pub fn from_env() -> Result<Self, ClientConfigError> {
        Self::from_vars(&variables()?)
    }

    /// The same, with the role named after `folder` if nothing else names it: as the plugin does it.
    pub fn for_project(folder: &Path) -> Result<Self, ClientConfigError> {
        let mut vars = variables()?;
        let folder = folder.to_string_lossy().into_owned();
        vars.entry(PROJECT_DIR.into()).or_insert(folder);
        Self::from_vars(&vars)
    }

    fn from_vars(vars: &HashMap<String, String>) -> Result<Self, ClientConfigError> {
        // An empty value is what an unset variable in a script leaves behind.
        let var = |name: &str| vars.get(name).map(|v| v.trim()).filter(|v| !v.is_empty());
        let address = Address::parse(var(URL).unwrap_or(DEFAULT_URL))?;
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
        Ok(ClientConfig { address, caller })
    }
}

/// `Garden Shop` is `garden-shop`. A name without a letter that a role can have leaves `claude`.
fn role_of(dir: &Path) -> Role {
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    let name = name.to_ascii_lowercase();
    let words = name.split(|c: char| !c.is_ascii_alphanumeric());
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    let name = words.join("-");
    let name = name.trim_start_matches(|c: char| !c.is_ascii_lowercase());
    let name = name[..name.len().min(32)].trim_end_matches('-');
    let role = Role::new(name).or_else(|_| Role::new("claude"));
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
