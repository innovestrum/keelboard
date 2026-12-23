//! All that the owner has prepared, in one call: one write, so an agent that waits is woken once and finds
//! everything there.

use std::collections::BTreeMap;

use axum::body::Bytes;
use axum::extract::{Extension, State};
use axum::http::HeaderMap;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::{from_json, json_response, without_data, AnswerBody, Refused, Shared};
use crate::model::OwnerAuth;

/// By the id of its ask, so none gets two.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AnswersBody {
    answers: BTreeMap<String, AnswerBody>,
}

/// Each answer is saved or refused by itself. Any other reply than `200` means that none was saved.
pub(super) async fn answer_all(
    State(Shared { board, .. }): State<Shared>,
    Extension(auth): Extension<OwnerAuth>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, Refused> {
    let body: AnswersBody = from_json(&headers, &body)?;
    let (mut saved, mut refused) = (Map::new(), Map::new());
    let mut given = Vec::new();
    for (id, answer) in body.answers {
        match answer.given(auth) {
            Ok(answer) => given.push((id, answer)),
            Err(why) => drop(refused.insert(id, why.body())),
        }
    }
    let outcomes = board
        .call(move |store| store.answer_all(given.clone()))
        .await??;
    for (id, outcome) in outcomes {
        match outcome {
            Ok(answer) => saved.insert(id, Value::Object(without_data(answer.doc))),
            Err(why) => refused.insert(id, Refused::from(why).body()),
        };
    }
    Ok(json_response(
        &json!({ "saved": saved, "refused": refused }),
    ))
}
