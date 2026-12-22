//! How long the texts of an ask may be (ADR-0008), in characters: a byte limit would cut Cyrillic at
//! half the length of English. Checked on a push only, so an older ask with longer texts lives on.

use serde_json::Value;

use super::MAX_TOLD;
use crate::error::{Error, Result};
use crate::model::LongText;

/// A text may be this many times its comfortable length before the push is refused.
const GENEROUS: usize = 10;
const REF: usize = 200;
const REF_NAME: usize = 32;

/// The texts of `doc` that take more than a glance on a phone.
pub(super) fn long_texts(doc: &Value) -> Vec<LongText> {
    over(owner_texts(doc))
}

/// Refuses texts over the caps, which the schema has as `maxLength`: its own error would quote the
/// text and not say how long it is. Names the first [`MAX_TOLD`] of them.
pub(super) fn check_lengths(id: &str, doc: &Value) -> Result<()> {
    let capped = owner_texts(doc).map(|(field, text, limit)| (field, text, limit * GENEROUS));
    let mut texts = over(capped.chain(refs(doc)));
    if texts.is_empty() {
        return Ok(());
    }
    texts.truncate(MAX_TOLD);
    Err(Error::TooLong {
        id: id.into(),
        texts,
    })
}

type Text<'a> = (String, &'a Value, usize);

fn over<'a>(texts: impl Iterator<Item = Text<'a>>) -> Vec<LongText> {
    texts
        .filter_map(|(field, text, limit)| {
            let length = text.as_str()?.chars().count();
            (length > limit).then_some(LongText {
                field,
                length,
                limit,
            })
        })
        .collect()
}

/// What the owner reads, with the length that is still comfortable. On a phone 375 px wide that is 3 or
/// 4 lines for a title or a label, 5 for the question, 13 for a paragraph of context.
fn owner_texts(doc: &Value) -> impl Iterator<Item = Text<'_>> {
    let fields = [
        ("title", 90),
        ("question", 200),
        ("why", 300),
        ("blocks", 200),
    ];
    let fields = fields
        .into_iter()
        .filter_map(|(name, limit)| Some((format!("/{name}"), doc.get(name)?, limit)));
    let context = items(doc, "context").map(|(at, text)| (at, text, 600));
    let in_items = [
        ("options", "label", 80),
        ("options", "detail", 300),
        ("files", "name", 100),
    ];
    let in_items = in_items.into_iter().flat_map(move |(list, name, limit)| {
        items(doc, list)
            .filter_map(move |(at, item)| Some((format!("{at}/{name}"), item.get(name)?, limit)))
    });
    fields.chain(context).chain(in_items)
}

fn items<'a>(doc: &'a Value, list: &'static str) -> impl Iterator<Item = (String, &'a Value)> {
    let found = doc.get(list).and_then(Value::as_array);
    let found = found.into_iter().flatten().enumerate();
    found.map(move |(i, item)| (format!("/{list}/{i}"), item))
}

/// An over-long name is the schema's to refuse, and must not get into the error.
fn refs(doc: &Value) -> impl Iterator<Item = Text<'_>> {
    let refs = doc.get("refs").and_then(Value::as_object);
    refs.into_iter()
        .flatten()
        .filter(|(name, _)| name.len() <= REF_NAME)
        .map(|(name, text)| (format!("/refs/{name}"), text, REF))
}
