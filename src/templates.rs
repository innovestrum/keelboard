//! The templates an ask can name (ADR-0017): the file of each one, and what it takes as `data`. The file runs
//! in the owner's browser, in the frame of [`crate::api`], and never here.

use std::collections::BTreeMap;
use std::fmt;

use serde_json::{Map, Value};

use crate::blobs::{path_in, BlobId};
use crate::error::{Error, Result};

/// It also draws the `files` of an ask.
pub(crate) const GALLERY: &str = "gallery";
/// How many things that `data` lacks one reply names.
const MAX_LACKS: usize = 10;

/// By name. Those an agent saves (#46) have a version beside the name.
#[derive(Debug, Clone)]
pub struct Templates(BTreeMap<String, Template>);

#[derive(Debug, Clone)]
struct Template {
    html: String,
    /// Built into this binary, so the page can take its word for what nobody else could prove.
    ours: bool,
    /// Of its `data`. A name in it that ends in `?` may be left out.
    example: Value,
}

impl Default for Templates {
    /// keelboard's own.
    fn default() -> Self {
        let ours = [
            ("compare", include_str!("templates/compare.html")),
            (GALLERY, include_str!("templates/gallery.html")),
            ("table", include_str!("templates/table.html")),
        ];
        let none = Ok(Templates(BTreeMap::new()));
        ours.into_iter()
            .fold(none, |known: Result<Self>, (name, html)| {
                known?.add(name, html, true)
            })
            .expect("each of our own shows an example of its data")
    }
}

impl Templates {
    /// `html` is the whole file. It shows an example of its `data` in
    /// `<script type="application/json" id="example">`.
    pub fn with(self, name: &str, html: &str) -> Result<Self> {
        self.add(name, html, false)
    }

    fn add(mut self, name: &str, html: &str, ours: bool) -> Result<Self> {
        let example = example_in(html)
            .ok_or_else(|| Error::Invalid(format!("template {name} has no example of its data")))?;
        let html = html.to_owned();
        let template = Template {
            html,
            ours,
            example,
        };
        self.0.insert(name.into(), template);
        Ok(self)
    }

    pub(crate) fn html(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(|template| template.html.as_str())
    }

    pub(crate) fn is_ours(&self, name: &str) -> bool {
        self.0.get(name).is_some_and(|template| template.ours)
    }

    /// For an ask that names one this board doesn't have.
    pub(crate) fn unknown(&self, id: &str, name: &str) -> Error {
        Error::UnknownTemplate {
            id: id.into(),
            name: name.into(),
            known: self.0.keys().cloned().collect(),
        }
    }

    /// The template that `ask` names is one of these. Asked of a new push only: an ask that is up stays.
    pub(crate) fn check(&self, id: &str, ask: &Value) -> Result<()> {
        match ask.get("template").and_then(Value::as_str) {
            Some(name) if !self.0.contains_key(name) => Err(self.unknown(id, name)),
            _ => Ok(()),
        }
    }

    /// What the example of `name` has and `data` doesn't, down into lists: `marks[].at: 3 of 12`.
    pub(crate) fn lacks(&self, name: &str, data: Option<&Value>) -> Vec<String> {
        let nothing = Value::Object(Map::new());
        let Some(template) = self.0.get(name) else {
            return Vec::new();
        };
        let mut lacks = lacks(&template.example, data.unwrap_or(&nothing), "");
        lacks.truncate(MAX_LACKS);
        lacks.iter().map(Lack::to_string).collect()
    }
}

fn example_in(html: &str) -> Option<Value> {
    let (_, rest) = html.split_once(r#"id="example">"#)?;
    let (json, _) = rest.split_once("</script>")?;
    let example = serde_json::from_str(json).ok()?;
    Some(example).filter(Value::is_object)
}

/// One thing that is missing, and in how many entries of the list around it.
struct Lack {
    what: String,
    count: Option<(usize, usize)>,
}

impl Lack {
    fn one(what: String) -> Vec<Self> {
        vec![Lack { what, count: None }]
    }
}

impl fmt::Display for Lack {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.count {
            Some((lacking, all)) if all > 1 => write!(f, "{}: {lacking} of {all}", self.what),
            _ => f.write_str(&self.what),
        }
    }
}

/// `at` comes from the example, so no text of an ask gets into it.
fn lacks(example: &Value, data: &Value, at: &str) -> Vec<Lack> {
    // A file may stand for anything: a template can fetch its rows.
    let is_file = data.as_str().and_then(BlobId::from_url).is_some();
    if is_file || path_in(example).is_some() {
        return Vec::new();
    }
    match (example, data) {
        (Value::Array(examples), Value::Array(items)) => match examples.first() {
            Some(example) => in_list(example, items, &format!("{at}[]")),
            None => Vec::new(),
        },
        (Value::Array(_), _) => Lack::one(format!("{at} isn't a list")),
        (Value::Object(example), Value::Object(data)) => example
            .iter()
            .flat_map(|(name, example)| {
                let field = name.strip_suffix('?').unwrap_or(name);
                let at = match at {
                    "" => field.to_owned(),
                    at => format!("{at}.{field}"),
                };
                match data.get(field).filter(|value| !value.is_null()) {
                    Some(value) => lacks(example, value, &at),
                    None if name.ends_with('?') => Vec::new(),
                    None => Lack::one(at),
                }
            })
            .collect(),
        (Value::Object(_), _) => Lack::one(format!("{at} isn't an object")),
        _ => Vec::new(),
    }
}

/// The same thing missing in several entries is told once. In a list within a list, the entries of the outer
/// one are counted.
fn in_list(example: &Value, items: &[Value], at: &str) -> Vec<Lack> {
    let mut found: Vec<(String, usize)> = Vec::new();
    for lack in items.iter().flat_map(|item| lacks(example, item, at)) {
        match found.iter_mut().find(|(what, _)| *what == lack.what) {
            Some((_, count)) => *count += 1,
            None => found.push((lack.what, 1)),
        }
    }
    let told = |(what, count)| Lack {
        what,
        count: Some((count, items.len())),
    };
    found.into_iter().map(told).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn one(name: &str, example: &Value) -> Templates {
        let html = format!(r#"<script type="application/json" id="example">{example}</script>"#);
        Templates::default().with(name, &html).unwrap()
    }

    #[test]
    fn a_file_without_an_example_is_no_template() {
        for html in [
            "<p>x</p>",
            r#"<script id="example">[1]</script>"#,
            r#"<script id="example">{</script>"#,
        ] {
            assert!(Templates::default().with("x", html).is_err(), "{html}");
        }
    }

    #[test]
    fn one_that_takes_the_name_of_ours_is_none_of_ours() {
        assert!(Templates::default().is_ours(GALLERY));
        let replaced = one(GALLERY, &json!({}));
        assert!(!replaced.is_ours(GALLERY));
        assert!(replaced.is_ours("compare") && !replaced.is_ours("nobody"));
    }

    #[test]
    fn what_is_missing_is_named_down_into_lists() {
        let example = json!({
            "title": "Spring", "note?": "optional", "photo": { "path": "a.png" },
            "place": { "city": "Lviv", "street?": "Zelena" },
            "marks": [{ "at": [1, 2], "name": "bed", "tags": [{ "id": 1 }], "colour?": "red" }],
        });
        let templates = one("map", &example);
        let lacks = |data: Value| templates.lacks("map", Some(&data));
        assert!(lacks(example.clone()).is_empty());
        let file = format!("/_blob/{}", "0a".repeat(16));
        // What an ask has more than the example is its own.
        let whole = json!({ "title": 1, "photo": file, "place": { "city": "Kyiv" }, "marks": file, "x": 1 });
        assert!(lacks(whole).is_empty());
        assert_eq!(
            templates.lacks("map", None),
            ["marks", "photo", "place", "title"]
        );
        let items = json!([
            { "at": [], "name": "a", "tags": [{}, {}] },
            { "name": null, "tags": [] },
            "a text",
        ]);
        let wrong = json!({ "title": "", "photo": file, "place": "Kyiv", "marks": items });
        assert_eq!(
            lacks(wrong),
            [
                "marks[].tags[].id: 1 of 3",
                "marks[].at: 1 of 3",
                "marks[].name: 1 of 3",
                "marks[] isn't an object: 1 of 3",
                "place isn't an object"
            ]
        );
        let one = json!({ "title": "", "photo": file, "place": { "city": "" }, "marks": [{}] });
        assert_eq!(lacks(one), ["marks[].at", "marks[].name", "marks[].tags"]);
        assert!(templates.lacks("other", None).is_empty());
    }

    #[test]
    fn a_reply_names_ten_things_at_most() {
        let example: Map<String, Value> = (0..30).map(|n| (format!("f{n}"), n.into())).collect();
        let templates = one("wide", &example.into());
        assert_eq!(templates.lacks("wide", None).len(), MAX_LACKS);
    }
}
