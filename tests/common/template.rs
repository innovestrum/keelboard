use keelboard::Templates;
use serde_json::Value;

/// keelboard's own templates and one more, of which only the example of its `data` matters.
pub fn one_template(name: &str, example: &Value) -> Templates {
    let html = format!(r#"<script type="application/json" id="example">{example}</script>"#);
    Templates::default().with(name, &html).unwrap()
}
