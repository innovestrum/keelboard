#![allow(dead_code)] // compiled into each test file that names it, and none of them needs all of it

use keelboard::store::proposals::{NewTemplate, Proposed};
use keelboard::{AnswerIn, Language, Role, Store, Templates, Via};
use serde_json::Value;

/// keelboard's own templates and one more, of which only the example of its `data` matters.
pub fn one_template(name: &str, example: &Value) -> Templates {
    let html = format!(r#"<script type="application/json" id="example">{example}</script>"#);
    Templates::default().with(name, &html).unwrap()
}

/// The whole file of a template, as an agent writes it.
pub fn template_file(title: &str, example: &Value) -> String {
    format!(
        "<title>{title}</title>\n<script type=\"application/json\" id=\"example\">{example}</script>\n<p>{title}</p>\n"
    )
}

pub fn propose(
    s: &mut Store,
    by: &Role,
    name: &str,
    html: &str,
    if_version: Option<i64>,
) -> keelboard::Result<Proposed> {
    let new = NewTemplate {
        name,
        html,
        if_version,
        ..NewTemplate::default()
    };
    s.propose_template(by, new, Language::English)
}

/// What the owner's page sends for the ask `id`, whatever it is about.
pub fn from_page(s: &Store, id: &str, choice: &str) -> AnswerIn {
    let ask = s.ask(id).unwrap().unwrap();
    AnswerIn {
        choice: Some(choice.into()),
        for_created_at: ask.doc["createdAt"].as_str().unwrap().into(),
        ask_version: ask.version,
        via: Some(Via::Page { browser: None }),
        ..AnswerIn::default()
    }
}

/// The owner says yes to `proposed`, and its ask leaves the board. Returns the version it was about.
pub fn accept(s: &mut Store, by: &Role, proposed: Proposed) -> i64 {
    if let Some(pushed) = proposed.ask {
        let id = pushed.ask.id;
        let answer = s.answer_ask(&id, from_page(s, &id, "a")).unwrap();
        s.settle(by, &id, Some(answer.version), None).unwrap();
        s.delete_now(&id).unwrap();
    }
    proposed.version
}

/// Brings the template into the set of `by`'s project, as if the owner were always at hand.
pub fn save_template(
    s: &mut Store,
    by: &Role,
    name: &str,
    html: &str,
    if_version: Option<i64>,
) -> keelboard::Result<i64> {
    let proposed = propose(s, by, name, html, if_version)?;
    Ok(accept(s, by, proposed))
}

/// The same for taking it out.
pub fn remove_template(
    s: &mut Store,
    by: &Role,
    name: &str,
    version: i64,
) -> keelboard::Result<()> {
    let proposed = s.propose_removal(by, name, version, Language::English)?;
    accept(s, by, proposed);
    Ok(())
}
