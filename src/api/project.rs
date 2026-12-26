//! The projects of the board (ADR-0025): what the page gets of them, and the call by which one says its name.

use axum::extract::State;
use axum::response::Response;
use axum::routing::post;
use axum::Router;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::agent::{unknown_call, Call};
use super::{json_response, Api, Refused, Shared};
use crate::config::parse_ref_links;
use crate::error::Error;
use crate::model::ProjectKey;
use crate::store::Store;

/// The project that the board has been for from the start, with what its settings say of it.
pub(super) struct Own {
    /// Empty without a name.
    pub key: String,
    about: Value,
}

pub(super) fn own(api: &Api) -> Own {
    let key = api.own_project();
    Own {
        key: key.as_ref().map_or("", ProjectKey::as_str).into(),
        about: json!({ "name": api.project_name, "refLinks": api.ref_links }),
    }
}

/// By key. A project that has never said its name goes by its key.
pub(super) fn shown(store: &Store, own: &Own) -> crate::Result<Value> {
    let mut projects = Map::from_iter([(own.key.clone(), own.about.clone())]);
    for project in store.projects()? {
        let named = json!({ "name": project.name, "refLinks": project.ref_links });
        let about = projects.entry(project.key.to_string()).or_insert(named);
        about["seen"] = project.seen.into();
        about["letters"] = project.letters.into();
    }
    Ok(projects.into())
}

/// Behind the check for a role's token.
pub(super) fn routes() -> Router<Shared> {
    Router::new().route("/agent/project", post(name).fallback(unknown_call))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct NameBody {
    name: String,
    /// As `KEELBOARD_REF_LINKS` has them.
    #[serde(default)]
    ref_links: String,
}

async fn name(
    State(Shared { board, .. }): State<Shared>,
    Call(by, body): Call<NameBody>,
) -> Result<Response, Refused> {
    let links = parse_ref_links(&body.ref_links).map_err(|e| Error::Invalid(e.to_string()))?;
    let name = body.name.clone();
    let named = move |store: &mut Store| store.name_project(&by.role, &name, &links);
    board.call(named).await??;
    Ok(json_response(&json!({ "name": body.name.trim() })))
}
