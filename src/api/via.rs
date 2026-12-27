//! How a write came (ADR-0020). Any caller can send what the page sends: this is a trace, and no
//! proof. One thing goes by it: an answer without the page's sign changes no templates (ADR-0017).

use axum::http::{header, HeaderMap};

use crate::browser::Browser;
use crate::model::Via;

/// Every call of the page has it, by `request` in src/page/base.js.
const PAGE_SIGN: &str = "keelboard-page";

/// `None` where a browser sent it and our page of this build didn't: one of an older build, still open after an
/// upgrade. Every browser names the `Origin` of a write.
pub(super) fn via(headers: &HeaderMap) -> Option<Via> {
    if headers.contains_key(PAGE_SIGN) {
        let user_agent = headers.get(header::USER_AGENT);
        let user_agent = user_agent.and_then(|name| name.to_str().ok());
        let browser = user_agent.and_then(Browser::named_in);
        return Some(Via::Page { browser });
    }
    (!headers.contains_key(header::ORIGIN)).then_some(Via::Direct)
}
