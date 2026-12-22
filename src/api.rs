//! What the board page calls (ADR-0009): signing in, the asks with their answers, a long-poll for
//! changes, answering and removing.
//!
//! On top of `http`'s Host/Origin guard, which ignores ports, every request here, one for a file included, passes
//! two checks that keep foreign pages out.
//! `Sec-Fetch-Site` stops a page the browser itself calls foreign, another local port included. A
//! write must be `application/json`, which no page of another origin can send without a preflight
//! this server never approves; that holds where the browser sends no `Sec-Fetch-Site`, as over plain
//! HTTP to a name that isn't loopback. Programs outside a browser pass both: telling them from the
//! owner is the [`Door`]'s job.

use std::future::poll_fn;
use std::pin::Pin;
use std::time::Duration;

use axum::body::{Body, Bytes, HttpBody};
use axum::extract::{Extension, Path, RawQuery, Request, State};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::blobs::{is_inline, BlobId};
use crate::config::Config;
use crate::error::Error;
use crate::http::{Board, CallError};
use crate::model::{AnswerIn, OwnerAuth, Versioned};
use crate::store::{Store, MAX_DOC_BYTES};

mod door;
mod sign_in;

pub use door::Door;
use door::Session;

/// How long a poll waits for a change; well under the 60 s after which nginx, for one, cuts a silent request.
const POLL_WAIT: Duration = Duration::from_secs(25);
/// An oversized body is read on and thrown away up to here, so that its client hears the refusal.
const MAX_DISCARDED_BYTES: usize = 16 * MAX_DOC_BYTES;

#[derive(Clone)]
pub struct Api {
    pub project_name: Option<String>,
    /// How long a client may take to send a whole request body.
    pub body_timeout: Duration,
    pub poll_wait: Duration,
    pub door: Door,
}

impl From<&Config> for Api {
    fn from(config: &Config) -> Self {
        Api {
            project_name: config.project_name.clone(),
            body_timeout: config.body_timeout,
            poll_wait: POLL_WAIT,
            door: Door::new(&config.data_dir),
        }
    }
}

#[derive(Clone)]
struct Shared {
    board: Board,
    api: Api,
}

pub(crate) fn routes(board: Board, api: Api) -> Router {
    let shared = Shared { board, api };
    let open = Router::new().route("/sign-in", get(sign_in::has_key).post(sign_in::sign_in));
    let owners = Router::new()
        .route("/board", get(read_board))
        .route("/asks/{id}/answer", post(answer))
        .route("/asks/{id}/remove", post(remove))
        .route("/sign-out", post(sign_in::sign_out));
    let api = shared.api.clone();
    guarded(open.with_state(shared.clone()), Needs::Nothing, &api).merge(guarded(
        owners.with_state(shared),
        Needs::SignIn,
        &api,
    ))
}

/// A refusal as the page gets it: `code` picks what it tells the owner, `message` is for a developer.
#[derive(Debug)]
struct Refused {
    status: StatusCode,
    code: &'static str,
    message: String,
}

impl Refused {
    fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Refused {
            status,
            code,
            message: message.into(),
        }
    }

    fn internal(cause: &dyn std::fmt::Display) -> Self {
        eprintln!("keelboard: api: {cause}");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "the board failed; its log says why",
        )
    }
}

impl IntoResponse for Refused {
    fn into_response(self) -> Response {
        let body = json!({ "code": self.code, "message": self.message });
        (self.status, json_response(&body)).into_response()
    }
}

impl From<Error> for Refused {
    fn from(e: Error) -> Self {
        let (status, code) = match &e {
            e if e.is_busy() => {
                return Self::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "busy",
                    "another program holds the database: not saved, try again",
                )
            }
            // Reworded: a removal gets it too.
            Error::StaleAnswer { id, given, live } => {
                return Self::new(
                    StatusCode::CONFLICT,
                    "stale",
                    format!("{id} now holds the ask created at {live}, not the one from {given}"),
                )
            }
            Error::Invalid(_) => (StatusCode::UNPROCESSABLE_ENTITY, "invalid"),
            Error::TooBig { .. } => (StatusCode::PAYLOAD_TOO_LARGE, "too_big"),
            Error::NeedsPasskey(_) => (StatusCode::FORBIDDEN, "needs_passkey"),
            Error::NotFound(_) => (StatusCode::NOT_FOUND, "not_found"),
            Error::Removed(_) => (StatusCode::GONE, "removed"),
            Error::NotOpen { .. } => (StatusCode::CONFLICT, "closed"),
            Error::DiskFull(_) => (StatusCode::INSUFFICIENT_STORAGE, "disk_full"),
            _ => return Self::internal(&e),
        };
        Self::new(status, code, e.to_string())
    }
}

impl From<CallError> for Refused {
    fn from(e: CallError) -> Self {
        match e {
            CallError::Closed => Self::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "stopping",
                "the board is stopping: not saved, try again",
            ),
            CallError::Task(_) => Self::internal(&e),
        }
    }
}

fn json_response(body: &Value) -> Response {
    let headers = [(header::CONTENT_TYPE, "application/json")];
    (headers, body.to_string()).into_response()
}

/// What a route asks its caller for.
#[derive(Clone, Copy)]
pub(crate) enum Needs {
    /// None: the page isn't signed in yet.
    Nothing,
    SignIn,
    /// The files cookie will do too.
    SignInOrCookie,
}

#[derive(Clone)]
struct Guard {
    api: Api,
    needs: Needs,
}

impl Guard {
    async fn allows(&self, parts: &mut Parts) -> Result<(), Refused> {
        if !is_same_origin(&parts.headers) {
            return Err(Refused::new(
                StatusCode::FORBIDDEN,
                "foreign",
                "only the board's own page may call this",
            ));
        }
        match self.needs {
            Needs::Nothing => {}
            Needs::SignInOrCookie => self.api.door.files(&parts.headers).await?,
            Needs::SignIn => {
                let auth = self.api.door.owner(&parts.headers).await?;
                // A write takes it from here, so a route left outside the door can't write.
                parts.extensions.insert(auth);
            }
        }
        Ok(())
    }
}

/// `routes`, behind the check.
pub(crate) fn guarded(routes: Router, needs: Needs, api: &Api) -> Router {
    let api = api.clone();
    // Not `layer`, which would also stand before every address this board doesn't have.
    routes.route_layer(middleware::from_fn_with_state(Guard { api, needs }, admit))
}

/// In front of every route here. The body is read before anything answers, a refusal included:
/// closing on a client that is still sending resets the connection, and it never hears the reply.
/// The key is checked after that, because it can end while a slow body comes in.
async fn admit(State(guard): State<Guard>, request: Request, next: Next) -> Response {
    let (mut parts, body) = request.into_parts();
    let body = whole_body(body, guard.api.body_timeout).await;
    let mut response = match guard.allows(&mut parts).await.and(body) {
        Ok(body) => next.run(Request::from_parts(parts, body.into())).await,
        Err(refused) => refused.into_response(),
    };
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

/// `none` is the owner typing the address; no header at all is a program, or a browser over plain HTTP.
fn is_same_origin(headers: &HeaderMap) -> bool {
    let mut sites = headers.get_all("sec-fetch-site").iter();
    sites.all(|site| site == "same-origin" || site == "none")
}

/// `GET /board`, at once; with `?since=<cursor>`, once the board has moved from it or the wait is over.
async fn read_board(
    State(Shared { board, api }): State<Shared>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Result<Response, Refused> {
    if let Some(cursor) = since(query.as_deref())? {
        board.moved_from(cursor, api.poll_wait).await;
    }
    // Asks for the key again: it may have ended during the wait.
    let Session { sign_ins, cookie } = api.door.session(&headers).await?;
    let mut view = board
        .call(move |store| view(store, api.project_name.as_deref()))
        .await??;
    view["signIns"] = json!({ "count": sign_ins.count, "latest": sign_ins.latest });
    Ok(([(header::SET_COOKIE, cookie)], json_response(&view)).into_response())
}

/// Strict, because a misspelt `since` would answer at once and turn a poll into a busy loop.
fn since(query: Option<&str>) -> Result<Option<i64>, Refused> {
    let Some(query) = query.filter(|q| !q.is_empty()) else {
        return Ok(None);
    };
    let digits = query
        .strip_prefix("since=")
        .filter(|v| v.bytes().all(|b| b.is_ascii_digit()));
    match digits.and_then(|v| v.parse().ok()) {
        Some(cursor) => Ok(Some(cursor)),
        None => Err(Refused::new(
            StatusCode::BAD_REQUEST,
            "bad_cursor",
            "the only parameter is since=<cursor>, a cursor this board gave",
        )),
    }
}

/// The board as the page shows it: open and closed asks in the order they arrived, and the answers
/// by ask id. One store call, so the cursor is the one these asks and answers stand at.
fn view(store: &Store, name: Option<&str>) -> crate::Result<Value> {
    let (mut asks, mut answers) = (Vec::new(), Map::new());
    for ask in store.list(None, None)? {
        if ask.is_draft() || ask.doc.get("removedAt").is_some() {
            continue;
        }
        let Versioned { id, doc, .. } = ask;
        if let Some(answer) = store.answer(&id)? {
            if answer.doc.get("for") == doc.get("createdAt") {
                answers.insert(id.clone(), without_project(answer.doc).into());
            }
        }
        let mut ask = without_project(doc);
        name_file_kinds(store, &mut ask)?;
        ask.insert("id".into(), id.into());
        asks.push(ask);
    }
    Ok(json!({
        "name": name,
        "now": store.now(),
        "cursor": store.page_cursor()?,
        "asks": asks,
        "answers": answers,
    }))
}

/// The page can't show a project's own data, so it only learns that there is some.
fn without_project(doc: Value) -> Map<String, Value> {
    let Value::Object(mut fields) = doc else {
        return Map::new();
    };
    let project = fields.remove("project");
    let has_project = project.is_some_and(|p| p.as_object().is_some_and(|p| !p.is_empty()));
    fields.insert("hasProject".into(), has_project.into());
    fields
}

fn name_file_kinds(store: &Store, ask: &mut Map<String, Value>) -> crate::Result<()> {
    let files = ask.get_mut("files").and_then(Value::as_array_mut);
    for file in files.into_iter().flatten().filter_map(Value::as_object_mut) {
        let id = file.get("url").and_then(Value::as_str);
        let stored = match id.and_then(BlobId::from_url) {
            Some(id) => store.blob_type(id)?,
            None => None,
        };
        file.insert("kind".into(), kind(stored.as_deref()).into());
    }
    Ok(())
}

/// What the page does with a file of this stored type; without one the blob is gone.
fn kind(stored: Option<&str>) -> &'static str {
    match stored {
        None => "missing",
        Some(t) if !is_inline(t) => "download",
        Some(t) if t.starts_with("image/") => "picture",
        Some(t) if t.starts_with("audio/") => "sound",
        Some(_) => "video",
    }
}

/// Its own type rather than [`AnswerIn`], which also takes `project`: the owner has to see that data
/// before it goes with an answer. TODO(#44): the confirm step shows it → `project` joins these.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AnswerBody {
    choice: Option<String>,
    #[serde(default)]
    note: String,
    #[serde(rename = "for")]
    for_created_at: String,
}

async fn answer(
    State(Shared { board, .. }): State<Shared>,
    Extension(auth): Extension<OwnerAuth>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, Refused> {
    let body: AnswerBody = from_json(&headers, &body)?;
    if body.choice.is_none() && body.note.trim().is_empty() {
        return Err(Refused::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "empty",
            "an answer carries a choice or a note",
        ));
    }
    let input = AnswerIn {
        choice: body.choice,
        note: body.note,
        for_created_at: body.for_created_at,
        project: None,
        auth: Some(auth),
    };
    let saved = board
        .call(move |store| store.answer_ask(&id, input.clone()))
        .await??;
    Ok(json_response(&without_project(saved.doc).into()))
}

/// The ask the owner saw, as in an answer: a restored board can hold another one under the same id,
/// and that must not go unseen.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveBody {
    #[serde(rename = "for")]
    for_created_at: String,
}

async fn remove(
    State(Shared { board, .. }): State<Shared>,
    Extension(auth): Extension<OwnerAuth>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, Refused> {
    let body: RemoveBody = from_json(&headers, &body)?;
    board
        .call(move |store| remove_seen(store, &id, &body.for_created_at, auth))
        .await??;
    Ok(StatusCode::NO_CONTENT)
}

fn remove_seen(store: &mut Store, id: &str, seen: &str, auth: OwnerAuth) -> crate::Result<()> {
    let live = store.ask(id)?.filter(|ask| !ask.is_draft());
    let live = live.as_ref().and_then(|ask| ask.doc.get("createdAt"));
    if let Some(live) = live.and_then(Value::as_str).filter(|live| *live != seen) {
        return Err(Error::StaleAnswer {
            id: id.into(),
            given: seen.into(),
            live: live.into(),
        });
    }
    store.remove(id, Some(auth)).map(drop)
}

fn from_json<T: DeserializeOwned>(headers: &HeaderMap, body: &[u8]) -> Result<T, Refused> {
    if !is_json(headers) {
        return Err(Refused::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "not_json",
            "the body must be application/json",
        ));
    }
    serde_json::from_slice(body)
        .map_err(|e| Refused::new(StatusCode::BAD_REQUEST, "malformed", e.to_string()))
}

fn is_json(headers: &HeaderMap) -> bool {
    let declared = headers.get(header::CONTENT_TYPE);
    let declared = declared.and_then(|v| v.to_str().ok()).unwrap_or_default();
    let essence = declared.split(';').next().unwrap_or_default().trim();
    essence.eq_ignore_ascii_case("application/json")
}

async fn whole_body(body: Body, within: Duration) -> Result<Vec<u8>, Refused> {
    let read = tokio::time::timeout(within, read_body(body)).await;
    read.unwrap_or_else(|_| {
        Err(Refused::new(
            StatusCode::REQUEST_TIMEOUT,
            "too_slow",
            format!("the body took longer than {within:?}"),
        ))
    })
}

/// The whole body, if it fits [`MAX_DOC_BYTES`].
async fn read_body(mut body: Body) -> Result<Vec<u8>, Refused> {
    let (mut kept, mut size) = (Vec::new(), 0);
    while let Some(frame) = poll_fn(|cx| Pin::new(&mut body).poll_frame(cx)).await {
        let frame =
            frame.map_err(|e| Refused::new(StatusCode::BAD_REQUEST, "malformed", e.to_string()))?;
        let Ok(data) = frame.into_data() else {
            continue;
        };
        size += data.len();
        if size <= MAX_DOC_BYTES {
            kept.extend_from_slice(&data);
        } else if size > MAX_DISCARDED_BYTES {
            break;
        }
    }
    if size > MAX_DOC_BYTES {
        return Err(Refused::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "too_big",
            format!("the body is over {MAX_DOC_BYTES} bytes"),
        ));
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The refusals no test over a socket can cause: they need a full disk or a broken database.
    #[test]
    fn a_failed_write_says_what_the_page_can_do() {
        let full = Refused::from(Error::DiskFull("no space".into()));
        assert_eq!(
            (full.status, full.code),
            (StatusCode::INSUFFICIENT_STORAGE, "disk_full")
        );
        let broken = Refused::from(Error::Db(rusqlite::Error::InvalidQuery));
        assert_eq!(
            (broken.status, broken.code),
            (StatusCode::INTERNAL_SERVER_ERROR, "internal")
        );
        assert!(!broken.message.contains("Query"), "{}", broken.message);
        assert_eq!(Refused::from(CallError::Closed).code, "stopping");
    }
}
