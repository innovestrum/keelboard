//! `template try` (ADR-0017): one file that shows a template in any browser, with no board. It carries the
//! template, the ask and its files, and a script of its own plays the page and the owner. The template runs in the
//! same frame and behind the same script as on the board.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use super::files::{self, Outgoing};
use super::text::shown;
use super::{ClientError, Result};
use crate::api;
use crate::blobs::{path_in, stored_type};
use crate::templates::document::{embedded, given, Document};
use crate::templates::file::Sheet;
use crate::templates::{as_data, data_lacks};

/// How each of these files begins: anything else under that name is the agent's and stays.
const MARK: &str = "<!doctype html><!-- Made by `keelboard template try`";
const PAGE: &str = include_str!("trial/page.html");
const SCRIPT: &str = include_str!("trial/page.js");
/// Every address in `data` begins with it, as on the board.
const FILES: &str = "/_blob/";
/// The first number of a file that isn't there, behind any that are.
const FIRST_MISSING: usize = 1 << 16;

/// Writes the file for `template` to `out`, or beside the template, and says where it is. The ask in the file `ask`
/// is one as for a push. Without it the template draws its own example.
pub fn try_template(template: &Path, ask: Option<&Path>, out: Option<&Path>) -> Result<Value> {
    let html = files::read_template(template)?;
    let name = template.file_stem().unwrap_or_default().to_string_lossy();
    crate::store::templates::check_html(&name, &html).map_err(ClientError::refused)?;
    let example = Sheet::of(&html).map_err(ClientError::refused)?.example;
    let mut carried = Carried::default();
    let (ask, data) = match ask {
        Some(ask) => asked(ask)?,
        None => (tried(), carried.stand_in(as_data(&example))),
    };
    let lacks = data_lacks(&example, Some(&data));
    let data = carried.take(data)?;
    let mut given = given("try", 1, &ask.into(), data, FILES);
    given["kinds"] = carried.kinds.into();
    given["carried"] = carried.files.into();
    let Document { before, after } = Document::of(&html);
    let trial = json!({ "given": given, "before": before, "after": after });
    let page = [
        ("{{colours}}", include_str!("../page/frame.css")),
        ("{{script}}", SCRIPT),
        ("{{trial}}", &embedded(&trial)),
    ];
    // The one from the agent goes in last, so nothing in it is taken for a place to fill.
    let page = page.iter().fold(PAGE.to_owned(), |page, (place, text)| {
        page.replacen(place, text, 1)
    });
    let out = out.map_or_else(|| template.with_extension("try.html"), Path::to_owned);
    write(&out, &page)?;
    let mut reply = json!({ "open": out.to_string_lossy() });
    if !lacks.is_empty() {
        reply["dataLacks"] = lacks.into();
    }
    if !carried.missing.is_empty() {
        reply["placeholders"] = carried.missing.into();
    }
    Ok(reply)
}

/// Each file that the ask in the file `path` names in its data, with its field. An ask that can't be read names
/// none: [`try_template`] says why.
pub(crate) fn ask_paths(path: &Path) -> Vec<(String, String)> {
    let Ok((_, data)) = asked(path) else {
        return Vec::new();
    };
    let ask = Map::from_iter([("data".to_owned(), data)]);
    let paths = files::paths_in(&ask).into_iter();
    paths
        .map(|(field, path)| (field, path.to_owned()))
        .collect()
}

/// The ask in the file `path` without its data, and that. A file that has only the data will do too.
fn asked(path: &Path) -> Result<(Map<String, Value>, Value)> {
    let bad = |why: String| ClientError::Ask(format!("{}: {why}", shown(path)));
    let text = files::read_whole(path)?;
    let ask: Value = serde_json::from_slice(&text).map_err(|e| bad(e.to_string()))?;
    let Value::Object(mut ask) = ask else {
        return Err(bad("an ask is a JSON object".into()));
    };
    match ask.remove("data") {
        Some(data @ Value::Object(_)) => Ok((ask, data)),
        Some(_) => Err(bad("data is a JSON object".into())),
        None if ask.contains_key("question") => Ok((ask, json!({}))),
        None => Ok((tried(), ask.into())),
    }
}

/// An ask around the example.
fn tried() -> Map<String, Value> {
    let ask = json!({
        "title": "Trying a template",
        "question": "With the example of its data",
        "options": [{ "key": "a", "label": "The first option" }, { "key": "b", "label": "The second option" }],
    });
    ask.as_object().cloned().unwrap_or_default()
}

/// The files that go into the page, by the ids that stand for them there.
#[derive(Default)]
struct Carried {
    files: Map<String, Value>,
    /// By address, as the board says it.
    kinds: Map<String, Value>,
    /// Those of the example that aren't on this computer.
    missing: Vec<String>,
}

impl Carried {
    /// Puts a picture with its name in the place of every picture of the example that isn't there.
    fn stand_in(&mut self, data: Value) -> Value {
        if let Some(path) = path_in(&data).filter(|path| !Path::new(path).is_file()) {
            let id = id_of(FIRST_MISSING + self.missing.len());
            let kind = api::kind(Some(stored_type(files::type_of(path))));
            let kind = if kind == "picture" { kind } else { "missing" };
            if kind == "picture" {
                self.carry(&id, "image/svg+xml", placeholder(path).as_bytes());
            }
            self.kinds.insert(address(&id), kind.into());
            self.missing.push(path.into());
            return address(&id).into();
        }
        match data {
            Value::Array(items) => items.into_iter().map(|item| self.stand_in(item)).collect(),
            Value::Object(fields) => {
                let fields = fields.into_iter();
                let fields = fields.map(|(name, value)| (name, self.stand_in(value)));
                Value::Object(fields.collect())
            }
            other => other,
        }
    }

    /// Reads every file that `data` names, as a push does, and puts its address there.
    fn take(&mut self, data: Value) -> Result<Value> {
        let mut ask = Map::from_iter([("data".to_owned(), data)]);
        let outgoing = Outgoing::take(&mut ask)?;
        for (n, (content_type, bytes)) in outgoing.contents().enumerate() {
            let stored = stored_type(content_type);
            let id = id_of(n);
            self.carry(&id, stored, bytes);
            let kind = api::kind(Some(stored));
            self.kinds.insert(address(&id), kind.into());
        }
        let data = ask.remove("data").unwrap_or_default();
        Ok(addressed(data, outgoing.len()))
    }

    fn carry(&mut self, id: &str, content_type: &str, bytes: &[u8]) {
        let file = json!({ "type": content_type, "base64": base64(bytes) });
        self.files.insert(id.into(), file);
    }
}

fn id_of(n: usize) -> String {
    format!("{n:032x}")
}

fn address(id: &str) -> String {
    format!("{FILES}{id}")
}

/// `upload:<n>` becomes the address of that file, if it is one of the first `count`.
fn addressed(data: Value, count: usize) -> Value {
    match data {
        Value::String(text) => {
            let n = text.strip_prefix("upload:").and_then(|n| n.parse().ok());
            match n.filter(|n| *n < count) {
                Some(n) => address(&id_of(n)).into(),
                None => text.into(),
            }
        }
        Value::Array(items) => items.into_iter().map(|v| addressed(v, count)).collect(),
        Value::Object(fields) => {
            let fields = fields.into_iter();
            Value::Object(
                fields
                    .map(|(name, v)| (name, addressed(v, count)))
                    .collect(),
            )
        }
        other => other,
    }
}

fn placeholder(name: &str) -> String {
    let name = name.replace('&', "&amp;").replace('<', "&lt;");
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"800\" height=\"500\"><rect width=\"800\" height=\"500\" \
         fill=\"#8fa3bf\"/><text x=\"400\" y=\"260\" font-family=\"system-ui, sans-serif\" font-size=\"36\" \
         text-anchor=\"middle\" fill=\"#10151d\">{name}</text></svg>"
    )
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let byte = |n: usize| u32::from(chunk.get(n).copied().unwrap_or_default());
        let bits = byte(0) << 16 | byte(1) << 8 | byte(2);
        for n in 0..4 {
            let letter = LETTERS[(bits >> (18 - 6 * n)) as usize & 63];
            out.push(if n <= chunk.len() { letter.into() } else { '=' });
        }
    }
    out
}

fn write(out: &Path, page: &str) -> Result<()> {
    if out.exists() && !is_made_by_us(out) {
        let why = "there is another file, which `try` didn't make: name a new one with out";
        return Err(ClientError::File {
            path: shown(out),
            why: why.into(),
        });
    }
    fs::write(out, page).map_err(|source| ClientError::Save {
        path: shown(out),
        source,
    })
}

fn is_made_by_us(path: &Path) -> bool {
    let mut start = Vec::new();
    let read = File::open(path).and_then(|file| {
        let length = MARK.len() as u64;
        file.take(length).read_to_end(&mut start)
    });
    read.is_ok() && start == MARK.as_bytes()
}

/// Where `read --out` puts the file of a template. One with something else in it stays: an agent may have begun
/// to change it.
pub(super) fn save(out: &Path, html: &str) -> Result<PathBuf> {
    match fs::read(out) {
        Ok(there) if there == html.as_bytes() => return Ok(out.into()),
        Ok(_) => {
            return Err(ClientError::File {
                path: shown(out),
                why: "there is another file already: name a new one".into(),
            })
        }
        Err(_) => {}
    }
    fs::write(out, html).map_err(|source| ClientError::Save {
        path: shown(out),
        source,
    })?;
    Ok(out.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_is_what_a_browser_reads() {
        for (bytes, text) in [
            (&b""[..], ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg=="),
            (&[0xfb, 0xff, 0xfe], "+//+"),
        ] {
            assert_eq!(base64(bytes), text);
        }
    }

    #[test]
    fn the_page_begins_with_its_mark_and_has_each_place_once() {
        assert!(PAGE.starts_with(MARK));
        for place in ["{{colours}}", "{{script}}", "{{trial}}"] {
            assert_eq!(PAGE.matches(place).count(), 1, "{place}");
        }
        // `</script>` in it would end it.
        assert!(!SCRIPT.contains("</script"));
    }
}
