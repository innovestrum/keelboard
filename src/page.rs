//! The default page (ADR-0009): one document, its scripts and one stylesheet, built into the binary.
//!
//! Whatever an ask says is text to the page's script. The policy here is the second barrier, for
//! the day that script gets it wrong: no inline script, no HTML from a string, nothing from another
//! address, no frame around the page. Nor a picture, a clip or a sound: what an ask shows is drawn in a frame of
//! its own, from an address of the board (`api::frame`), where `src/page/frame.js` stands before a template.

use axum::body::Bytes;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, MethodRouter};
use axum::Router;
use serde_json::{Map, Value};

use crate::language::Language;

const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; \
    connect-src 'self'; frame-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'; \
    require-trusted-types-for 'script'; trusted-types 'none'";

/// In the order in which `index.html` loads them.
const SCRIPTS: [(&str, &str); 26] = [
    ("/say.js", include_str!("page/say.js")),
    ("/base.js", include_str!("page/base.js")),
    ("/qr.js", include_str!("page/qr.js")),
    ("/door.js", include_str!("page/door.js")),
    ("/notices.js", include_str!("page/notices.js")),
    ("/drawn.js", include_str!("page/drawn.js")),
    ("/texts.js", include_str!("page/texts.js")),
    ("/made.js", include_str!("page/made.js")),
    ("/press.js", include_str!("page/press.js")),
    ("/right.js", include_str!("page/right.js")),
    ("/place.js", include_str!("page/place.js")),
    ("/stage.js", include_str!("page/stage.js")),
    ("/session.js", include_str!("page/session.js")),
    ("/card.js", include_str!("page/card.js")),
    ("/projects.js", include_str!("page/projects.js")),
    ("/roles.js", include_str!("page/roles.js")),
    ("/switcher.js", include_str!("page/switcher.js")),
    ("/home.js", include_str!("page/home.js")),
    ("/waits.js", include_str!("page/waits.js")),
    ("/lower.js", include_str!("page/lower.js")),
    ("/question.js", include_str!("page/question.js")),
    ("/calm.js", include_str!("page/calm.js")),
    ("/archive.js", include_str!("page/archive.js")),
    ("/sending.js", include_str!("page/sending.js")),
    ("/keys.js", include_str!("page/keys.js")),
    ("/board.js", include_str!("page/board.js")),
];

/// The language and the door go into the page before it is served, so the sign-in form has the one, no form
/// comes up at home, and nothing is drawn twice.
pub(crate) fn routes(language: Language, is_home: bool) -> Router {
    let words = language.words();
    let html = worded(include_str!("page/index.html"), language, &words);
    let spoken = format!(
        "\"use strict\";\n\nconst LANGUAGE = \"{}\";\nconst AT_HOME = {is_home};\nconst WORDS = {};\nconst {{ t, tParts }} = speaker(LANGUAGE, WORDS);\n",
        language.code(),
        Value::from(words)
    );
    let page = match is_home {
        true => Router::new().route("/open", get(open)),
        false => Router::new(),
    };
    let page = page
        .route("/", file("text/html", html))
        .route("/words.js", file("text/javascript", spoken))
        .route(
            "/board.css",
            file("text/css", include_str!("page/board.css")),
        );
    SCRIPTS.into_iter().fold(page, |page, (path, script)| {
        page.route(path, file("text/javascript", script))
    })
}

/// For a link that only `localhost` may be in, as in the desktop app (ADR-0030). To a browser that is another place
/// than 127.0.0.1, with settings of its own, so it goes on to there. The ask behind the `#` goes along by itself.
async fn open(headers: HeaderMap) -> impl IntoResponse {
    let host = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok());
    let port = host.and_then(|host| host.rsplit_once(':')?.1.parse::<u16>().ok());
    let port = port.map_or_else(String::new, |port| format!(":{port}"));
    let headers = [
        (header::LOCATION, format!("http://127.0.0.1{port}/")),
        (header::CACHE_CONTROL, "no-store".to_owned()),
    ];
    (StatusCode::FOUND, headers)
}

/// Each `{{name}}` in the page becomes its words. What stands in backticks there is a command.
fn worded(html: &str, language: Language, words: &Map<String, Value>) -> String {
    let mut parts = html.split("{{");
    let mut page = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (name, rest) = part.split_once("}}").expect("a gap in the page is closed");
        match name {
            "language" => page += language.code(),
            _ => page += &in_html(words[name].as_str().expect("it has no plural")),
        }
        page += rest;
    }
    page
}

fn in_html(text: &str) -> String {
    let text = text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;");
    let parts = text.split('`').enumerate();
    let parts = parts.map(|(at, part)| match at % 2 {
        0 => part.to_owned(),
        _ => format!("<code>{part}</code>"),
    });
    parts.collect()
}

fn file(essence: &'static str, body: impl Into<Bytes>) -> MethodRouter {
    let body: Bytes = body.into();
    let content_type = format!("{essence}; charset=utf-8");
    get(move || async move {
        let headers = [
            (header::CONTENT_TYPE, content_type),
            (header::CONTENT_SECURITY_POLICY, POLICY.to_owned()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_owned()),
            (header::REFERRER_POLICY, "no-referrer".to_owned()),
            // An upgraded board must not run with the page of the build before it.
            (header::CACHE_CONTROL, "no-cache".to_owned()),
        ];
        (headers, body.clone()).into_response()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{MAX_ANSWER_DATA_BYTES, MAX_WORDS_CHARS};

    #[test]
    fn the_page_knows_the_limits_of_an_answer() {
        let script = include_str!("page/made.js").replace('_', "");
        let limits =
            format!("MOST = {{ words: {MAX_WORDS_CHARS}, data: {MAX_ANSWER_DATA_BYTES} }}");
        assert!(script.contains(&limits), "{limits}");
    }

    #[test]
    fn the_page_is_whole_in_each_language() {
        for language in Language::ALL {
            let html = include_str!("page/index.html");
            let page = worded(html, language, &language.words());
            assert!(!page.contains("{{"), "{}", language.code());
            assert!(page.contains(&format!("<html lang=\"{}\">", language.code())));
        }
        assert_eq!(
            in_html("a `b < c` & \"d\""),
            "a <code>b &lt; c</code> &amp; &quot;d&quot;"
        );
    }

    /// Texts in quotes that look like the name of words, such as "list.empty".
    fn names_in<'a>(script: &'a str, words: &Map<String, Value>) -> Vec<&'a str> {
        let groups: Vec<_> = words
            .keys()
            .filter_map(|name| name.split_once('.'))
            .collect();
        let is_name = |text: &&str| {
            let of_name = |c: char| c.is_ascii_alphabetic() || c == '.';
            let group = text.split_once('.').map(|(group, _)| group);
            text.chars().all(of_name) && groups.iter().any(|(known, _)| Some(*known) == group)
        };
        script.split('"').filter(is_name).collect()
    }

    /// At a name without words the page would stop, and only where the owner meets it.
    #[test]
    fn the_scripts_ask_only_for_words_that_are_there() {
        let page = Language::default().words();
        let frame = Language::default().words_in_frame();
        let in_frame = [
            ("/frame.js", include_str!("page/frame.js")),
            ("/parts.js", include_str!("page/parts.js")),
        ];
        let scripts = SCRIPTS.map(|script| (script, &page));
        let scripts = scripts
            .into_iter()
            .chain(in_frame.map(|script| (script, &frame)));
        let mut asked = 0;
        for ((file, script), words) in scripts {
            for name in names_in(script, &page) {
                assert!(words.contains_key(name), "{file}: {name}");
                asked += 1;
            }
        }
        assert!(asked > 200, "only {asked}");
        // Those that the scripts put together from two parts.
        let of = |group: &str, ends: &[&str]| -> Vec<String> {
            ends.iter().map(|end| format!("{group}{end}")).collect()
        };
        let causes = ["missing", "notWritable", "full", "stuck", "failed"];
        let next = causes.map(|cause| format!("{cause}.next"));
        let together = [
            of("backups.", &causes),
            of("backups.", &next.each_ref().map(String::as_str)),
            of("backups.own.", &["notWritable", "notWritable.next"]),
            of("backups.own.", &["full", "full.next"]),
            of("extra.other", &["", "None", "Gone", "GoneNone"]),
            of("heard.before.", &["yes", "no", "unknown"]),
            of("heard.after.", &["yes", "no", "unknown"]),
            of("keys.", &["step", "flip", "side", "zoom"]),
            of("signIn.", &["wayland", "x11", "windows"]),
            of("stage.template", &["Not", "Lost"]),
            of("stage.files", &["Not", "Lost"]),
        ];
        for name in together.iter().flatten() {
            assert!(page.contains_key(name), "{name}");
        }
    }

    /// Else it would stay English on a page in another language.
    #[test]
    fn no_text_of_the_page_stands_outside_the_files_of_words() {
        let sources = SCRIPTS.into_iter().chain([
            ("index.html", include_str!("page/index.html")),
            ("frame.js", include_str!("page/frame.js")),
            ("parts.js", include_str!("page/parts.js")),
            ("compare.html", include_str!("templates/compare.html")),
            ("gallery.html", include_str!("templates/gallery.html")),
            ("table.html", include_str!("templates/table.html")),
        ]);
        // A template's title is for agents.
        let is_code = |line: &&str| {
            !["//", "*", "/*", "<title>"]
                .iter()
                .any(|c| line.trim().starts_with(c))
        };
        let sources: Vec<_> = sources
            .map(|(file, text)| (file, text.lines().filter(is_code).collect::<String>()))
            .collect();
        let words = Value::from(Language::English.words()).to_string();
        let texts = words.split(['"', '{', '}']).map(str::trim);
        let sentences: Vec<_> = texts.filter(|t| t.len() > 8 && t.contains(' ')).collect();
        assert!(sentences.len() > 200, "only {}", sentences.len());
        for (file, text) in &sources {
            for sentence in &sentences {
                assert!(!text.contains(sentence), "{file}: {sentence}");
            }
        }
    }
}
