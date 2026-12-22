//! The role's token on the agent's side. As with the board's own `Secret`, neither `Debug` nor an error
//! ever shows it, and neither does a value that turned out not to be one.

use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use thiserror::Error;

use super::text::{key_in, shown};

const PREFIX: &str = "kbr_";
const DIGITS: usize = 64;
/// Enough to tell a file with something else in it from a token with a line break.
const MAX_FILE: u64 = 4096;

#[derive(Clone, PartialEq, Eq)]
pub struct Token(String);

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token(..)")
    }
}

#[derive(Debug, Error)]
pub enum TokenError {
    #[error("no role token: put it into a file only you can read and set KEELBOARD_TOKEN_FILE to its path")]
    Missing,
    #[error("KEELBOARD_TOKEN and KEELBOARD_TOKEN_FILE are both set: keep one, better the file")]
    Two,
    #[error("the token file {path}: {source}")]
    Unreadable { path: String, source: io::Error },
    #[error("other users of this computer can open the token file {0}: chmod 600 it")]
    OpenToOthers(String),
    #[error("{0} holds no role token: that is kbr_ and {DIGITS} hex digits, from `keelboard role-token <role>`")]
    NotOne(String),
    #[error("{0} holds a key of the owner's, and an agent must not have that. It wasn't sent. An agent needs a role token")]
    Owners(String),
}

impl Token {
    /// `found_in` is named in a refusal; the text is not.
    pub fn parse(text: &str, found_in: &str) -> Result<Self, TokenError> {
        // `docker exec -t` leaves a carriage return.
        let text = text.trim();
        // Every other kind is the owner's, or opens something for the owner (ADR-0011).
        if key_in(text) == Some(0) && !text.starts_with(PREFIX) {
            return Err(TokenError::Owners(found_in.into()));
        }
        let digits = text.strip_prefix(PREFIX).unwrap_or_default();
        let hex = |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
        if digits.len() != DIGITS || !digits.bytes().all(hex) {
            return Err(TokenError::NotOne(found_in.into()));
        }
        Ok(Token(text.into()))
    }

    pub fn from_file(path: &Path) -> Result<Self, TokenError> {
        let unreadable = |source| TokenError::Unreadable {
            path: shown(path),
            source,
        };
        let file = File::open(path).map_err(unreadable)?;
        if open_to_others(&file).map_err(unreadable)? {
            return Err(TokenError::OpenToOthers(shown(path)));
        }
        let mut text = Vec::new();
        file.take(MAX_FILE)
            .read_to_end(&mut text)
            .map_err(unreadable)?;
        Self::parse(&String::from_utf8_lossy(&text), &shown(path))
    }

    /// For the one header that carries it.
    pub(super) fn reveal(&self) -> &str {
        &self.0
    }
}

/// A pipe, as from `<(…)`, has no mode that says anything.
#[cfg(unix)]
fn open_to_others(file: &File) -> io::Result<bool> {
    use std::os::unix::fs::PermissionsExt;
    let meta = file.metadata()?;
    Ok(meta.is_file() && meta.permissions().mode() & 0o077 != 0)
}

#[cfg(not(unix))]
fn open_to_others(_: &File) -> io::Result<bool> {
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_is_taken_in_its_exact_form_and_never_shown() {
        let text = format!("kbr_{}", "0f".repeat(32));
        let token = Token::parse(&format!("{text}\r\n"), "x").unwrap();
        assert_eq!(token.reveal(), text);
        assert_eq!(format!("{token:?}"), "Token(..)");
        let split = format!("{}\r\nX-Evil: 1{}", &text[..20], &text[20..]);
        for bad in ["", "kbr_", &text[..67], &text.to_uppercase(), &split] {
            let refused = Token::parse(bad, "KEELBOARD_TOKEN").unwrap_err();
            assert!(matches!(refused, TokenError::NotOne(_)));
            assert!(!format!("{refused} {refused:?}").contains("0f0f"));
        }
        for kind in ["kbo_", "kbs_", "kbf_", "kbd_"] {
            let owners = text.replace("kbr_", kind);
            let refused = Token::parse(&owners, "KEELBOARD_TOKEN").unwrap_err();
            assert!(matches!(refused, TokenError::Owners(_)), "{kind}");
            assert!(!format!("{refused} {refused:?}").contains("0f0f"));
        }
    }
}
