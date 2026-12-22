//! What the owner does with an ask that has ended (ADR-0012): reopen it, or delete it before its time.
//!
//! Both name the end the owner saw, its `settledAt` or `withdrawnAt`. An ask that was reopened or settled
//! once more since, in another browser say, isn't the one an old page shows: a click there must neither
//! undo the newer answer nor delete it.

use std::collections::HashMap;

use axum::body::Bytes;
use axum::extract::{Extension, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use serde::Deserialize;
use serde_json::json;

use super::{from_json, json_response, Refused, Shared};
use crate::model::OwnerAuth;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ReopenBody {
    ended_at: String,
}

pub(super) async fn reopen(
    State(Shared { board, .. }): State<Shared>,
    Extension(_): Extension<OwnerAuth>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, Refused> {
    let body: ReopenBody = from_json(&headers, &body)?;
    board
        .call(move |store| store.reopen_seen(&id, &body.ended_at))
        .await??;
    Ok(StatusCode::NO_CONTENT)
}

/// The asks to delete, each with the end the owner saw: only those are "all" of them.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteBody {
    asks: HashMap<String, String>,
}

/// Deletes those that still are what the owner saw, and names the rest. One that is gone already is no
/// failure: that is what the owner wanted.
pub(super) async fn delete(
    State(Shared { board, .. }): State<Shared>,
    Extension(_): Extension<OwnerAuth>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, Refused> {
    let body: DeleteBody = from_json(&headers, &body)?;
    let mut kept = board
        .call(move |store| store.delete_seen(&body.asks))
        .await??;
    kept.sort();
    Ok(json_response(&json!({ "kept": kept })))
}
