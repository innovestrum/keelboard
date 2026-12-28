//! `GET /waiting` (ADR-0030): what waits for the owner, for a place with little room, such as the pane beside the chat
//! that the plugin draws. It is a part of what `GET /board` gives, behind the same check.
//!
//! With `?since=<version>` it is held until there is something else to show. The version is made of what is shown, so
//! that a change of anything else ends no wait, and a board that has restarted needs to remember nothing.

use std::collections::HashMap;

use axum::extract::{RawQuery, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::time::Instant;

use super::{json_response, origin, project, Refused, Shared};
use crate::asker::Whose;
use crate::hook;
use crate::model::{project_in, Versioned};
use crate::store::Store;

/// The caller may say its session, as an agent does (`Keelboard-From`). Then the asks of that one have their question.
pub(super) async fn read(
    State(Shared { board, api, .. }): State<Shared>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Result<Response, Refused> {
    let known = since(query.as_deref())?;
    let session = origin(&headers)?.session;
    let until = Instant::now() + api.poll_wait;
    loop {
        let (own, session) = (project::own(&api), session.clone());
        let look = move |store: &mut Store| waiting(store, &own, session.as_deref());
        let (cursor, projects) = board.call(look).await??;
        let mut shown = json!({ "language": api.language.code(), "projects": projects });
        let version = version_of(&shown);
        let left = until.saturating_duration_since(Instant::now());
        if known != Some(&version) || !board.moved_from(cursor, left).await {
            // The key may have ended during the wait.
            api.door.owner(&headers).await?;
            shown["version"] = version.into();
            return Ok(json_response(&shown));
        }
    }
}

/// Strict, as with the board: a misspelt one would turn a poll into a busy loop.
fn since(query: Option<&str>) -> Result<Option<&str>, Refused> {
    let Some(query) = query.filter(|query| !query.is_empty()) else {
        return Ok(None);
    };
    let version = query.strip_prefix("since=");
    let version = version.filter(|v| v.len() == 16 && v.bytes().all(|b| b.is_ascii_hexdigit()));
    version.map(Some).ok_or_else(|| {
        Refused::new(
            StatusCode::BAD_REQUEST,
            "bad_cursor",
            "the only parameter is since=<version>, a version this board gave",
        )
    })
}

fn version_of(shown: &Value) -> String {
    let hash = Sha256::digest(shown.to_string());
    hash[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// The projects with an ask that waits, in the order of the page, each with the longest waiting first, and the page's
/// cursor that this stands at.
fn waiting(
    store: &Store,
    own: &project::Own,
    session: Option<&str>,
) -> crate::Result<(i64, Vec<Value>)> {
    let mut asks: HashMap<String, Vec<Value>> = HashMap::new();
    for ask in store.list(None, Some("open"))? {
        // Read in the same store call, so it is there.
        let Some(whose) = store.whose(&ask.id)? else {
            continue;
        };
        if is_answered(store, &ask)? {
            continue;
        }
        let key = project_in(&ask.id).unwrap_or(&own.key).to_owned();
        let mut shown = json!({ "id": ask.id, "title": ask.doc["title"] });
        if let Some(who) = who(&whose, &key) {
            shown["who"] = who.into();
        }
        if session.is_some() && whose.session.as_deref() == session {
            shown["question"] = ask.doc["question"].clone();
            // In the chat of the session that it was taken from, not here.
            let asked_in = ask.doc["refs"]["session"].as_str();
            let is_here = asked_in.is_none_or(|asked_in| Some(asked_in) == session);
            if let Some(place) = place_in_chat(&ask).filter(|_| is_here) {
                shown["asked"] = json!({ "in": place, "at": ask.doc["createdAt"] });
            }
        }
        asks.entry(key).or_default().push(shown);
    }
    let known = project::shown(store, own)?;
    let name_of = |key: &str| known[key]["name"].as_str();
    let mut projects: Vec<_> = asks.into_iter().collect();
    // One without a place comes last, as on the page.
    projects.sort_by_key(|(key, _)| (known[key]["seen"].as_i64().unwrap_or(i64::MAX), key.clone()));
    let projects = projects.into_iter().map(|(key, asks)| {
        let name = name_of(&key).unwrap_or(&key);
        let of_all = known.as_object().into_iter().flatten();
        let twins = of_all.filter(|(_, about)| about["name"] == name).count();
        let name = match twins > 1 {
            true => format!("{name} ({key})"),
            false => name.to_owned(),
        };
        json!({ "name": name, "asks": asks })
    });
    Ok((store.page_cursor()?, projects.collect()))
}

/// Where in the chat a question stands that a hook of the plugin has put up. One that the agent has pushed stands
/// nowhere but where the agent names it.
fn place_in_chat(ask: &Versioned) -> Option<&'static str> {
    let id = ask.id.rsplit(':').next()?;
    id.starts_with(hook::PREFIX)
        .then(|| match ask.doc["refs"]["call"].is_string() {
            true => "dialog",
            false => "message",
        })
}

/// Also one that the owner has put off: it doesn't wait until they come back to it.
fn is_answered(store: &Store, ask: &Versioned) -> crate::Result<bool> {
    let answer = store.answer(&ask.id)?;
    let answer = answer.filter(|answer| answer.doc.get("for") == ask.doc.get("createdAt"));
    Ok(answer.is_some_and(|answer| answer.doc.get("reopened").is_none()))
}

/// As the agent has said it. A role that is only named after the project says nothing beside its name.
fn who(whose: &Whose, project: &str) -> Option<String> {
    let role = whose.role.as_str();
    let is_plain = whose.no_role || role == project;
    whose
        .name
        .clone()
        .or_else(|| (!is_plain).then(|| role.to_owned()))
}
