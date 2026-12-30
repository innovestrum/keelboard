//! The document in which a template runs, with `ask` and the ready parts before its first line: in the frame on the
//! owner's page ([`crate::api`]), and in the file that `manage-templates try` writes ([`crate::client`]).

use serde_json::{json, Map, Value};

use super::file::{interface_in, language_in, INTERFACE};
use crate::language::Language;
use crate::store::{is_several, MAX_ANSWER_DATA_BYTES, MAX_WORDS_CHARS};

/// In a function of their own, so that no name in them is in the way of a template's.
const SCRIPT: &str = concat!(
    "(() => {",
    include_str!("../page/say.js"),
    include_str!("../page/right.js"),
    include_str!("../page/frame.js"),
    include_str!("../page/parts.js"),
    "})();"
);
const STYLE: &str = concat!(
    include_str!("../page/frame.css"),
    include_str!("../page/parts.css")
);
/// The fields of an ask that its template gets, beside `id`, `version` and `data`.
pub(crate) const TEXTS: [&str; 5] = ["title", "question", "options", "recommended", "several"];

/// Around what stands ready for a template: that is JSON, see [`given`] and [`embedded`].
pub(crate) struct Document {
    pub before: String,
    pub after: String,
}

impl Document {
    /// With the template's file at the end. `data-lines` counts our lines, so that an error can name the one in the
    /// author's own file.
    pub fn of(html: &str) -> Self {
        let head = format!(
            "<!doctype html><html><head><meta charset=\"utf-8\">\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
             <style>{STYLE}</style>"
        );
        let after = format!("</script><script>{SCRIPT}</script></head><body>\n");
        let lines = head.matches('\n').count() + after.matches('\n').count();
        Document {
            before: format!(
                "{head}<script type=\"application/json\" id=\"keelboard-given\" data-lines=\"{lines}\">"
            ),
            after: after + html,
        }
    }

    pub fn with(self, given: &Value) -> String {
        self.before + &embedded(given) + &self.after
    }
}

/// JSON for a `<script>`: `</script>` in a text of the ask would end it.
pub(crate) fn embedded(json: &Value) -> String {
    json.to_string().replace('<', "\\u003c")
}

/// `ask` as a template gets it, with `data` as it is to stand there. `files` is where the addresses in it begin.
pub(crate) fn given(id: &str, version: i64, ask: &Value, data: Value, files: &str) -> Value {
    let mut shown: Map<String, Value> = TEXTS
        .iter()
        .filter_map(|&name| Some((name.to_owned(), ask.get(name)?.clone())))
        .collect();
    shown.insert("id".into(), id.into());
    shown.insert("version".into(), version.into());
    // A template marks one option. Several are chosen beside it, in the page's own list.
    if is_several(ask) {
        shown.remove("options");
    }
    shown.entry("options").or_insert_with(|| json!([]));
    shown.insert("data".into(), data);
    json!({
        "ask": shown,
        "files": files,
        "limits": { "words": MAX_WORDS_CHARS, "data": MAX_ANSWER_DATA_BYTES },
    })
}

/// What is ours in the frame, in the owner's language. The ask and its template `html` speak their own: our `<html>`
/// stands before the template's, so what that says of its language would be lost.
pub(crate) fn speak(given: &mut Value, html: &str, language: Language) {
    given["language"] = language.code().into();
    given["lang"] = language_in(html).unwrap_or(language.code()).into();
    given["words"] = language.words_in_frame().into();
}

/// The interface that `html` was written for, if this program is too old for it. Saving refuses such a file, so
/// it has come in an archive.
pub(crate) fn too_new(html: &str) -> Option<u32> {
    let number = interface_in(html).ok().flatten();
    number.filter(|number| *number > INTERFACE)
}
