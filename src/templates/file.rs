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
            return invalid(html, why);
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
    let is_example = |tag: &Tag| {
        tag.attribute("id") == Some("example")
            && (tag.attribute("type")).is_some_and(|t| t.eq_ignore_ascii_case("application/json"))
    };
    let Some(json) = named(html, "script")
        .find(is_example)
        .and_then(|tag| tag.content(html))
    else {
        let why = r#"the template has no example of its data: <script type="application/json" id="example">{…}</script>"#;
        return invalid(html, why);
    };
    match serde_json::from_str(json) {
        Ok(example @ Value::Object(_)) => Ok(example),
        Ok(_) => Err(Error::Invalid(
            "the example in the template is no JSON object, as `data` is".into(),
        )),
        Err(e) => Err(Error::Invalid(format!(
            "the example in the template isn't JSON: {e}"
        ))),
    }
}

/// `why`, and the reason that can't be seen in the file: a browser is kinder to a drawing without an end.
fn invalid<T>(html: &str, why: &str) -> Result<T> {
    let mut tags = Tags::of(html);
    tags.by_ref().for_each(drop);
    let hint = match tags.drawings {
        0 => "",
        _ => ". An <svg> or <math> in it is never closed, and nothing behind that is read",
    };
    Err(Error::Invalid(format!("{why}{hint}")))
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
    let Some(end) = named(html, "title").next().and_then(|tag| tag.close) else {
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
    named(html, "title").next()?.content(html)
}

/// What the author says that the template speaks.
pub(crate) fn language_in(html: &str) -> Option<&str> {
    named(html, "html").find_map(|tag| tag.attribute("lang"))
}

fn meta_in(html: &str) -> Option<Tag<'_>> {
    named(html, "meta").find(|tag| tag.attribute("name") == Some(META))
}

fn named<'a>(html: &'a str, name: &'static str) -> impl Iterator<Item = Tag<'a>> {
    Tags::of(html).filter(move |tag| tag.name.eq_ignore_ascii_case(name))
}

/// Each with its value.
type Attributes<'a> = Vec<(&'a str, &'a str)>;

/// One opening tag.
struct Tag<'a> {
    name: &'a str,
    attributes: Attributes<'a>,
    /// From `<` to behind `>`.
    range: Range<usize>,
    /// The closing tag, for an element with nothing but text in it.
    close: Option<Range<usize>>,
}

impl<'a> Tag<'a> {
    /// The first of that name counts, as in a browser.
    fn attribute(&self, wanted: &str) -> Option<&'a str> {
        let mut attributes = self.attributes.iter();
        let found = attributes.find(|(name, _)| name.eq_ignore_ascii_case(wanted));
        found.map(|(_, value)| *value)
    }

    fn content(&self, html: &'a str) -> Option<&'a str> {
        Some(&html[self.range.end..self.close.as_ref()?.start])
    }
}

/// The opening tags as a browser finds them: none in a comment, in the text of a script, or inside a drawing, whose
/// `<title>` is its own. It doesn't know a script that has `<!--` and then `<script` in it.
struct Tags<'a> {
    html: &'a str,
    at: usize,
    /// How many `<svg>` and `<math>` are open.
    drawings: usize,
}

impl<'a> Iterator for Tags<'a> {
    type Item = Tag<'a>;

    fn next(&mut self) -> Option<Tag<'a>> {
        loop {
            let start = self.at + self.html[self.at..].find('<')?;
            let rest = &self.html[start + 1..];
            let is_letter = |byte: Option<&u8>| byte.is_some_and(u8::is_ascii_alphabetic);
            if rest.starts_with("!--") {
                self.at = start + 2 + self.html[start + 2..].find("-->")? + 3;
            } else if is_letter(rest.as_bytes().first()) {
                if let Some(tag) = self.opened(start)? {
                    return Some(tag);
                }
            } else if rest.starts_with('/') && is_letter(rest.as_bytes().get(1)) {
                let (name, _, end) = parts(self.html, start + 2)?;
                self.at = end;
                if is_drawing(name) {
                    self.drawings = self.drawings.saturating_sub(1);
                }
            } else {
                self.at = start + 1;
            }
        }
    }
}

impl<'a> Tags<'a> {
    fn of(html: &'a str) -> Self {
        Tags {
            html,
            at: 0,
            drawings: 0,
        }
    }

    /// The tag that begins at `start`, or nothing for one in a drawing. `None` if the file ends in it.
    fn opened(&mut self, start: usize) -> Option<Option<Tag<'a>>> {
        let (name, attributes, end) = parts(self.html, start + 1)?;
        self.at = end;
        if is_drawing(name) && !self.html[..end].ends_with("/>") {
            self.drawings += 1;
        }
        if self.drawings > 0 {
            return Some(None);
        }
        let mut close = None;
        if TEXT_ONLY.iter().any(|only| name.eq_ignore_ascii_case(only)) {
            close = closing(self.html, name, end);
            self.at = close.as_ref().map_or(self.html.len(), |close| close.end);
        }
        Some(Some(Tag {
            name,
            attributes,
            range: start..end,
            close,
        }))
    }
}

/// What stands in these is text, whatever it looks like.
const TEXT_ONLY: [&str; 8] = [
    "title", "script", "style", "textarea", "xmp", "iframe", "noembed", "noframes",
];

fn is_drawing(name: &str) -> bool {
    name.eq_ignore_ascii_case("svg") || name.eq_ignore_ascii_case("math")
}

/// The name and the attributes of the tag whose name begins at `from`, and where it ends. A quote opens a value only
/// behind `=`.
fn parts(html: &str, from: usize) -> Option<(&str, Attributes<'_>, usize)> {
    let until = |from: usize, ends: fn(u8) -> bool| {
        let found = html.as_bytes()[from..].iter().position(|b| ends(*b))?;
        Some(from + found)
    };
    let mut at = until(from, |b| {
        b.is_ascii_whitespace() || matches!(b, b'/' | b'>')
    })?;
    let name = &html[from..at];
    let mut attributes = Vec::new();
    loop {
        at = until(at, |b| !b.is_ascii_whitespace() && b != b'/')?;
        if html.as_bytes()[at] == b'>' {
            return Some((name, attributes, at + 1));
        }
        // An `=` at the start belongs to the name.
        let end = until(at + html[at..].chars().next()?.len_utf8(), |b| {
            b.is_ascii_whitespace() || matches!(b, b'/' | b'>' | b'=')
        })?;
        let key = &html[at..end];
        at = until(end, |b| !b.is_ascii_whitespace())?;
        let mut value = "";
        if html.as_bytes()[at] == b'=' {
            at = until(at + 1, |b| !b.is_ascii_whitespace())?;
            (value, at) = match html.as_bytes()[at] {
                quote @ (b'"' | b'\'') => {
                    let length = html[at + 1..].find(char::from(quote))?;
                    (&html[at + 1..at + 1 + length], at + length + 2)
                }
                _ => {
                    let end = until(at, |b| b.is_ascii_whitespace() || b == b'>')?;
                    (&html[at..end], end)
                }
            };
        }
        attributes.push((key, value));
    }
}

/// The next closing tag of `name`, and not of a longer name.
fn closing(html: &str, name: &str, from: usize) -> Option<Range<usize>> {
    let bytes = html.as_bytes();
    let mut at = from;
    loop {
        at += html[at..].find("</")?;
        let end = at + 2 + name.len();
        let ends = bytes
            .get(end)
            .is_some_and(|b| b.is_ascii_whitespace() || matches!(b, b'>' | b'/'));
        if ends && bytes[at + 2..end].eq_ignore_ascii_case(name.as_bytes()) {
            return Some(at..end + html[end..].find('>')? + 1);
        }
        at += 2;
    }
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

    /// Each of these looks like a tag and is none, and the board's own line must not land in it.
    #[test]
    fn a_tag_is_only_what_a_browser_takes_for_one() {
        let example =
            |json: &str| format!(r#"<script type="application/json" id="example">{json}</script>"#);
        let titled = r#"{"svg": "<title>a</title><meta name=keelboard content=9>"}"#;
        for before in [
            &example(titled)[..],
            "<!-- <title>a</title> <script it's -->",
            "<!--><!-- <meta name=keelboard content=9> -->",
            "<script>x = '<title>' + n + '</title>'; if (a <b) c = \"</p>\"</script>",
            "<style>/* <title>a</title> */</style><textarea><title>a</title></textarea>",
            "<svg><title>a</title><g/></svg><svg viewBox='0 0 1 1'/>",
            "<p it's title='<title>a</title>' x=\">\">1 < 2 </ 3 <",
        ] {
            let html = format!("{before}\n<title>Seats</title>\n{}", example(titled));
            let sheet = Sheet::of(&html).unwrap_or_else(|e| panic!("{e}: {html}"));
            assert_eq!((&*sheet.about, sheet.interface), ("Seats", None), "{html}");
            let saved = stamped(&html);
            let line = "\n<title>Seats</title><meta name=\"keelboard\" content=\"1\">\n";
            assert!(saved.contains(line), "{saved}");
            let again = Sheet::of(&saved).unwrap();
            assert_eq!((again.example, again.interface), (sheet.example, Some(1)));
        }
        for none in [
            "<script>x = '<title>a</title>'</script>",
            "<!-- <title>a</title>",
            "<svg><title>a</title></svg>",
        ] {
            let told = Sheet::of(&format!("{EXAMPLE}{none}"))
                .unwrap_err()
                .to_string();
            assert!(told.contains("no <title>"), "{none}: {told}");
            assert!(!told.contains("never closed"), "{told}");
        }
        let endless = format!("<div><svg><path d='M0 0'/></div><title>x</title>{EXAMPLE}");
        let told = Sheet::of(&endless).unwrap_err().to_string();
        assert!(told.contains("never closed"), "{told}");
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
