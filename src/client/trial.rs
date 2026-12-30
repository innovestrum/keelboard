//! `manage-templates try` (ADR-0017): one file that shows a template in any browser, with no board. It carries the
//! template, the ask and its files, and a script of its own plays the page and the owner. The template runs in the
//! same frame and behind the same script as on the board.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use super::files::{self, Outgoing};
use super::text::shown;
use super::{ClientError, Result};
use crate::api;
use crate::blobs::{path_in, stored_type};
use crate::language::Language;
use crate::store::check_unpushed;
use crate::templates::document::{embedded, given, speak, Document};
use crate::templates::file::Sheet;
use crate::templates::{as_data, data_lacks};

/// How each of these files begins, also one that was made when the command was `template try`: anything else under
/// that name is the agent's and stays.
const MARK: &str = "<!doctype html><!-- Made by `keelboard ";
const PAGE: &str = include_str!("trial/page.html");
const SCRIPT: &str = include_str!("trial/page.js");
/// Every address in `data` begins with it, as on the board.
const FILES: &str = "/_blob/";
/// The first number of a file that isn't there, behind any that are.
const FIRST_PLACEHOLDER: usize = 1 << 16;

/// Writes the file for `template` to `out`, or beside the template, and says where it is. The ask in the file `ask`
/// is one as for a push, or a list of two: the second is the first one corrected. Without it the template draws its
/// own example.
pub fn try_template(template: &Path, ask: Option<&Path>, out: Option<&Path>) -> Result<Value> {
    let html = files::read_template(template)?;
    let name = template.file_stem().unwrap_or_default().to_string_lossy();
    crate::store::templates::check_html(&name, &html).map_err(ClientError::refused)?;
    let example = Sheet::of(&html).map_err(ClientError::refused)?.example;
    let mut carried = Carried::default();
    let is_own = ask.is_some();
    let asks = match ask {
        Some(ask) => asked(ask)?,
        None => vec![(tried(), carried.stand_in(as_data(&example)))],
    };
    let (mut lacks, mut shown) = (Vec::new(), Vec::new());
    for (ask, data) in asks {
        let which = if shown.is_empty() { "" } else { "corrected: " };
        let missing = data_lacks(&example, Some(&data)).into_iter();
        lacks.extend(missing.map(|lack| format!("{which}{lack}")));
        let data = carried.take(data)?;
        if is_own {
            let mut whole = ask.clone();
            whole.insert("data".into(), data.clone());
            check_unpushed(whole).map_err(ClientError::refused)?;
        }
        shown.push(given("try", 1, &ask.into(), data, FILES));
    }
    let corrected = shown.get_mut(1).map(|second| second["ask"].take());
    let mut given = shown.swap_remove(0);
    speak(&mut given, &html, Language::English);
    given["kinds"] = carried.kinds.into();
    given["carried"] = carried.files.into();
    let Document { before, after } = Document::of(&html);
    let trial = json!({
        "given": given, "corrected": corrected, "before": before, "after": after
    });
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
    if !carried.placeholders.is_empty() {
        reply["placeholders"] = carried.placeholders.into();
    }
    Ok(reply)
}

/// Each file that the ask in the file `path` names in its data, with its field. An ask that can't be read names
/// none: [`try_template`] says why.
pub(crate) fn ask_paths(path: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for (_, data) in asked(path).unwrap_or_default() {
        let ask = Map::from_iter([("data".to_owned(), data)]);
        let paths = files::paths_in(&ask).into_iter();
        found.extend(paths.map(|(field, path)| (field, path.to_owned())));
    }
    found
}

/// An ask without its data, and that.
type Parts = (Map<String, Value>, Value);

/// The ask in the file `path`, or both.
fn asked(path: &Path) -> Result<Vec<Parts>> {
    let bad = |why: &str| ClientError::Ask(format!("{}: {why}", shown(path)));
    let text = files::read_whole(path)?;
    let asks = match serde_json::from_slice(&text).map_err(|e| bad(&e.to_string()))? {
        Value::Array(asks) if (1..=2).contains(&asks.len()) => asks,
        Value::Array(_) => return Err(bad("a list has an ask and the same one corrected")),
        ask => vec![ask],
    };
    asks.into_iter()
        .map(|ask| {
            let (ask, data) = parts_of(ask).map_err(bad)?;
            Ok((ask.unwrap_or_else(tried), data))
        })
        .collect()
}

/// The ask in the file `path`, as the owner is to see a template with it; of a list the first one. Its `files` stand
/// outside of the template.
pub(super) fn example_in(path: &Path) -> Result<Map<String, Value>> {
    let bad = |why: &str| ClientError::Ask(format!("{}: {why}", shown(path)));
    let ask = serde_json::from_slice(&files::read_whole(path)?).map_err(|e| bad(&e.to_string()))?;
    let ask = match ask {
        Value::Array(asks) => asks.into_iter().next().unwrap_or_default(),
        ask => ask,
    };
    let (ask, data) = parts_of(ask).map_err(bad)?;
    let mut ask = ask.unwrap_or_default();
    ask.remove("files");
    ask.insert("data".into(), data);
    Ok(ask)
}

/// The same as it stands in the file, which may have the data alone.
type Asked = (Option<Map<String, Value>>, Value);

fn parts_of(ask: Value) -> std::result::Result<Asked, &'static str> {
    let Value::Object(mut ask) = ask else {
        return Err("an ask is a JSON object");
    };
    match ask.remove("data") {
        Some(data @ Value::Object(_)) => Ok(((!ask.is_empty()).then_some(ask), data)),
        Some(_) => Err("data is a JSON object"),
        None if ask.contains_key("question") => Ok((Some(ask), json!({}))),
        None => Ok((None, ask.into())),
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
    /// How many were read, which is the number of the next one.
    read: usize,
    /// Those that the example names.
    placeholders: Vec<String>,
}

impl Carried {
    /// Puts a picture with its name in the place of every picture of the example. None is read, also if it is there:
    /// the template may be another agent's, and could name any file of this computer.
    fn stand_in(&mut self, data: Value) -> Value {
        if let Some(path) = path_in(&data) {
            let id = id_of(FIRST_PLACEHOLDER + self.placeholders.len());
            let kind = api::kind(Some(stored_type(files::type_of(path))));
            let kind = if kind == "picture" { kind } else { "missing" };
            if kind == "picture" {
                self.carry(&id, "image/svg+xml", placeholder(path).as_bytes());
            }
            self.kinds.insert(address(&id), kind.into());
            self.placeholders.push(path.into());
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
        let first = self.read;
        for (content_type, bytes) in outgoing.contents() {
            let stored = stored_type(content_type);
            let id = id_of(self.read);
            self.read += 1;
            self.carry(&id, stored, bytes);
            let kind = api::kind(Some(stored));
            self.kinds.insert(address(&id), kind.into());
        }
        let data = ask.remove("data").unwrap_or_default();
        Ok(addressed(data, first..first + outgoing.len()))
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

/// `upload:<n>` becomes the address of that file, if there is one: theirs are the numbers `read`.
fn addressed(data: Value, read: Range<usize>) -> Value {
    match data {
        Value::String(text) => {
            let n = text.strip_prefix("upload:");
            let n = n.and_then(|n| n.parse::<usize>().ok());
            match n.filter(|n| *n < read.len()) {
                Some(n) => address(&id_of(read.start + n)).into(),
                None => text.into(),
            }
        }
        Value::Array(items) => {
            let items = items.into_iter();
            items.map(|item| addressed(item, read.clone())).collect()
        }
        Value::Object(fields) => {
            let fields = fields.into_iter();
            let fields = fields.map(|(name, value)| (name, addressed(value, read.clone())));
            Value::Object(fields.collect())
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

pub(crate) fn base64(bytes: &[u8]) -> String {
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
    check_name(out)?;
    if is_made_by_us(out) {
        return fs::write(out, page).map_err(|source| not_saved(out, source));
    }
    let taken = "there is another file, which `try` didn't make: name a new one with out";
    create(out, page, taken)
}

/// The text may be another agent's, so it must not become a program or a setting.
fn check_name(out: &Path) -> Result<()> {
    if out
        .extension()
        .is_some_and(|end| end.eq_ignore_ascii_case("html"))
    {
        return Ok(());
    }
    Err(unusable(out, "the name of the file to write ends in .html"))
}

/// Writes a new file; `taken` says why one that is there stays.
fn create(out: &Path, text: &str, taken: &str) -> Result<()> {
    let file = OpenOptions::new().write(true).create_new(true).open(out);
    match file.and_then(|mut file| file.write_all(text.as_bytes())) {
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Err(unusable(out, taken)),
        written => written.map_err(|source| not_saved(out, source)),
    }
}

fn unusable(path: &Path, why: &str) -> ClientError {
    ClientError::File {
        path: shown(path),
        why: why.into(),
    }
}

fn not_saved(path: &Path, source: std::io::Error) -> ClientError {
    ClientError::Save {
        path: shown(path),
        source,
    }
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
    check_name(out)?;
    if fs::read(out).is_ok_and(|there| there == html.as_bytes()) {
        return Ok(out.into());
    }
    create(out, html, "there is another file already: name a new one")?;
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
