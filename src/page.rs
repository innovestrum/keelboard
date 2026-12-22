//! The default page (ADR-0009): one document, two scripts and one stylesheet, built into the binary.
//!
//! Whatever an ask says is text to the page's script. The policy here is the second barrier, for
//! the day that script gets it wrong: no inline script, no HTML from a string, nothing from another
//! address, no frame around the page.

use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::{get, MethodRouter};
use axum::Router;

const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; \
    media-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; \
    frame-ancestors 'none'; require-trusted-types-for 'script'; trusted-types 'none'";

pub(crate) fn routes() -> Router {
    Router::new()
        .route("/", file("text/html", include_str!("page/index.html")))
        .route(
            "/board.js",
            file("text/javascript", include_str!("page/board.js")),
        )
        .route(
            "/qr.js",
            file("text/javascript", include_str!("page/qr.js")),
        )
        .route(
            "/board.css",
            file("text/css", include_str!("page/board.css")),
        )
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
