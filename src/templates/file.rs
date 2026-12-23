//! What the board reads of a template's file (ADR-0017): what it is for, an example of its `data`, and the version
//! of the interface it was written for. It checks nothing else, and never runs the file.

use std::ops::Range;

use serde_json::Value;

use crate::error::{Error, Result};

/// Of `ask` and the ready parts, as `src/page/frame.js` and `src/page/parts.js` give them. It goes up only when
/// something that a template may use changes or goes. The board then keeps the older one for the templates of
/// that number.
pub(crate) const INTERFACE: u32 = 1;
/// Room for a library in the file: a template loads nothing from the internet.
pub const MAX_TEMPLATE_BYTES: usize = 1024 * 1024;

const META: &str = "keelboard";

/// The parts that another session needs to use it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Sheet {
    /// Its `<title>`.
    pub about: String,
    /// Of its `data`. A name in it that ends in `?` may be left out.
    pub example: Value,
    /// Without a number the file was never saved.
    pub interface: Option<u32>,
}

impl Sheet {
    /// Refused without a title or an example, each in its own words. A newer interface is only told.
    pub fn of(html: &str) -> Result<Self> {
        let about = title_in(html)
            .map(|title| title.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|title| !title.is_empty());
        let Some(about) = about else {
            let why = "the template has no <title>: it says in one line what the template is for";
            return Err(Error::Invalid(why.into()));
        };
        Ok(Sheet {
            about,
            example: example_in(html)?,
            interface: interface_in(html)?,
        })
    }
}

/// From `<script type="application/json" id="example">`.
pub(crate) fn example_in(html: &str) -> Result<Value> {
    let invalid = |why: String| Err(Error::Invalid(why));
    let is_example = |tag: &Tag| {
        tag.attribute("id") == Some("example")
            && (tag.attribute("type")).is_some_and(|t| t.eq_ignore_ascii_case("application/json"))
    };
    let Some(json) = tags(html, "script")
        .find(is_example)
        .and_then(|tag| tag.content())
    else {
        return invalid(
            r#"the template has no example of its data: <script type="application/json" id="example">{…}</script>"#
                .into(),
        );
    };
    match serde_json::from_str(json) {
        Ok(example @ Value::Object(_)) => Ok(example),
        Ok(_) => invalid("the example in the template is no JSON object, as `data` is".into()),
        Err(e) => invalid(format!("the example in the template isn't JSON: {e}")),
    }
}

/// The number that the board has written into the file, or the author.
pub(crate) fn interface_in(html: &str) -> Result<Option<u32>> {
    let Some(tag) = meta_in(html) else {
        return Ok(None);
    };
    let number = tag.attribute("content").unwrap_or_default().parse().ok();
    match number.filter(|n| *n > 0) {
        Some(n) => Ok(Some(n)),
        None => Err(Error::Invalid(format!(
            r#"<meta name="{META}"> in the template has to be a whole number: leave the line out, and the board writes it"#
        ))),
    }
}

/// The file with the number of the interface in it, on the line of the title: an error names a line of the
/// author's own file.
pub(crate) fn stamped(html: &str) -> String {
    if meta_in(html).is_some() {
        return html.into();
    }
    let Some(end) = tags(html, "title").next().and_then(|tag| tag.close()) else {
        return html.into();
    };
    let (before, after) = html.split_at(end.end);
    format!(r#"{before}<meta name="{META}" content="{INTERFACE}">{after}"#)
}

/// Whether `new` is the template that is saved as `old`: with the number and without it, it is the same one.
pub(crate) fn is_same(old: &str, new: &str) -> bool {
    let number = |html| interface_in(html).ok().flatten();
    bare(old) == bare(new) && (number(new).is_none() || number(new) == number(old))
}

fn bare(html: &str) -> String {
    let mut html = html.to_owned();
    if let Some(range) = meta_in(&html).map(|tag| tag.range) {
        html.replace_range(range, "");
    }
    html
}

fn title_in(html: &str) -> Option<&str> {
    tags(html, "title").next()?.content()
}

fn meta_in(html: &str) -> Option<Tag<'_>> {
    tags(html, "meta").find(|tag| tag.attribute("name") == Some(META))
}

/// One opening tag.
struct Tag<'a> {
    html: &'a str,
    name: &'static str,
    /// From `<` to behind `>`.
    range: Range<usize>,
}

impl<'a> Tag<'a> {
    fn attribute(&self, wanted: &str) -> Option<&'a str> {
        let mut rest = &self.html[self.range.start + 1 + self.name.len()..self.range.end - 1];
        loop {
            rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
            let end = rest.find(|c: char| c.is_ascii_whitespace() || c == '=' || c == '/')?;
            let name = &rest[..end];
            rest = rest[end..].trim_start();
            let Some(value) = rest.strip_prefix('=').map(str::trim_start) else {
                continue;
            };
            let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
            let (value, after) = match quote {
                Some(quote) => value[1..].split_once(quote)?,
                None => value.split_at(
                    value
                        .find(|c: char| c.is_ascii_whitespace())
                        .unwrap_or(value.len()),
                ),
            };
            if name.eq_ignore_ascii_case(wanted) {
                return Some(value);
            }
            rest = after;
        }
    }

    fn content(&self) -> Option<&'a str> {
        Some(&self.html[self.range.end..self.close()?.start])
    }

    /// The next closing tag of the same name.
    fn close(&self) -> Option<Range<usize>> {
        let start = find(self.html, "</", self.name, self.range.end)?;
        let end = start + self.html[start..].find('>')? + 1;
        Some(start..end)
    }
}

fn tags<'a>(html: &'a str, name: &'static str) -> impl Iterator<Item = Tag<'a>> {
    let mut from = 0;
    std::iter::from_fn(move || {
        let start = find(html, "<", name, from)?;
        let mut quote = None;
        let end = html[start..].bytes().position(|b| {
            match (quote, b) {
                (None, b'>') => return true,
                (None, b'"' | b'\'') => quote = Some(b),
                (Some(open), b) if open == b => quote = None,
                _ => {}
            }
            false
        })?;
        from = start + end + 1;
        let range = start..from;
        Some(Tag { html, name, range })
    })
}

/// Where `open` and then `name` stand, in letters of either case, and not a longer name.
fn find(html: &str, open: &str, name: &str, from: usize) -> Option<usize> {
    let bytes = html.as_bytes();
    let length = open.len() + name.len();
    let mut at = from;
    while let Some(next) = html.get(at..)?.find(open) {
        at += next;
        let word = bytes.get(at + open.len()..at + length)?;
        let ends = bytes
            .get(at + length)
            .is_some_and(|b| b.is_ascii_whitespace() || matches!(b, b'>' | b'/'));
        if ends && word.eq_ignore_ascii_case(name.as_bytes()) {
            return Some(at);
        }
        at += open.len();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const EXAMPLE: &str = r#"<script type="application/json" id="example">{"a": 1}</script>"#;

    #[test]
    fn what_a_session_needs_is_read_however_the_tags_are_written() {
        for html in [
            format!("<title>Seats</title>{EXAMPLE}"),
            format!("<!doctype html><TITLE lang=en>\n  Seats\n</TITLE >\n{EXAMPLE}"),
            "<title>Seats</title><script defer id=example data-x='>' type='application/JSON'\n>{\"a\": 1}</SCRIPT>"
                .into(),
            format!("<script id=\"example\">0</script><titles>no</titles><title>Seats</title>{EXAMPLE}"),
        ] {
            let sheet = Sheet::of(&html).unwrap_or_else(|e| panic!("{e}: {html}"));
            assert_eq!((&*sheet.about, sheet.example), ("Seats", json!({ "a": 1 })), "{html}");
            assert_eq!(sheet.interface, None);
        }
    }

    #[test]
    fn what_is_missing_or_broken_has_its_own_words() {
        let cases = [
            ("", "no <title>"),
            ("<title>x", "no <title>"),
            ("<title> \n </title>", "no <title>"),
            ("<title>x</title>", "no example"),
            (
                r#"<title>x</title><script id="example">{}</script>"#,
                "no example",
            ),
            (
                r#"<title>x</title><script type="application/json" id="example">{}"#,
                "no example",
            ),
            (
                r#"<title>x</title><script type="application/json" id="example">{a: 1}</script>"#,
                "isn't JSON",
            ),
            (
                r#"<title>x</title><script type="application/json" id="example">[1]</script>"#,
                "no JSON object",
            ),
        ];
        for (html, words) in cases {
            let told = Sheet::of(html).unwrap_err().to_string();
            assert!(told.contains(words), "{html}: {told}");
        }
        for number in ["", "0", "-1", "one", "1.5"] {
            let meta = format!(r#"<meta name="keelboard" content="{number}">"#);
            let html = format!("<title>x</title>{meta}{EXAMPLE}");
            let told = Sheet::of(&html).unwrap_err().to_string();
            assert!(told.contains("whole number"), "{number}: {told}");
        }
    }

    #[test]
    fn the_number_of_the_interface_goes_in_once_and_moves_no_line() {
        let html = format!("<!-- ї -->\n<title>Seats</title>\n{EXAMPLE}\n<p>x</p>");
        let saved = stamped(&html);
        assert_eq!(interface_in(&saved).unwrap(), Some(INTERFACE));
        assert!(saved.contains("</title><meta name=\"keelboard\" content=\"1\">\n"));
        assert_eq!(saved.lines().count(), html.lines().count());
        assert_eq!(stamped(&saved), saved);
        assert!(is_same(&saved, &html) && is_same(&saved, &saved));
        assert!(!is_same(&saved, &format!("{html} ")));
        let written = html.replace("</title>", "</title><META content='1' name='keelboard' />");
        assert_eq!(stamped(&written), written);
        assert!(is_same(&saved, &written));
        let newer = saved.replace("content=\"1\"", "content=\"2\"");
        assert!(!is_same(&saved, &newer));
    }
}
