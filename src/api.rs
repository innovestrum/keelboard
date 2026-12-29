//! What the board page calls (ADR-0009): signing in, the asks with their answers, a long-poll for
//! changes, answering and removing. Several answers at once are in [`answers`], reopening and deleting in
//! [`ended`], the frame of a template is in [`frame`], and what agents call is in [`agent`].
//!
//! On top of `http`'s Host/Origin guard, which ignores ports, every request here, one for a file included, passes
//! two checks that keep foreign pages out.
//! `Sec-Fetch-Site` stops a page the browser itself calls foreign, another local port included. A
//! write must be `application/json`, or the type of a push with files ([`upload`]), which no page of another
//! origin can send without a preflight this server never approves; that holds where the browser sends no `Sec-Fetch-Site`, as over plain
//! HTTP to a name that isn't loopback. Programs outside a browser pass both: what they need besides is up to
//! the [`Door`] they came in at. At home, where no key is needed, these two are all that keeps foreign pages out.

use std::collections::BTreeMap;
use std::future::{poll_fn, Future};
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

use crate::asker::{Asker, Origin, FROM};
use crate::blobs::{is_inline, BlobId};
use crate::config::Config;
use crate::error::Error;
use crate::http::Board;
use crate::language::Language;
use crate::model::{
    project_in, AnswerIn, OwnerAuth, Prepared, Problem, ProjectKey, Versioned, Via,
};
use crate::session;
use crate::store::{Store, MAX_DOC_BYTES};
use crate::waits::{line_of, Line};
use crate::wake::{Asked, Given};

mod agent;
mod answers;
mod door;
mod ended;
mod frame;
mod project;
mod refusal;
mod rule;
mod sign_in;
mod template;
mod upload;
mod via;
mod waiting;

pub use door::Door;
use door::Session;
pub(crate) use frame::{routes as frame_routes, Frames};
pub(crate) use refusal::refusal_of;
use refusal::Refused;
pub(crate) use upload::CONTENT_TYPE as PUSH_TYPE;
pub(crate) use upload::MAX_AT_ONCE as MAX_PUSHES;
use via::via;

/// How long a poll waits for a change; well under the 60 s after which nginx, for one, cuts a silent request.
const POLL_WAIT: Duration = Duration::from_secs(25);
/// An oversized body is read on and thrown away up to here, so that its client hears the refusal.
const MAX_DISCARDED_BYTES: usize = 16 * MAX_DOC_BYTES;
/// Room for an ask of [`MAX_DOC_BYTES`], so that the store judges its size: a client that writes every
/// letter outside ASCII as `\uXXXX` sends three times what is stored. The same for the owner, who may send several answers at once.
const MAX_AGENT_BYTES: usize = 4 * MAX_DOC_BYTES;

#[derive(Clone)]
pub struct Api {
    pub project_name: Option<String>,
    /// How long a client may take to send a whole request body.
    pub body_timeout: Duration,
    /// Bytes the files of one push may take together.
    pub max_push: u64,
    pub poll_wait: Duration,
    /// How long the owner has to be away before the page sends by itself, if they want that.
    pub auto_send: Duration,
    /// Where the refs of an ask lead, by their name.
    pub ref_links: BTreeMap<String, String>,
    pub language: Language,
    pub door: Door,
}

impl From<&Config> for Api {
    fn from(config: &Config) -> Self {
        Api {
            project_name: config.project_name.clone(),
            body_timeout: config.body_timeout,
            max_push: config.max_push,
            poll_wait: POLL_WAIT,
            auto_send: config.auto_send,
            ref_links: config.ref_links.clone(),
            language: config.language,
            // The one that asks for a key, whoever forgets to say which.
            door: Door::new(&config.data_dir),
        }
    }
}

impl Api {
    /// The key of the board's own project, if it has a name. Its asks have nothing in front of their ids, whether
    /// their agents name it or not.
    fn own_project(&self) -> Option<ProjectKey> {
        self.project_name.as_deref().map(ProjectKey::of_name)
    }

    /// Who calls, as [`Door::role`] knows them, in which project and at which session.
    async fn asker(&self, headers: &HeaderMap) -> Result<Asker, Refused> {
        let mut role = self.door.role(headers).await?;
        if role.project() == self.own_project().as_ref() {
            role = role.of(None);
        }
        // A token says who it is, and may be used on another computer, whose sessions nobody here knows.
        let from = match door::bearer(headers) {
            Some(_) => Origin::default(),
            None => origin(headers)?,
        };
        Ok(Asker { role, from })
    }
}

#[derive(Clone)]
struct Shared {
    board: Board,
    api: Api,
    frames: Frames,
}

pub(crate) fn routes(board: Board, api: Api, frames: Frames) -> Router {
    let shared = Shared { board, api, frames };
    let owners = Router::new()
        .route("/board", get(read_board))
        .route("/waiting", get(waiting::read))
        .route("/answers", post(answers::answer_all))
        .route("/asks/{id}/answer", post(answer))
        .route("/asks/{id}/problem", post(problem))
        .route("/asks/{id}/frame", post(frame::open))
        .route("/asks/{id}/remove", post(remove))
        .route("/asks/{id}/reopen", post(ended::reopen))
        .route("/asks/delete", post(ended::delete))
        .route("/sign-out", post(sign_in::sign_out));
    let api = shared.api.clone();
    let agents = agent::routes().with_state(shared.clone());
    let agents = agents.merge(template::routes().with_state(shared.clone()));
    let agents = agents.merge(project::routes().with_state(shared.clone()));
    let agents = agents.merge(rule::routes().with_state(shared.clone()));
    let templates = template::file_routes().with_state(shared.clone());
    let push = agent::push_route().with_state(shared.clone());
    let routes = guarded(owners.with_state(shared.clone()), Needs::SignIn, &api)
        .merge(guarded(agents, Needs::RoleToken, &api))
        .merge(guarded(push, Needs::RoleTokenFirst, &api))
        .merge(guarded(templates, Needs::RoleTokenBefore, &api))
        .merge(guarded(agent::unknown_routes(), Needs::NoSuchCall, &api));
    // Home gives out nothing that opens the outside door.
    if api.door.is_home() {
        return routes;
    }
    let open = Router::new().route("/sign-in", get(sign_in::has_key).post(sign_in::sign_in));
    let signed_in = Router::new()
        .route("/device-code", post(sign_in::device_code))
        .route("/sign-ins/seen", post(sign_in::seen));
    routes
        .merge(guarded(
            open.with_state(shared.clone()),
            Needs::Nothing,
            &api,
        ))
        .merge(guarded(signed_in.with_state(shared), Needs::SignIn, &api))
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
    RoleToken,
    /// The same, for a call that can bring files: then the token is checked before anything of the body is
    /// read, and the call reads it by itself.
    RoleTokenFirst,
    /// The same for the file of a template: the token is checked before that is read, and once more behind it.
    RoleTokenBefore,
    /// Nothing, and what was sent doesn't matter: the board hasn't got the call.
    NoSuchCall,
}

impl Needs {
    fn max_body(self) -> usize {
        match self {
            Needs::SignIn | Needs::RoleToken | Needs::RoleTokenFirst => MAX_AGENT_BYTES,
            Needs::RoleTokenBefore => template::MAX_SAVE_BYTES,
            _ => MAX_DOC_BYTES,
        }
    }

    /// Such a body is too large to read it for somebody unknown.
    fn comes_first(self, headers: &HeaderMap) -> bool {
        matches!(self, Needs::RoleTokenBefore) || self.leaves_body(headers)
    }

    fn leaves_body(self, headers: &HeaderMap) -> bool {
        matches!(self, Needs::RoleTokenFirst | Needs::RoleTokenBefore)
            && upload::brings_files(headers)
    }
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
            Needs::Nothing | Needs::NoSuchCall => {}
            Needs::SignInOrCookie => self.api.door.files(&parts.headers).await?,
            Needs::SignIn => {
                let auth = self.api.door.owner(&parts.headers).await?;
                // A write takes it from here, so a route left outside the door can't write.
                parts.extensions.insert(auth);
            }
            Needs::RoleToken | Needs::RoleTokenFirst | Needs::RoleTokenBefore => {
                let by = self.api.asker(&parts.headers).await?;
                parts.extensions.insert(by);
            }
        }
        Ok(())
    }
}

fn origin(headers: &HeaderMap) -> Result<Origin, Refused> {
    let mut all = headers.get_all(FROM).iter();
    let Some(said) = all.next() else {
        return Ok(Origin::default());
    };
    let from = said.to_str().ok().and_then(Origin::parse);
    from.filter(|_| all.next().is_none()).ok_or_else(|| {
        Refused::new(
            StatusCode::BAD_REQUEST,
            "malformed",
            format!("{FROM} is one JSON object in ASCII, with session, there, name and noRole"),
        )
    })
}

/// `routes`, behind the check.
pub(crate) fn guarded(routes: Router, needs: Needs, api: &Api) -> Router {
    let api = api.clone();
    // Not `layer`, which would also stand before every address this board doesn't have.
    routes.route_layer(middleware::from_fn_with_state(Guard { api, needs }, admit))
}

/// In front of every route here. The body is read before anything answers, a refusal included:
/// closing on a client that is still sending resets the connection, and it never hears the reply.
/// The key is checked after that, because it can end while a slow body comes in. A push with files is the
/// other way round: `upload` says why, and how its client still hears a refusal. So is the file of a template,
/// and there the key is checked again.
async fn admit(State(guard): State<Guard>, request: Request, next: Next) -> Response {
    let (mut parts, body) = request.into_parts();
    let known = match guard.needs.comes_first(&parts.headers) {
        true => guard.allows(&mut parts).await,
        false => Ok(()),
    };
    let admitted = if let Err(refused) = known {
        upload::discard(body, &guard.api);
        Err(refused)
    } else if guard.needs.leaves_body(&parts.headers) {
        Ok(body)
    } else {
        let body = whole_body(body, guard.needs.max_body(), guard.api.body_timeout).await;
        let body = match guard.needs {
            Needs::NoSuchCall => Ok(Vec::new()),
            _ => body,
        };
        guard.allows(&mut parts).await.and(body).map(Body::from)
    };
    let mut response = match admitted {
        Ok(body) => next.run(Request::from_parts(parts, body)).await,
        Err(refused) => refused.into_response(),
    };
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    // For a browser that sends no `Sec-Fetch-Site`: it drops what a foreign page asked for.
    headers.insert(
        "cross-origin-resource-policy",
        HeaderValue::from_static("same-origin"),
    );
    response
}

/// `none` is the owner typing the address; no header at all is a program, or a browser over plain HTTP.
fn is_same_origin(headers: &HeaderMap) -> bool {
    let mut sites = headers.get_all("sec-fetch-site").iter();
    sites.all(|site| site == "same-origin" || site == "none")
}

/// `GET /board`, at once; with `?since=<cursor>`, once the board has moved from it, somebody has signed
/// in, the backups have stopped or work again, an agent has begun or stopped to listen, or the wait is
/// over. What the page knew of all that but the cursor comes after it.
async fn read_board(
    State(Shared { board, api, .. }): State<Shared>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Result<Response, Refused> {
    if let Some(known) = page_since(query.as_deref())? {
        // Read before the count, so that a sign-in made right after that still ends the wait.
        let beside = known.beside.unwrap_or_else(|| board.beside());
        let made = api.door.sign_ins_made().await?;
        if made.is_none() || known.sign_ins.is_none_or(|known| Some(known) == made) {
            let moved = board.moved_or_changed_beside(known.cursor, beside, api.poll_wait);
            moved.await;
        }
    }
    // Asks for the key again: it may have ended during the wait.
    let Session { sign_ins, cookie } = api.door.session(&headers).await?;
    // Read first: what changes while the board is read ends the next wait at once.
    let beside = board.beside();
    let backups = board.backups();
    let agents = board.clone();
    let (own, auto_send, language) = (project::own(&api), api.auto_send, api.language);
    let read = board.call(move |store| view(store, &agents, &own, language));
    let View {
        shown: mut view,
        asked,
        sessions,
    } = read.await??;
    if api.door.is_home() && !sessions.is_empty() {
        name_in_app(&mut view, sessions).await;
    }
    if let Some(waker) = board.shared_waker().filter(|_| !asked.is_empty()) {
        // It reads files, and the store is for the next call.
        let look = tokio::task::spawn_blocking(move || waker.look(&asked)).await;
        for (at, wake) in look.unwrap_or_default() {
            view["asks"][at]["wake"] = json!(wake);
        }
    }
    view["signIns"] = sign_ins;
    view["backups"] = json!(backups);
    view["beside"] = json!(beside);
    view["autoSendSecs"] = json!(auto_send.as_secs());
    let mut response = json_response(&view);
    if let Some(cookie) = cookie {
        response.headers_mut().insert(header::SET_COOKIE, cookie);
    }
    Ok(response)
}

/// Says of each ask by which id the desktop app opens its session (ADR-0031), if it is one of the app's: for the page
/// on this computer, where the app is.
async fn name_in_app(view: &mut Value, sessions: Vec<(String, String)>) {
    let known = tokio::task::spawn_blocking(session::known).await;
    let known = known.unwrap_or_default();
    for (at, session) in sessions {
        let id = known.get(&session).and_then(|known| known.in_app());
        if let Some((ask, id)) = view.pointer_mut(&at).zip(id) {
            ask["appSession"] = id.into();
        }
    }
}

/// Strict, because a misspelt `since` would answer at once and turn a poll into a busy loop.
fn since(query: Option<&str>) -> Result<Option<i64>, Refused> {
    let Some(query) = query.filter(|q| !q.is_empty()) else {
        return Ok(None);
    };
    let cursor = query.strip_prefix("since=").and_then(number);
    cursor.map(Some).ok_or_else(|| {
        Refused::new(
            StatusCode::BAD_REQUEST,
            "bad_cursor",
            "the only parameter is since=<cursor>, a cursor this board gave",
        )
    })
}

fn number(digits: &str) -> Option<i64> {
    let plain = digits.bytes().all(|b| b.is_ascii_digit());
    plain.then(|| digits.parse().ok()).flatten()
}

/// What the page knew when it asked.
struct Known {
    cursor: i64,
    sign_ins: Option<i64>,
    beside: Option<i64>,
}

/// The page's `since=<cursor>&signIns=<made>&beside=<count>`, in this order. A page of an older build, still
/// open after an upgrade, leaves out the last ones.
fn page_since(query: Option<&str>) -> Result<Option<Known>, Refused> {
    let Some(query) = query.filter(|q| !q.is_empty()) else {
        return Ok(None);
    };
    let parts: Vec<&str> = query.split('&').collect();
    let names = ["since=", "signIns=", "beside="];
    let numbers = parts.iter().zip(names);
    let numbers = numbers.map(|(part, name)| part.strip_prefix(name).and_then(number));
    let numbers = numbers.collect::<Option<Vec<i64>>>();
    match numbers.as_deref() {
        Some([cursor, rest @ ..]) if parts.len() <= names.len() => Ok(Some(Known {
            cursor: *cursor,
            sign_ins: rest.first().copied(),
            beside: rest.get(1).copied(),
        })),
        _ => Err(Refused::new(
            StatusCode::BAD_REQUEST,
            "bad_cursor",
            "the only parameters are since=<cursor>, a cursor this board gave, and after it signIns=<made> and beside=<count>",
        )),
    }
}

struct View {
    shown: Value,
    /// The open asks of sessions, for what there is to say of those.
    asked: Vec<Asked>,
    /// Of each ask that has one, by its place in `shown`, as a JSON pointer.
    sessions: Vec<(String, String)>,
}

/// The board as the page shows it: open and ended asks in the order they arrived, and the answers
/// by ask id. One store call, so the cursor is the one these asks and answers stand at. Beside them stands
/// what is known of the agents they wait for, by project and role, and of each project. An ask of a session has
/// that itself.
fn view(
    store: &Store,
    agents: &Board,
    own: &project::Own,
    language: Language,
) -> crate::Result<View> {
    let (mut asks, mut answers) = (Vec::new(), Map::new());
    let mut listening = Map::new();
    let (mut asked, mut sessions) = (Vec::new(), Vec::new());
    for ask in store.list(None, None)? {
        // What waited in a chat and no longer does isn't in the archive: there is nothing to look up.
        if ask.is_draft() || store.is_in_chat(&ask)? {
            continue;
        }
        let version = store.pushed_version(&ask)?;
        let Versioned { id, doc, .. } = ask;
        // Read in the same store call, so it is there.
        let Some(whose) = store.whose(&id)? else {
            continue;
        };
        let mut given = None;
        if let Some(answer) = store.answer(&id)? {
            if answer.doc.get("for") == doc.get("createdAt") {
                let mut shown = answer.doc;
                let fetched_at = agents.fetched_at(&id, answer.version);
                if is_the_owners_word(&shown) {
                    given = Some(Given {
                        version: answer.version,
                        seq: store.answered_at(&id)?,
                        is_fetched: fetched_at.is_some(),
                    });
                }
                if let Some(at) = fetched_at {
                    shown["fetchedAt"] = at.into();
                }
                answers.insert(id.clone(), shown);
            }
        }
        if let Some(session) = &whose.session {
            sessions.push((format!("/asks/{}", asks.len()), session.clone()));
        }
        let mut ask = doc;
        if ask["status"] == "open" {
            let heard = json!(agents.heard(&whose));
            match whose.session {
                Some(session) => {
                    ask["listening"] = heard;
                    asked.push(Asked {
                        at: asks.len(),
                        id: id.clone(),
                        session,
                        answer: given,
                    });
                }
                None => drop(listening.insert(whose.role.key(), heard)),
            }
        }
        if whose.no_role {
            ask["noRole"] = true.into();
        }
        if let Some(name) = whose.name {
            ask["who"] = name.into();
        }
        if let Some(options) = store.proposed_options(&id)? {
            ask["proposes"] = options;
        }
        name_file_kinds(store, &mut ask)?;
        ask["project"] = project_in(&id).unwrap_or(&own.key).into();
        ask["id"] = id.into();
        ask["version"] = version.into();
        asks.push(ask);
    }
    let shown = json!({
        "projects": project::shown(store, own)?,
        "now": store.now(),
        "cursor": store.page_cursor()?,
        "asks": asks,
        "inChat": in_chat(store, own, language, &mut sessions)?,
        "answers": answers,
        "listening": listening,
    });
    Ok(View {
        shown,
        asked,
        sessions,
    })
}

/// The sessions that wait in their chats (ADR-0032). They are no asks, so an older page that is still open doesn't show
/// them as such.
fn in_chat(
    store: &Store,
    own: &project::Own,
    language: Language,
    sessions: &mut Vec<(String, String)>,
) -> crate::Result<Vec<Value>> {
    let mut in_chat = Vec::new();
    for line in store.in_chat()? {
        // Read in the same store call, so it is there.
        let Some(whose) = store.whose(&line.id)? else {
            continue;
        };
        if let Some(session) = whose.chat_of(&line) {
            sessions.push((format!("/inChat/{}", in_chat.len()), session.to_owned()));
        }
        let Versioned { id, doc, .. } = line;
        let project = project_in(&id).unwrap_or(&own.key);
        let who = whose.who(project);
        let Line { kind, text } = line_of(&doc, language);
        in_chat.push(json!({
            "project": project,
            "id": id,
            "kind": kind,
            "question": text,
            "who": who,
            "folder": doc["refs"]["folder"],
            "createdAt": doc["createdAt"],
        }));
    }
    Ok(in_chat)
}

/// A decision that wakes the session (ADR-0029): given on the page, and neither put off nor taken back.
fn is_the_owners_word(answer: &Value) -> bool {
    answer["choice"] != "later"
        && answer.get("reopened").is_none()
        && answer["via"]["kind"] == "page"
}

fn name_file_kinds(store: &Store, ask: &mut Value) -> crate::Result<()> {
    let files = ask.get_mut("files").and_then(Value::as_array_mut);
    for file in files.into_iter().flatten().filter_map(Value::as_object_mut) {
        let id = file.get("url").and_then(Value::as_str);
        let id = id.and_then(BlobId::from_url);
        let kind = id.map_or(Ok("missing"), |id| kind_of(store, id))?;
        file.insert("kind".into(), kind.into());
    }
    Ok(())
}

fn kind_of(store: &Store, id: BlobId) -> crate::Result<&'static str> {
    Ok(kind(store.blob_type(id)?.as_deref()))
}

/// What the page does with a file of this stored type; without one the blob is gone.
pub(crate) fn kind(stored: Option<&str>) -> &'static str {
    match stored {
        None => "missing",
        Some(t) if !is_inline(t) => "download",
        Some(t) if t.starts_with("image/") => "picture",
        Some(t) if t.starts_with("audio/") => "sound",
        Some(_) => "video",
    }
}

/// Only the owner's page sends it, and it has to show them all of it before: words and data too, which a
/// template made.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct AnswerBody {
    choice: Option<String>,
    choices: Option<Vec<String>>,
    #[serde(default)]
    note: String,
    #[serde(rename = "for")]
    for_created_at: String,
    /// Required, so that a page of an older build is refused and says so: it can't tell of a correction.
    ask_version: i64,
    #[serde(default)]
    words: String,
    data: Option<Map<String, Value>>,
    words_for: Option<String>,
    template: Option<MadeBy>,
    made_for: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MadeBy {
    name: String,
}

impl AnswerBody {
    fn is_empty(&self) -> bool {
        let has_data = self.data.as_ref().is_some_and(|data| !data.is_empty());
        let has_text = [&self.note, &self.words]
            .iter()
            .any(|t| !t.trim().is_empty());
        self.choice.is_none() && self.choices.is_none() && !has_text && !has_data
    }

    /// The answer as the store takes it, given by the owner who is known by `auth`.
    fn given(self, auth: OwnerAuth, via: Option<Via>) -> Result<AnswerIn, Refused> {
        if self.is_empty() {
            return Err(Refused::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "empty",
                "an answer carries a choice, choices, a note, words or data",
            ));
        }
        Ok(AnswerIn {
            choice: self.choice,
            choices: self.choices,
            note: self.note,
            for_created_at: self.for_created_at,
            ask_version: self.ask_version,
            prepared: Some(Prepared {
                words: self.words,
                data: self.data.unwrap_or_default(),
                words_for: self.words_for,
                template: self.template.map(|made_by| made_by.name),
                made_for: self.made_for,
            }),
            auth: Some(auth),
            via,
        })
    }
}

async fn answer(
    State(Shared { board, .. }): State<Shared>,
    Extension(auth): Extension<OwnerAuth>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, Refused> {
    let body: AnswerBody = from_json(&headers, &body)?;
    let input = body.given(auth, via(&headers))?;
    let saved = board
        .call(move |store| store.answer_ask(&id, input.clone()))
        .await??;
    Ok(json_response(&saved.doc))
}

/// What went wrong in a template, in the ask that the page showed.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ProblemBody {
    #[serde(rename = "for")]
    for_created_at: String,
    ask_version: i64,
    problem: Problem,
}

async fn problem(
    State(Shared { board, .. }): State<Shared>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, Refused> {
    let ProblemBody {
        for_created_at,
        ask_version,
        problem,
    } = from_json(&headers, &body)?;
    let note = move |store: &mut Store| {
        store.note_problem(&id, &for_created_at, ask_version, problem.clone())
    };
    board.call(note).await??;
    Ok(StatusCode::NO_CONTENT)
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
        return Err(not_json());
    }
    parsed(body)
}

fn not_json() -> Refused {
    Refused::new(
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "not_json",
        "the body must be application/json",
    )
}

fn parsed<T: DeserializeOwned>(json: &[u8]) -> Result<T, Refused> {
    serde_json::from_slice(json)
        .map_err(|e| Refused::new(StatusCode::BAD_REQUEST, "malformed", e.to_string()))
}

fn is_json(headers: &HeaderMap) -> bool {
    is_of_type(headers, "application/json")
}

fn is_of_type(headers: &HeaderMap, wanted: &str) -> bool {
    let declared = headers.get(header::CONTENT_TYPE);
    let declared = declared.and_then(|v| v.to_str().ok()).unwrap_or_default();
    let essence = declared.split(';').next().unwrap_or_default().trim();
    essence.eq_ignore_ascii_case(wanted)
}

async fn whole_body(body: Body, limit: usize, within: Duration) -> Result<Vec<u8>, Refused> {
    in_time(within, read_body(body, limit)).await
}

async fn in_time<T>(
    within: Duration,
    read: impl Future<Output = Result<T, Refused>>,
) -> Result<T, Refused> {
    let read = tokio::time::timeout(within, read).await;
    read.unwrap_or_else(|_| {
        Err(Refused::new(
            StatusCode::REQUEST_TIMEOUT,
            "too_slow",
            format!("the body took longer than {within:?}"),
        ))
    })
}

/// The next bytes of `body` as they come in, never none; `None` once it is over.
async fn next_bytes(body: &mut Body) -> Result<Option<Bytes>, Refused> {
    while let Some(frame) = poll_fn(|cx| Pin::new(&mut *body).poll_frame(cx)).await {
        let frame =
            frame.map_err(|e| Refused::new(StatusCode::BAD_REQUEST, "malformed", e.to_string()))?;
        match frame.into_data() {
            Ok(data) if !data.is_empty() => return Ok(Some(data)),
            _ => {}
        }
    }
    Ok(None)
}

/// The whole body, if it fits `limit`.
async fn read_body(mut body: Body, limit: usize) -> Result<Vec<u8>, Refused> {
    let (mut kept, mut size) = (Vec::new(), 0);
    while let Some(data) = next_bytes(&mut body).await? {
        size += data.len();
        if size <= limit {
            kept.extend_from_slice(&data);
        } else if size > MAX_DISCARDED_BYTES.max(2 * limit) {
            break;
        }
    }
    if size > limit {
        return Err(Refused::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "too_big",
            format!("the body is over {limit} bytes"),
        ));
    }
    Ok(kept)
}
