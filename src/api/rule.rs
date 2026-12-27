//! `rule`: what the owner wants to be asked about in a project (ADR-0028). An agent reads it here and can propose
//! another one. The owner accepts it by answering its ask, and no call here can.

use axum::extract::{Extension, State};
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use serde::Deserialize;
use serde_json::json;

use super::agent::{pushed_reply, unknown_call, Call};
use super::{json_response, Refused, Shared};
use crate::asker::Asker;
use crate::store::Store;

/// Behind the check for a role's token.
pub(super) fn routes() -> Router<Shared> {
    let rule = get(read).post(propose).fallback(unknown_call);
    Router::new().route("/agent/rule", rule)
}

async fn read(
    State(Shared { board, .. }): State<Shared>,
    Extension(Asker { role, .. }): Extension<Asker>,
) -> Result<Response, Refused> {
    let rule = move |store: &mut Store| store.rule(&role);
    let rule = board.call(rule).await??;
    Ok(json_response(&json!({ "rule": rule })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleBody {
    /// Empty for no rule.
    rule: String,
}

async fn propose(
    State(Shared { board, api, .. }): State<Shared>,
    Call(by, body): Call<RuleBody>,
) -> Result<Response, Refused> {
    let propose = move |store: &mut Store| {
        let proposed = store.propose_rule(&by, &body.rule, api.language)?;
        let Some(ask) = proposed else {
            return Ok(json!({ "state": "in use" }));
        };
        let mut ask = pushed_reply(store, &by, ask, false)?;
        let mut reply = json!({ "state": "proposed", "ask": ask["id"].take() });
        for field in ["address", "ownSession", "staysWith", "replaced"] {
            if let Some(told) = ask.get_mut(field) {
                reply[field] = told.take();
            }
        }
        crate::Result::Ok(reply)
    };
    Ok(json_response(&board.call(propose).await??))
}
