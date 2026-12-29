//! The language of the owner's page: one file of words for each, in `src/page/words/`. English is the default,
//! and stands in for what a language has no words for. What agents read and the command line stay English.

use serde_json::{Map, Value};

const ENGLISH: &str = include_str!("page/words/en.json");
/// What our parts and templates say in the frame of a template.
const IN_FRAME: &str = "frame.";
/// What the plugin says beside the chat (ADR-0030), and what it says as the page does.
const IN_PANE: &str = "pane.";
const ALSO_IN_PANE: [&str; 6] = [
    // Only the plugin of 0.1.0 asks for this one. Without it that has no pane, and a program can be newer.
    "board.name",
    "chat.name",
    "list.empty",
    "list.nothingShort",
    "list.waitingAll",
    "project.none",
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    Ukrainian,
    Russian,
}

impl Language {
    pub const ALL: [Self; 3] = [Self::English, Self::Ukrainian, Self::Russian];

    /// As in ISO 639-1, and in the page's `lang`.
    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Ukrainian => "uk",
            Self::Russian => "ru",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|known| known.code() == code)
    }

    fn file(self) -> &'static str {
        match self {
            Self::English => ENGLISH,
            Self::Ukrainian => include_str!("page/words/uk.json"),
            Self::Russian => include_str!("page/words/ru.json"),
        }
    }

    /// Each by its name: a text, or one for each plural form.
    pub(crate) fn words(self) -> Map<String, Value> {
        let mut words = parsed(ENGLISH);
        words.extend(parsed(self.file()));
        words
    }

    pub(crate) fn words_in_frame(self) -> Map<String, Value> {
        self.words_with(|name| name.starts_with(IN_FRAME))
    }

    pub(crate) fn words_in_pane(self) -> Map<String, Value> {
        self.words_with(|name| name.starts_with(IN_PANE) || ALSO_IN_PANE.contains(&name))
    }

    fn words_with(self, is_wanted: impl Fn(&str) -> bool) -> Map<String, Value> {
        let words = self.words().into_iter();
        words.filter(|(name, _)| is_wanted(name)).collect()
    }
}

fn parsed(file: &str) -> Map<String, Value> {
    serde_json::from_str(file).expect("a file of words is a JSON object")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// The names in braces, which the page fills in.
    fn gaps(text: &str) -> BTreeSet<&str> {
        let parts = text.split('{').skip(1);
        parts
            .filter_map(|part| Some(part.split_once('}')?.0))
            .collect()
    }

    fn forms(words: &Value) -> Vec<(&str, &str)> {
        match words {
            Value::Object(forms) => {
                let forms = forms.iter();
                forms
                    .map(|(form, text)| (form.as_str(), text.as_str().unwrap()))
                    .collect()
            }
            text => vec![("", text.as_str().unwrap())],
        }
    }

    #[test]
    fn each_language_says_all_that_english_does_with_the_same_gaps() {
        let english = parsed(ENGLISH);
        for language in Language::ALL {
            let code = language.code();
            let words = parsed(language.file());
            let names = |words: &Map<String, Value>| words.keys().cloned().collect::<BTreeSet<_>>();
            assert_eq!(names(&words), names(&english), "{code}");
            // As `Intl.PluralRules` names them for whole numbers.
            let plural = match language {
                Language::English => vec!["one", "other"],
                Language::Ukrainian | Language::Russian => vec!["few", "many", "one"],
            };
            for (name, said) in &words {
                let is_plural = english[name].is_object();
                assert_eq!(said.is_object(), is_plural, "{code}: {name}");
                let wanted = forms(&english[name])
                    .into_iter()
                    .flat_map(|(_, text)| gaps(text));
                let wanted: BTreeSet<_> = wanted.collect();
                let forms = forms(said);
                if is_plural {
                    let named: BTreeSet<_> = forms.iter().map(|(form, _)| *form).collect();
                    assert_eq!(named, plural.iter().copied().collect(), "{code}: {name}");
                }
                for (form, text) in forms {
                    assert!(!text.is_empty(), "{code}: {name}");
                    // One is one in English only, elsewhere also 21. An ask has no more than 9 options.
                    let is_one = language == Language::English || name == "options.show";
                    let mut there = gaps(text);
                    if form == "one" && is_one && wanted.contains("n") {
                        there.insert("n");
                    }
                    assert_eq!(there, wanted, "{code}: {name} {form}");
                }
            }
        }
    }

    #[test]
    fn a_language_goes_by_its_code_only() {
        for language in Language::ALL {
            assert_eq!(Language::from_code(language.code()), Some(language));
        }
        for unknown in ["", "ua", "UK", "uk-UA", "english", " en"] {
            assert_eq!(Language::from_code(unknown), None, "{unknown:?}");
        }
    }
}
