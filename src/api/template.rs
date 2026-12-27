//! The agents' sixth call (ADR-0017): the set of templates of their project, which they read, and to which they
//! propose changes. The owner accepts one by answering its ask, and no call here can.

use axum::extract::{Extension, RawQuery, Request, State};
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::agent::{bad_query, pushed_reply, unknown_call, Call};
use super::upload::{self, Announced, Brings};
use super::{json_response, number, Refused, Shared};
use crate::asker::Asker;
use crate::model::{is_name_byte, TemplateFile, TemplateInfo};
use crate::store::proposals::{NewTemplate, Proposed};
use crate::store::Store;
use crate::templates::file::MAX_TEMPLATE_BYTES;

/// Room for a template of [`MAX_TEMPLATE_BYTES`] in JSON, so that the store judges its size.
pub(super) const MAX_SAVE_BYTES: usize = 4 * MAX_TEMPLATE_BYTES;

/// Behind the check for a role's token.
pub(super) fn routes() -> Router<Shared> {
    Router::new().route(
        "/agent/template/remove",
        post(remove).fallback(unknown_call),
    )
}

/// By themselves, because a file is larger than any other call: see [`super::Needs::RoleTokenBefore`].
pub(super) fn file_routes() -> Router<Shared> {
    Router::new().route(
        "/agent/template",
        get(read).post(save).fallback(unknown_call),
    )
}

/// The project's templates with what they are for; with `?name=<name>`, the file of one, and with `&version=<n>` after that
/// an older one.
async fn read(
    State(Shared { board, .. }): State<Shared>,
    Extension(Asker { role, .. }): Extension<Asker>,
    RawQuery(query): RawQuery,
) -> Result<Response, Refused> {
    let wanted = match query.as_deref().filter(|q| !q.is_empty()) {
        None => None,
        Some(q) => Some(wanted(q).ok_or_else(|| {
            bad_query("the parameters are name=<the name of a template>, and after it &version=<n>")
        })?),
    };
    let read = move |store: &mut Store| match &wanted {
        Some((name, version)) => store
            .template(&role, name, *version)
            .map(|file| whole(&file)),
        None => {
            let templates = store.templates(&role)?;
            Ok(json!({ "templates": templates.iter().map(listed).collect::<Value>() }))
        }
    };
    Ok(json_response(&board.call(read).await??))
}

fn wanted(query: &str) -> Option<(String, Option<i64>)> {
    let query = query.strip_prefix("name=")?;
    let (name, version) = match query.split_once("&version=") {
        Some((name, version)) => (name, Some(number(version)?)),
        None => (query, None),
    };
    let is_name = !name.is_empty() && name.bytes().all(is_name_byte);
    is_name.then(|| (name.to_owned(), version))
}

fn whole(
    TemplateFile {
        name,
        version,
        html,
    }: &TemplateFile,
) -> Value {
    json!({ "name": name, "version": version, "html": html })
}

/// What another session needs to use it. Something that is left out is announced.
fn listed(template: &TemplateInfo) -> Value {
    let TemplateInfo {
        name,
        version,
        about,
        example,
        example_bytes,
        interface,
    } = template;
    let mut entry =
        json!({ "name": name, "version": version, "about": about, "interface": interface });
    if *version == 0 {
        entry["ours"] = true.into();
    }
    match example {
        Some(example) => entry["example"] = example.clone(),
        None => entry["exampleBytes"] = (*example_bytes).into(),
    }
    entry
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SaveBody {
    name: String,
    html: String,
    /// The one that is there, to propose this in its place.
    version: Option<i64>,
    /// What the owner sees it with.
    ask: Option<Map<String, Value>>,
    /// The files that the ask names.
    #[serde(default)]
    uploads: Vec<Announced>,
}

impl Brings for SaveBody {
    const MAX_LINE: usize = MAX_SAVE_BYTES;

    fn uploads(&self) -> &[Announced] {
        &self.uploads
    }
}

async fn save(State(shared): State<Shared>, request: Request) -> Result<Response, Refused> {
    let (Call(by, body), files) =
        upload::received::<SaveBody>(request, &shared, "a template").await?;
    let language = shared.api.language;
    let save = move |store: &mut Store| {
        let new = NewTemplate {
            name: &body.name,
            html: &body.html,
            if_version: body.version,
            example: body.ask.as_ref(),
            uploads: &files.uploads,
        };
        let proposed = store.propose_template(&by, new, language)?;
        proposed_reply(store, &by, &body.name, proposed, "in use")
    };
    Ok(json_response(&shared.board.call(save).await??))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveBody {
    name: String,
    version: i64,
}

async fn remove(
    State(Shared { board, api, .. }): State<Shared>,
    Call(by, body): Call<RemoveBody>,
) -> Result<Response, Refused> {
    let remove = move |store: &mut Store| {
        let RemoveBody { name, version } = &body;
        let proposed = store.propose_removal(&by, name, *version, api.language)?;
        proposed_reply(store, &by, name, proposed, "removed")
    };
    Ok(json_response(&board.call(remove).await??))
}

/// The ask that the owner has to answer first, as a push tells of it; or `done`, if there is nothing to ask.
fn proposed_reply(
    store: &Store,
    by: &Asker,
    name: &str,
    Proposed { version, ask }: Proposed,
    done: &str,
) -> crate::Result<Value> {
    let mut reply = json!({ "name": name, "version": version, "state": done });
    if let Some(ask) = ask {
        reply["state"] = "proposed".into();
        let mut ask = pushed_reply(store, by, ask, false)?;
        reply["ask"] = ask["id"].take();
        for field in [
            "address",
            "ownSession",
            "staysWith",
            "dataLacks",
            "replaced",
        ] {
            if let Some(told) = ask.get_mut(field) {
                reply[field] = told.take();
            }
        }
    }
    Ok(reply)
}
