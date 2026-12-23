#![allow(dead_code)] // compiled into each test file that names it, and none of them needs all of it

use keelboard::Templates;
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
