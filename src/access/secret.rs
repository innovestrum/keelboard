//! The keys themselves: 32 random bytes under a prefix that says whose they are. The board keeps
//! only their hashes.

use std::fmt;

use sha2::{Digest, Sha256};

const RANDOM_BYTES: usize = 32;

/// What a key is for. The prefix also lets a secret scanner find a leaked one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Owner,
    Role,
    /// What a signed-in browser shows in place of the owner's key.
    SignIn,
    /// Its cookie, which opens files and nothing else.
    Files,
    /// What signs one other device in, once.
    Device,
}

impl Kind {
    fn prefix(self) -> &'static str {
        match self {
            Kind::Owner => "kbo_",
            Kind::Role => "kbr_",
            Kind::SignIn => "kbs_",
            Kind::Files => "kbf_",
            Kind::Device => "kbd_",
        }
    }
}

/// A key as it is handed out, once. No `Display` and a mute `Debug`, so that none gets into a log or
/// a panic by accident.
pub struct Secret(String);

impl Secret {
    pub(super) fn random(kind: Kind) -> Result<Self, getrandom::Error> {
        let mut bytes = [0; RANDOM_BYTES];
        getrandom::fill(&mut bytes)?;
        Ok(Self::of(kind, &bytes))
    }

    fn of(kind: Kind, bytes: &[u8; RANDOM_BYTES]) -> Self {
        let hex = bytes.iter().map(|b| format!("{b:02x}"));
        Secret(kind.prefix().chars().map(String::from).chain(hex).collect())
    }

    /// The key as text, for the one place that hands it to its holder.
    pub fn reveal(&self) -> &str {
        &self.0
    }

    pub(super) fn hash(&self) -> Hash {
        Hash::of(&self.0)
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// Whether an agent would present this, a token that has ended or has a letter too few included.
pub(crate) fn is_agents(presented: &str) -> bool {
    presented.starts_with(Kind::Role.prefix())
}

/// The files key that goes with `sign_in`. Derived, so that every page load can set the same cookie
/// again although the board stores only hashes. It doesn't lead back, and the label keeps it apart
/// from the hash in the file.
pub(crate) fn files_key(sign_in: &str) -> Secret {
    let bytes = Sha256::digest(format!("keelboard files key\n{sign_in}"));
    Secret::of(Kind::Files, &bytes.into())
}

/// SHA-256 of a whole key, prefix included. Fast on purpose: a slow hash protects guessable
/// passwords, and 256 random bits can't be guessed.
pub(super) struct Hash([u8; 32]);

impl Hash {
    fn of(key: &str) -> Self {
        Hash(Sha256::digest(key).into())
    }

    pub(super) fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

/// What a caller presented, if it has the form of a key; anything else is refused unhashed.
pub(super) fn parse(presented: &str) -> Option<(Kind, Hash)> {
    let kinds = [
        Kind::Owner,
        Kind::Role,
        Kind::SignIn,
        Kind::Files,
        Kind::Device,
    ];
    let kind = kinds
        .into_iter()
        .find(|kind| presented.starts_with(kind.prefix()))?;
    let hex = &presented.as_bytes()[kind.prefix().len()..];
    let well_formed =
        hex.len() == 2 * RANDOM_BYTES && hex.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    well_formed.then(|| (kind, Hash::of(presented)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_parses_as_its_own_kind_and_nothing_near_it_does() {
        let key = Secret::random(Kind::Role).unwrap();
        let text = key.reveal();
        let (kind, hash) = parse(text).unwrap();
        assert_eq!((kind, hash.as_bytes()), (Kind::Role, key.hash().as_bytes()));
        for bad in [
            "",
            "kbr_",
            &text[1..],
            &text[..67],
            &format!("{text}0"),
            &format!("{text}\n"),
            &text.to_uppercase(),
            &text.replace("kbr_", "kbx_"),
            &format!("kbr_{}", "é".repeat(32)),
        ] {
            assert!(parse(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn keys_differ_and_debug_shows_none_of_one() {
        let [a, b] = [(); 2].map(|()| Secret::random(Kind::Owner).unwrap());
        assert_ne!(a.reveal(), b.reveal());
        assert_eq!(format!("{a:?}"), "Secret(..)");
    }

    /// FIPS 180-4's "abc": a hash of anything else would lock every holder out after an upgrade.
    #[test]
    fn the_hash_is_sha_256() {
        let hex: String = Hash::of("abc").as_bytes()[..4]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(hex, "ba7816bf");
    }
}
