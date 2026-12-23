//! The agents' sixth call (ADR-0017): the templates of the board, which every role reads, saves and removes alike.

use axum::extract::{RawQuery, State};
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use serde::Deserialize;
use serde_json::{json, Value};

use super::agent::{bad_query, unknown_call, Call};
use super::{json_response, number, Refused, Shared};
use crate::model::{is_name_byte, TemplateFile, TemplateInfo};
use crate::store::Store;
use crate::templates::file::MAX_TEMPLATE_BYTES;

/// Room for a template of [`MAX_TEMPLATE_BYTES`] in JSON, so that the store judges its size.
pub(super) const MAX_SAVE_BYTES: usize = 4 * MAX_TEMPLATE_BYTES;
/// A list has all templates, and an agent pays for every word of it.
const MAX_ABOUT_CHARS: usize = 300;
const MAX_EXAMPLE_BYTES: usize = 2 * 1024;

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

/// All templates with what they are for; with `?name=<name>`, the file of one, and with `&version=<n>` after that
/// an older one.
async fn read(
    State(Shared { board, .. }): State<Shared>,
    RawQuery(query): RawQuery,
) -> Result<Response, Refused> {
    let wanted = match query.as_deref().filter(|q| !q.is_empty()) {
        None => None,
        Some(q) => Some(wanted(q).ok_or_else(|| {
            bad_query("the parameters are name=<the name of a template>, and after it &version=<n>")
        })?),
    };
    let read = move |store: &mut Store| match &wanted {
        Some((name, version)) => store.template(name, *version).map(|file| whole(&file)),
        None => {
            let templates = store.templates()?;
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
        interface,
    } = template;
    let mut about = about.clone();
    if let Some((end, _)) = about.char_indices().nth(MAX_ABOUT_CHARS) {
        about.truncate(end);
        about.push('…');
    }
    let mut entry =
        json!({ "name": name, "version": version, "about": about, "interface": interface });
    if *version == 0 {
        entry["ours"] = true.into();
    }
    match example.to_string().len() {
        size if size > MAX_EXAMPLE_BYTES => entry["exampleBytes"] = size.into(),
        _ => entry["example"] = example.clone(),
    }
    entry
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SaveBody {
    name: String,
    html: String,
    /// The one that is there, to replace it.
    version: Option<i64>,
}

async fn save(
    State(Shared { board, .. }): State<Shared>,
    Call(role, body): Call<SaveBody>,
) -> Result<Response, Refused> {
    let save = move |store: &mut Store| {
        let SaveBody {
            name,
            html,
            version,
        } = &body;
        let version = store.save_template(&role, name, html, *version)?;
        Ok(json!({ "name": name, "version": version }))
    };
    Ok(json_response(&board.call(save).await??))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveBody {
    name: String,
    version: i64,
}

async fn remove(
    State(Shared { board, .. }): State<Shared>,
    Call(role, body): Call<RemoveBody>,
) -> Result<Response, Refused> {
    let remove = move |store: &mut Store| {
        let RemoveBody { name, version } = &body;
        store.remove_template(&role, name, *version)?;
        Ok(json!({ "name": name, "version": version, "state": "removed" }))
    };
    Ok(json_response(&board.call(remove).await??))
}
