//! The default page (ADR-0009): one document, its scripts and one stylesheet, built into the binary.
//!
//! Whatever an ask says is text to the page's script. The policy here is the second barrier, for
//! the day that script gets it wrong: no inline script, no HTML from a string, nothing from another
//! address, no frame around the page. Nor a picture, a clip or a sound: what an ask shows is drawn in a frame of
//! its own, from an address of the board (`api::frame`), where `src/page/frame.js` stands before a template.

use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::{get, MethodRouter};
use axum::Router;

const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; \
    connect-src 'self'; frame-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'; \
    require-trusted-types-for 'script'; trusted-types 'none'";

/// In the order in which `index.html` loads them.
const SCRIPTS: [(&str, &str); 15] = [
    ("/base.js", include_str!("page/base.js")),
    ("/qr.js", include_str!("page/qr.js")),
    ("/door.js", include_str!("page/door.js")),
    ("/notices.js", include_str!("page/notices.js")),
    ("/texts.js", include_str!("page/texts.js")),
    ("/made.js", include_str!("page/made.js")),
    ("/press.js", include_str!("page/press.js")),
    ("/stage.js", include_str!("page/stage.js")),
    ("/card.js", include_str!("page/card.js")),
    ("/roles.js", include_str!("page/roles.js")),
    ("/question.js", include_str!("page/question.js")),
    ("/archive.js", include_str!("page/archive.js")),
    ("/sending.js", include_str!("page/sending.js")),
    ("/keys.js", include_str!("page/keys.js")),
    ("/board.js", include_str!("page/board.js")),
];

pub(crate) fn routes() -> Router {
    let page = Router::new()
        .route("/", file("text/html", include_str!("page/index.html")))
        .route(
            "/board.css",
            file("text/css", include_str!("page/board.css")),
        );
    SCRIPTS.into_iter().fold(page, |page, (path, script)| {
        page.route(path, file("text/javascript", script))
    })
}

fn file(essence: &'static str, body: &'static str) -> MethodRouter {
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
        (headers, body).into_response()
    })
}

#[cfg(test)]
mod tests {
    use crate::store::{MAX_ANSWER_DATA_BYTES, MAX_WORDS_CHARS};

    #[test]
    fn the_page_knows_the_limits_of_an_answer() {
        let script = include_str!("page/made.js").replace('_', "");
        let limits =
            format!("MOST = {{ words: {MAX_WORDS_CHARS}, data: {MAX_ANSWER_DATA_BYTES} }}");
        assert!(script.contains(&limits), "{limits}");
    }
}
