//! Who calls, and whose an ask is (ADR-0026): a role, and the session of Claude Code that it is at, if one is
//! known. A caller without a session has all asks of its role, as before there were sessions.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::model::{slug, Role, Versioned};

/// Carries an [`Origin`] as JSON in ASCII. An older board ignores it, and there each role has one inbox.
pub(crate) const FROM: &str = "Keelboard-From";
/// In characters. The page has it in a line with other things.
pub(crate) const MAX_NAME: usize = 60;
const MAX_ID: usize = 100;
/// More than a computer has of them. Each takes 40 bytes in the header.
pub(crate) const MAX_THERE: usize = 100;

/// Where a call comes from, beside its role. All of it is only said, as the role is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Origin {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The sessions that run on this computer at this moment. Any other is gone.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub there: Vec<String>,
    /// How the page calls whoever asks: the role in the agent's words, or else the session's title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Nobody has said a role: the one that the call names is only called after the project.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_role: bool,
}

/// Who makes a call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asker {
    pub role: Role,
    pub from: Origin,
}

/// Whose an ask is, as the board keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Whose {
    pub role: Role,
    /// The one that put it up, or that has taken it on since.
    pub session: Option<String>,
    pub no_role: bool,
    pub name: Option<String>,
}

impl Whose {
    /// As the agent has said it. A role that is only named after the project says nothing beside its name.
    pub(crate) fn who(&self, project: &str) -> Option<String> {
        let role = self.role.as_str();
        let is_plain = self.no_role || role == project;
        self.name
            .clone()
            .or_else(|| (!is_plain).then(|| role.to_owned()))
    }

    /// The session in whose chat `line` waits (ADR-0032). Where a role or a token is set nobody has said who calls, but
    /// the hook names the session in the line. That is only the caller's word: it leads there, and the session's own pane
    /// leaves the line out, but it gives no right to the line or to any ask.
    pub(crate) fn chat_of<'a>(&'a self, line: &'a Versioned) -> Option<&'a str> {
        let named = || line.doc["refs"]["session"].as_str();
        self.session.as_deref().or_else(named)
    }
}

impl From<&Role> for Asker {
    fn from(role: &Role) -> Self {
        Asker {
            role: role.clone(),
            from: Origin::default(),
        }
    }
}

/// A program that is always the same role keeps it in a `static`.
impl From<&LazyLock<Role>> for Asker {
    fn from(role: &LazyLock<Role>) -> Self {
        Asker::from(&**role)
    }
}

impl From<&Asker> for Asker {
    fn from(asker: &Asker) -> Self {
        asker.clone()
    }
}

impl Asker {
    /// Whether it may change the ask: one of its role, or, for a session, also one that it has put up under
    /// another role, or that nobody has said a role for.
    pub fn owns(&self, ask: &Whose) -> bool {
        self.role == ask.role
            || (self.from.session.is_some()
                && self.role.project() == ask.role.project()
                && (ask.no_role || ask.session == self.from.session))
    }

    /// Whether it is told what the owner says to the ask. A session leaves alone what another one still waits for.
    pub fn sees(&self, ask: &Whose) -> bool {
        let is_waited_for = || {
            let session = ask.session.as_ref();
            session.is_some_and(|session| self.from.there.contains(session))
        };
        self.owns(ask) && (self.from.session.is_none() || self.has_asked(ask) || !is_waited_for())
    }

    /// Whether this very session has put it up.
    pub fn has_asked(&self, ask: &Whose) -> bool {
        self.from.session.is_some() && self.from.session == ask.session
    }
}

impl Origin {
    /// What a caller has sent, if it can be true.
    pub(crate) fn parse(json: &str) -> Option<Self> {
        let is_id = |id: &String| {
            (1..=MAX_ID).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_graphic())
        };
        let from: Origin = serde_json::from_str(json).ok()?;
        let is_well = from.session.iter().chain(&from.there).all(is_id)
            && from.there.len() <= MAX_THERE
            && from
                .name
                .iter()
                .all(|given| name(given).as_ref() == Some(given));
        is_well.then_some(from)
    }

    /// The JSON as a header takes it.
    pub(crate) fn header(&self) -> String {
        let json = serde_json::to_string(self).expect("texts are JSON");
        let mut header = String::with_capacity(json.len());
        for c in json.chars() {
            if c.is_ascii() {
                header.push(c);
            } else {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    header += &format!("\\u{unit:04x}");
                }
            }
        }
        header
    }
}

/// `text` as a line of a name: trimmed, without what isn't to be seen, and cut. None if nothing is left.
pub(crate) fn name(text: &str) -> Option<String> {
    let words = text.split(|c: char| c.is_whitespace() || c.is_control());
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    let name: String = words.join(" ").chars().take(MAX_NAME).collect();
    let name = name.trim_end();
    (!name.is_empty()).then(|| name.to_owned())
}

/// A role as an agent says it, in the words of its own instructions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    pub role: Role,
    /// For the owner.
    pub name: String,
}

impl Said {
    /// `Product manager`, `product-manager` and `PRODUCT MANAGER` are one role. Words in other letters than a role
    /// can have, or too long for one, get a name that is made of all of them.
    pub fn parse(text: &str) -> Result<Self> {
        let unfit = || {
            Error::Invalid(format!(
                "a role is said in a few words, up to {MAX_NAME} characters"
            ))
        };
        let name = name(text).ok_or_else(unfit)?;
        let lower = name.to_lowercase();
        let short = slug(&lower);
        let letters = |text: &str| text.chars().filter(|c| c.is_alphanumeric()).count();
        let role = if letters(&short) == letters(&lower) && !short.is_empty() {
            Role::new(short)?
        } else {
            let hash = Sha256::digest(&lower);
            let digits: String = hash[..4].iter().map(|byte| format!("{byte:02x}")).collect();
            Role::new(format!("role-{digits}"))?
        };
        // Its first letter can become two, and of `-` nothing is left.
        let name = self::name(&readable(&name)).ok_or_else(unfit)?;
        Ok(Said { role, name })
    }
}

/// `product-manager` is "Product manager", and `qa` "QA". What has capitals is as its writer wants it.
fn readable(name: &str) -> String {
    if name.chars().any(char::is_uppercase) {
        return name.into();
    }
    if name.chars().count() <= 2 {
        return name.to_uppercase();
    }
    let name = match name.contains(' ') {
        true => name.to_owned(),
        false => name.replace(['-', '_'], " "),
    };
    let mut letters = name.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_role_is_one_however_it_is_written_and_the_owner_can_read_it() {
        for (text, role, name) in [
            ("engineering", "engineering", "Engineering"),
            (" Engineering\n", "engineering", "Engineering"),
            ("product-manager", "product-manager", "Product manager"),
            ("Product Manager", "product-manager", "Product Manager"),
            ("qa", "qa", "QA"),
            ("engineering-", "engineering", "Engineering"),
            ("product--manager", "product-manager", "Product manager"),
            ("snake__case", "snake-case", "Snake case"),
            ("розробка", "role-358fd5f7", "Розробка"),
            ("Розробка", "role-358fd5f7", "Розробка"),
        ] {
            let said = Said::parse(text).unwrap();
            assert_eq!((said.role.as_str(), &*said.name), (role, name), "{text}");
            assert_fits(said);
        }
        let role = |text: &str| Said::parse(text).unwrap().role;
        // Two that have only a few letters in common are two.
        assert_ne!(role("Розробка UI"), role("Дизайн UI"));
        assert_ne!(
            role("the engineering of the northern shops"),
            role("the engineering of the northern shows")
        );
        for text in ["ß".repeat(60), "a-".repeat(40), "- x".into(), "ﬁ b-".into()] {
            assert_fits(Said::parse(&text).unwrap());
        }
        for bad in ["", " \n", "---", "Owner"] {
            assert!(Said::parse(bad).is_err(), "{bad}");
        }
    }

    /// A call with it isn't refused for its name.
    fn assert_fits(said: Said) {
        let from = Origin {
            name: Some(said.name),
            ..Origin::default()
        };
        assert_eq!(Origin::parse(&from.header()), Some(from));
    }

    #[test]
    fn a_header_is_ascii_and_brings_all_of_it_back() {
        let from = Origin {
            session: Some("5e55".into()),
            there: vec!["5e55".into(), "ab-1".into()],
            name: Some("Ранкова зміна 🌱 \"1\"".into()),
            no_role: true,
        };
        let header = from.header();
        assert!(header.is_ascii() && !header.contains('\n'), "{header}");
        assert_eq!(Origin::parse(&header), Some(from));
        let long = format!(r#"{{"session":"{}"}}"#, "x".repeat(101));
        let many = json(&vec!["x"; 101]);
        for bad in [
            "",
            "5e55",
            r#"{"session":""}"#,
            r#"{"session":"a b"}"#,
            r#"{"name":" x"}"#,
            r#"{"name":"a\nb"}"#,
            &long,
            &format!(r#"{{"there":{many}}}"#),
        ] {
            assert_eq!(Origin::parse(bad), None, "{bad}");
        }
    }

    fn json(ids: &[&str]) -> String {
        serde_json::to_string(ids).unwrap()
    }
}
