//! The agents' calls (ADR-0014): `push`, `inbox`, `settle`, `relay`, `withdraw`, `mine` and `take`; `template` is in
//! [`super::template`]. The role is the
//! one the token was made for, or at home the one that the caller says, each in its project (ADR-0025). An id in
//! a call and in its reply is as the project writes it. An agent reads the owner's answer in one
//! shape wherever it comes up, a refusal included, and gets an ask's texts only when it asks for that one.

use axum::body::Bytes;
use axum::extract::{Extension, FromRequest, FromRequestParts, RawQuery, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{any, get, post};
use axum::Router;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use tokio::time::Instant;

use super::upload::{self, Announced, Brings, Files};
use super::{is_json, json_response, not_json, parsed, since, Refused, Shared};
use crate::asker::Asker;
use crate::blobs::BlobId;
use crate::error::Error;
use crate::hook::PREFIX;
use crate::http::{blob_response, Board, Listener};
use crate::listening::{Fetched, ToldProblems};
use crate::model::{is_name_byte, project_in, short_id, Exchange, Problems, Relayed, Versioned};
use crate::store::templates::{as_pushed, named_in};
use crate::store::Store;

/// The most data of a template that an inbox carries for one answer: ten of 16 KiB would fill much of an
/// agent's context.
const INLINE_DATA_BYTES: usize = 2 * 1024;
const AN_EARLIER_SESSION: &str = "an earlier session";
/// To do first with an answer that isn't known to be the owner's (ADR-0020). It stands with the answer, because no agent
/// has to know of `via`.
const CONFIRM_DIRECT: &str =
    "a program sent this, perhaps not the owner: before you settle or act, ask them in the chat, \
or have them confirm it on the page";
const CONFIRM_UNKNOWN: &str =
    "nobody knows whether the owner sent this: ask them in the chat before you settle or act";

/// Behind the check for a role's token.
pub(super) fn routes() -> Router<Shared> {
    Router::new()
        .route("/agent/inbox", get(inbox).fallback(unknown_call))
        .route("/agent/inbox/peek", get(peek).fallback(unknown_call))
        .route("/agent/inbox/left", get(left).fallback(unknown_call))
        .route("/agent/inbox/told", post(told).fallback(unknown_call))
        .route("/agent/wakes", get(wakes).fallback(unknown_call))
        .route("/agent/settle", post(settle).fallback(unknown_call))
        .route("/agent/relay", post(relay).fallback(unknown_call))
        .route("/agent/withdraw", post(withdraw).fallback(unknown_call))
        .route("/agent/mine", get(mine).fallback(unknown_call))
        .route("/agent/take", post(take).fallback(unknown_call))
}

/// By itself, because its check is another one: a push can bring files.
pub(super) fn push_route() -> Router<Shared> {
    Router::new().route("/agent/push", post(push).fallback(unknown_call))
}

/// Open to anybody, whatever they send: a newer client has to hear that the board is older.
pub(super) fn unknown_routes() -> Router {
    Router::new().route("/agent/{*call}", any(unknown_call))
}

pub(super) async fn unknown_call() -> Refused {
    let version = env!("CARGO_PKG_VERSION");
    Refused::new(
        StatusCode::NOT_FOUND,
        "unknown_call",
        format!(
            "this board, keelboard {version}, has no such call: a newer client needs a newer board"
        ),
    )
}

/// A call that sends something: whose it is, and what it says. A query would be dropped unseen, so it is
/// refused.
pub(super) struct Call<T>(pub Asker, pub T);

impl<T: DeserializeOwned> FromRequest<Shared> for Call<T> {
    type Rejection = Refused;

    async fn from_request(request: Request, shared: &Shared) -> Result<Self, Refused> {
        let (mut parts, body) = request.into_parts();
        let by = caller(&mut parts, shared).await?;
        let body = Bytes::from_request(Request::new(body), shared).await;
        let body = body.map_err(|e| Refused::internal(&e))?;
        if !is_json(&parts.headers) {
            return Err(not_json());
        }
        Ok(Call(by, call_of(&body)?))
    }
}

/// Whose call it is, if it has no query.
pub(super) async fn caller(parts: &mut Parts, shared: &Shared) -> Result<Asker, Refused> {
    let RawQuery(query) = RawQuery::from_request_parts(parts, shared)
        .await
        .unwrap_or_else(|never| match never {});
    if query.is_some_and(|q| !q.is_empty()) {
        return Err(bad_query("this call takes no parameters, only a body"));
    }
    // The check that stands before every route here has put it there.
    let by = parts.extensions.get::<Asker>().cloned();
    by.ok_or_else(|| Refused::internal(&"a call without the check for its role"))
}

/// The JSON of a call.
pub(super) fn call_of<T: DeserializeOwned>(json: &[u8]) -> Result<T, Refused> {
    let Value::Object(fields) = parsed(json)? else {
        return Err(malformed("send a JSON object"));
    };
    typed::<T>(fields)?;
    // As JSON the last of two fields with one name counts. Read as the call itself, two are refused.
    serde_json::from_slice(json).map_err(|e| malformed(&twice(&e)))
}

/// The parser names the field, unless the first of the two has the wrong type: then it quotes that one.
fn twice(e: &serde_json::Error) -> String {
    let told = e.to_string();
    if told.starts_with("duplicate field") {
        return told;
    }
    format!(
        "a field is there twice, see line {} column {}",
        e.line(),
        e.column()
    )
}

/// The fields of a body as the call takes them. They are JSON by now, and a refusal quotes no value: one
/// can be a whole ask sent as a string.
fn typed<T: DeserializeOwned>(fields: Map<String, Value>) -> Result<T, Refused> {
    let wrong = |(name, value): (String, Value)| {
        let alone = Map::from_iter([(name.clone(), value)]);
        let told = serde_json::from_value::<T>(alone.into()).err()?.to_string();
        let (_, expected) = told.strip_prefix("invalid ")?.rsplit_once(", expected ")?;
        Some(format!("{name}: expected {expected}"))
    };
    T::deserialize(&fields).map_err(|e| {
        // What is left names a field that is missing or unknown, and has no value in it.
        let told = fields.into_iter().find_map(wrong);
        malformed(&told.unwrap_or_else(|| e.to_string()))
    })
}

// ---- push ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PushBody {
    id: String,
    /// The version a correction has read, or the one that was reviewed.
    version: Option<i64>,
    ask: Option<Map<String, Value>>,
    #[serde(default)]
    publish: bool,
    /// Its files, in the order in which their bytes follow.
    #[serde(default)]
    uploads: Vec<Announced>,
}

impl Brings for PushBody {
    fn uploads(&self) -> &[Announced] {
        &self.uploads
    }
}

async fn push(State(shared): State<Shared>, request: Request) -> Result<Response, Refused> {
    let (Call(by, body), files) = upload::received::<PushBody>(request, &shared, "a push").await?;
    let board = shared.board;
    let PushBody { id, version, .. } = body;
    let done = match (body.ask, body.publish, version) {
        (Some(ask), false, _) => {
            let put_up = move |s: &mut Store| {
                let out = put_up(s, &by, &id, ask.clone(), version, &files);
                or_answer(s, out)
            };
            board.call(put_up).await
        }
        (None, true, Some(version)) if files.uploads.is_empty() => {
            let publish = move |s: &mut Store| {
                let was_up = s.own(&by, &id)?.is_some_and(|live| !live.is_draft());
                let out = s.publish(&by, &id, version);
                let out = out.and_then(|pushed| pushed_reply(s, &by, pushed, was_up));
                or_answer(s, out)
            };
            board.call(publish).await
        }
        _ => {
            return Err(malformed(
                "send an ask, or publish: true with the version that was reviewed and no files",
            ))
        }
    };
    done??.map(|reply| json_response(&reply))
}

/// Fills in what the board knows better than the agent, then pushes. Without a `createdAt` a repeated
/// push gets the one of its first run, so a client that lost the reply has nothing to remember.
fn put_up(
    store: &mut Store,
    by: &Asker,
    id: &str,
    mut ask: Map<String, Value>,
    version: Option<i64>,
    files: &Files,
) -> crate::Result<Value> {
    // Before anything else is said about the ask that has this id.
    let live = store.own(by, id)?;
    // A correction under a mistyped id would put a second ask before the owner.
    if live.is_none() && version.is_some() {
        return Err(Error::NotFound(id.into()));
    }
    let known = live.as_ref().map(|live| live.version);
    let created = live.and_then(|live| live.doc.get("createdAt").cloned());
    ask.entry("role").or_insert_with(|| by.role.as_str().into());
    ask.entry("status").or_insert_with(|| "open".into());
    ask.entry("createdAt")
        .or_insert_with(|| created.unwrap_or_else(|| store.now().into()));
    let pushed = store.push_with_files(by, id, ask.into(), version, &files.uploads)?;
    let is_same = known == Some(pushed.ask.version);
    let mut reply = pushed_reply(store, by, pushed, is_same)?;
    let downloads = files.downloads();
    if !downloads.is_empty() {
        reply["downloads"] = downloads.into();
    }
    Ok(reply)
}

/// `is_same` says that the board had all of it already, and has changed nothing.
pub(super) fn pushed_reply(
    store: &Store,
    by: &Asker,
    pushed: crate::Pushed,
    is_same: bool,
) -> crate::Result<Value> {
    let answer = store.answer(&pushed.ask.id)?;
    let mut reply = json!({
        "id": short_id(&pushed.ask.id),
        "version": pushed.ask.version,
        "state": state(&pushed.ask, answer.as_ref()),
        "long": pushed.long,
    });
    if project_in(&pushed.ask.id).is_some() {
        // Where the page has it, behind the `#`.
        reply["address"] = pushed.ask.id.clone().into();
    }
    if is_same {
        reply["unchanged"] = true.into();
    }
    let session = store.whose(&pushed.ask.id)?.and_then(|whose| whose.session);
    if let (Some(session), Some(own)) = (session, &by.from.session) {
        // One that had it before keeps it, and only that one is woken with the answer.
        match (session == *own, by.from.there.contains(&session)) {
            (true, _) => reply["ownSession"] = true.into(),
            (false, true) => reply["staysWith"] = "another session".into(),
            (false, false) => reply["staysWith"] = AN_EARLIER_SESSION.into(),
        }
    }
    if let Some(template) = saved_in(&pushed.ask) {
        reply["template"] = template;
    }
    let lacks = store.data_lacks(&pushed.ask)?;
    if !lacks.is_empty() {
        reply["dataLacks"] = lacks.into();
    }
    if let Some(Exchange { ask, answer }) = pushed.replaced {
        reply["replaced"] = json!({ "id": short_id(&ask.id) });
        put_answer(&mut reply["replaced"], &ask, answer.as_ref());
    }
    Ok(reply)
}

// ---- inbox ----

/// Everything the role has to settle, at once; with `?since=<cursor>`, once the owner has done something to
/// one of its asks or the wait is over.
async fn inbox(
    State(shared): State<Shared>,
    Extension(by): Extension<Asker>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Result<Response, Refused> {
    let inbox = next_inbox(&shared, &by, query.as_deref(), &headers).await?;
    let answers = inbox.asks.iter().map(|(ask, _)| ask);
    let answers = answers.filter(|ask| ask.answer.is_some() || is_removed(&ask.ask));
    let answers = answers.map(|ask| fetched(ask, &inbox.now));
    // Before the listener goes, so that no page sees the one without the other.
    shared.board.fetched(&by, answers.collect());
    if let Some(listener) = inbox.listener.filter(|_| inbox.waited_out) {
        listener.end_quietly();
    }
    let mut told = Vec::new();
    let mut asks = Vec::new();
    for (exchange, problems) in &inbox.asks {
        let mut entry = inbox_entry(exchange, problems.as_ref());
        if inbox.left.contains(&exchange.ask.id) {
            entry["askedBy"] = AN_EARLIER_SESSION.into();
            if shared.board.is_new_left(&by, &exchange.ask.id) {
                entry["new"] = true.into();
            }
        }
        if let Some(problems) = told_problems(&exchange.ask, problems.as_ref()) {
            if shared.board.are_new(&by, &problems) {
                entry["problems"]["new"] = true.into();
            }
            told.push(problems);
        }
        asks.push(entry);
    }
    shared.board.told_problems(&by, told);
    shared.board.told_left(&by, inbox.left);
    let mut reply = json!({ "cursor": inbox.cursor, "asks": asks });
    if !inbox.unclaimed.is_empty() {
        reply["unclaimed"] =
            json!({ "roles": inbox.unclaimed, "if one is yours": "say it as role" });
    }
    Ok(json_response(&reply))
}

/// The same wait, for a client that doesn't hand anything on yet: it hears how much there is to settle and
/// no answer, so the page doesn't call one fetched, and says that the client is still there. A session hears where
/// its own asks stand too: its hook waits for them, and says with [`told`] what it hands on.
async fn peek(
    State(shared): State<Shared>,
    Extension(by): Extension<Asker>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Result<Response, Refused> {
    let inbox = next_inbox(&shared, &by, query.as_deref(), &headers).await?;
    if let Some(listener) = inbox.listener {
        listener.end_quietly();
    }
    let to_settle = inbox.asks.iter().filter(|(ask, _)| can_be_settled(ask));
    let mut reply = json!({ "cursor": inbox.cursor, "toSettle": to_settle.count() });
    let told = inbox.asks.iter();
    let told = told.filter_map(|(ask, problems)| told_problems(&ask.ask, problems.as_ref()));
    if told.into_iter().any(|p| shared.board.are_new(&by, &p)) {
        reply["newProblems"] = true.into();
    }
    if !inbox.left.is_empty() {
        let is_new = |id| shared.board.is_new_left(&by, id);
        let own = inbox.asks.iter().filter(|(ask, _)| can_be_settled(ask));
        let own = own.filter(|(ask, _)| !inbox.left.contains(&ask.ask.id));
        reply["ownToSettle"] = own.count().into();
        reply["newLeft"] = inbox.left.iter().any(is_new).into();
        reply["left"] = inbox.left.iter().map(|id| short_id(id)).collect();
    }
    if by.from.session.is_some() {
        let asker = by.clone();
        let read = move |s: &mut Store| {
            let own = s.asked_by(&asker)?.into_iter();
            own.map(|own| Ok((s.was_taken(&own.ask.id)?, own)))
                .collect::<crate::Result<Vec<_>>>()
        };
        let own = shared.board.call(read).await??;
        let own = own.iter().map(|(was_taken, ask)| {
            let mut entry = own_entry(&shared.board, &by, ask);
            if *was_taken {
                entry["taken"] = true.into();
            }
            entry
        });
        reply["own"] = own.collect();
    }
    Ok(json_response(&reply))
}

/// `fetched` says that this session has got it, as an answer or a removal, and `read` that this was more than a wake.
fn own_entry(board: &Board, by: &Asker, exchange: &Exchange) -> Value {
    let Exchange { ask, answer } = exchange;
    let mut entry = json!({ "id": short_id(&ask.id), "state": state(ask, answer.as_ref()) });
    if is_decided(exchange) {
        if let Some(answer) = answer {
            entry["answerVersion"] = answer.version.into();
        }
        let version = said_at(exchange);
        entry["fetched"] = board.has_fetched(by, &ask.id, version).into();
        entry["read"] = board.has_read(by, &ask.id, version).into();
    }
    entry
}

/// Whether the owner has done something to the ask that its session has to hear of.
fn is_decided(Exchange { ask, answer }: &Exchange) -> bool {
    matches!(state(ask, answer.as_ref()), "answered" | "removed")
}

/// For a session that has just begun and hasn't said its role: the ids of what others have left with the owner's word on
/// it. One that the board is waking with the answer has it in a moment. Nothing is taken by this, nor told: `inbox`
/// says what is the caller's.
async fn left(
    State(Shared { board, .. }): State<Shared>,
    Extension(by): Extension<Asker>,
) -> Result<Response, Refused> {
    let mut left = board.call(move |s| s.left_behind(&by)).await??;
    if let Some(waker) = board.waker() {
        left.retain(|owed| !waker.is_handing_over(owed));
    }
    let left: Vec<_> = left.iter().map(|owed| short_id(&owed.ask)).collect();
    Ok(json_response(&json!({ "left": left })))
}

/// Whether the owner's answer has the caller's session go on once it is closed. Its hook asks this before it leaves
/// something on the board.
async fn wakes(
    State(Shared { board, .. }): State<Shared>,
    Extension(by): Extension<Asker>,
) -> Result<Response, Refused> {
    let mut wakes = false;
    if let (Some(waker), Some(session)) = (board.shared_waker(), by.from.session) {
        // It reads files.
        let look = tokio::task::spawn_blocking(move || waker.wakes_closed(&session));
        wakes = look.await.map_err(|e| Refused::internal(&e))?;
    }
    Ok(json_response(&json!({ "wakes": wakes })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToldBody {
    asks: Vec<Told>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Told {
    id: String,
    /// Left out for a removal.
    answer_version: Option<i64>,
}

/// A hook is about to wake its session with these. The reply names those that the session hasn't got yet, by an
/// `inbox` or in this way, and that are still as the hook has read them: of nothing else is it to be told.
async fn told(
    State(Shared { board, .. }): State<Shared>,
    Call(by, ToldBody { asks }): Call<ToldBody>,
) -> Result<Response, Refused> {
    not_while_it_ends(&board, &by)?;
    let asker = by.clone();
    let read = move |s: &mut Store| Ok::<_, Error>((s.asked_by(&asker)?, s.now()));
    let (own, now) = board.call(read).await??;
    let is_told = |exchange: &&Exchange| {
        let version = exchange.answer.as_ref().map(|answer| answer.version);
        let id = short_id(&exchange.ask.id);
        let mut asks = asks.iter();
        is_decided(exchange) && asks.any(|told| told.id == id && told.answer_version == version)
    };
    let told = own.iter().filter(is_told);
    let told = told.map(|exchange| fetched(exchange, &now)).collect();
    let new = board.handed(&by, told);
    let new: Vec<_> = new.iter().map(|new| short_id(&new.ask)).collect();
    Ok(json_response(&json!({ "new": new })))
}

/// A session that the board is just ending would take the answer with it (ADR-0029).
fn not_while_it_ends(board: &Board, by: &Asker) -> Result<(), Refused> {
    if board.may_take(by) {
        return Ok(());
    }
    Err(Refused::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "busy",
        "the board is ending this session in the background: nothing was taken, try again",
    ))
}

fn told_problems(ask: &Versioned, problems: Option<&Problems>) -> Option<ToldProblems> {
    let Problems { ask_version, seen } = problems?;
    Some(ToldProblems {
        ask: ask.id.clone(),
        ask_version: *ask_version,
        count: seen.len(),
    })
}

/// A caller's inbox, and how the wait for it went.
struct Inbox {
    cursor: i64,
    /// Each with what is known to be wrong in its template.
    asks: Vec<(Exchange, Option<Problems>)>,
    /// Those of them that another session has put up.
    left: Vec<String>,
    /// Other roles for which there is something too, and nobody to hear it.
    unclaimed: Vec<String>,
    now: String,
    /// The caller among the listeners, if it had to wait.
    listener: Option<Listener>,
    /// Nothing new came.
    waited_out: bool,
}

async fn next_inbox(
    Shared { board, api, .. }: &Shared,
    by: &Asker,
    query: Option<&str>,
    headers: &HeaderMap,
) -> Result<Inbox, Refused> {
    let since = since(query)?;
    let until = Instant::now() + api.poll_wait;
    let mut waited_out = false;
    let mut listener = None;
    // Where the board stood as this call began, once that is known.
    let mut began = None;
    loop {
        let asked = by.clone();
        let read = move |s: &mut Store| {
            let mut asked = asked.clone();
            if let Some(began) = began {
                // The caller can't know of a session that has come since, and would take it for one that is gone.
                asked.from.there.extend(s.takers_since(began)?);
            }
            let mut cursor = s.owner_cursor(&asked)?;
            if let Some(since) = since {
                if !s.has_news(&asked, cursor, since)? {
                    if !waited_out {
                        return Ok(Err(s.page_cursor()?));
                    }
                    cursor = since;
                }
            }
            let (mut asks, mut left) = (Vec::new(), Vec::new());
            for ask in s.unsettled(&asked)? {
                let whose = s.whose(&ask.ask.id)?;
                if asked.from.session.is_some()
                    && !whose.is_some_and(|whose| asked.has_asked(&whose))
                {
                    left.push(ask.ask.id.clone());
                }
                let problems = s.problems(&ask.ask.id)?;
                asks.push((ask, problems));
            }
            let unclaimed = s.unclaimed(&asked)?;
            Ok(Ok(Inbox {
                cursor,
                asks,
                left,
                unclaimed,
                now: s.now(),
                listener: None,
                waited_out,
            }))
        };
        let board_at = match board.call(read).await?? {
            Ok(inbox) => return Ok(Inbox { listener, ..inbox }),
            Err(board_at) => board_at,
        };
        began.get_or_insert(board_at);
        listener.get_or_insert_with(|| board.listen(by));
        // What moved may be another role's ask: then the wait goes on.
        let left = until.saturating_duration_since(Instant::now());
        waited_out = !board.moved_from(board_at, left).await;
        // The token may have ended during the wait.
        api.asker(headers).await?;
    }
}

/// A reopened ask is in the inbox and waits for the owner. So does one that is there only because of its
/// template.
fn can_be_settled(Exchange { ask, answer }: &Exchange) -> bool {
    match answer {
        Some(answer) => kind(answer) != "reopened",
        None => is_removed(ask),
    }
}

fn is_removed(ask: &Versioned) -> bool {
    ask.doc.get("removedAt").is_some()
}

/// What the owner's page says of an answer once its role has got it. It shows no removal.
fn fetched(exchange: &Exchange, now: &str) -> Fetched {
    Fetched {
        ask: exchange.ask.id.clone(),
        version: said_at(exchange),
        at: now.into(),
    }
}

/// The version of what the owner has done last: of the answer, or of an ask that they have removed. Each counts for itself,
/// so that one is below zero: a session that has got an answer hasn't heard that the ask is gone.
fn said_at(Exchange { ask, answer }: &Exchange) -> i64 {
    let answer = answer.as_ref().map(|answer| answer.version);
    answer.unwrap_or(-ask.version)
}

fn inbox_entry(Exchange { ask, answer }: &Exchange, problems: Option<&Problems>) -> Value {
    let mut entry = match answer {
        Some(answer) => said(ask, answer, Detail::Brief),
        None if is_removed(ask) => json!({ "kind": "removed", "at": ask.doc["removedAt"] }),
        None => json!({ "kind": "problem" }),
    };
    entry["id"] = short_id(&ask.id).into();
    put_problems(&mut entry, ask, problems);
    if let Some(refs) = ask.doc.get("refs") {
        entry["refs"] = refs.clone();
    }
    entry
}

// ---- settle, relay and withdraw ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct SettleBody {
    id: String,
    /// Left out to acknowledge a removal.
    answer_version: Option<i64>,
    record: Option<String>,
}

async fn settle(
    State(Shared { board, .. }): State<Shared>,
    Call(by, body): Call<SettleBody>,
) -> Result<Response, Refused> {
    if short_id(&body.id).starts_with(PREFIX) {
        not_while_it_ends(&board, &by)?;
    }
    let settle = move |s: &mut Store| {
        let out = s.settle(&by, &body.id, body.answer_version, body.record.as_deref());
        or_answer(s, out.map(|locked| whole(&locked)))
    };
    board
        .call(settle)
        .await??
        .map(|reply| json_response(&reply))
}

/// What the owner said elsewhere (ADR-0021): the one call by which a role puts an answer on the board.
async fn relay(
    State(Shared { board, .. }): State<Shared>,
    Call(by, relayed): Call<Relayed>,
) -> Result<Response, Refused> {
    let relay = move |s: &mut Store| {
        let out = s.relay(&by, relayed.clone());
        or_answer(s, out.map(|locked| whole(&locked)))
    };
    board.call(relay).await??.map(|reply| json_response(&reply))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WithdrawBody {
    id: String,
    version: i64,
    reason: String,
}

async fn withdraw(
    State(Shared { board, .. }): State<Shared>,
    Call(by, body): Call<WithdrawBody>,
) -> Result<Response, Refused> {
    let withdraw = move |s: &mut Store| {
        let out = s.withdraw(&by, &body.id, body.version, &body.reason);
        or_answer(s, out.map(|taken| withdrawn_reply(&taken)))
    };
    board
        .call(withdraw)
        .await??
        .map(|reply| json_response(&reply))
}

fn withdrawn_reply(Exchange { ask, answer }: &Exchange) -> Value {
    // A draft is deleted at once, so no state of the board is left to name.
    let state = if ask.is_draft() { "gone" } else { "withdrawn" };
    let mut reply = json!({ "id": short_id(&ask.id), "version": ask.version, "state": state });
    put_answer(&mut reply, ask, answer.as_ref());
    reply
}

// ---- mine ----

/// The role's own asks without their texts; with `?id=<id>`, one ask whole; with `&file=<id>` after that,
/// a file that ask names.
async fn mine(
    State(Shared { board, .. }): State<Shared>,
    Extension(by): Extension<Asker>,
    RawQuery(query): RawQuery,
) -> Result<Response, Refused> {
    let (id, file) = match query.as_deref().filter(|q| !q.is_empty()) {
        None => (None, None),
        Some(q) => wanted(q).ok_or_else(|| {
            bad_query("the parameters are id=<the id of an ask>, and after it &file=<the 32 digits of a file's url>")
        })?,
    };
    if let (Some(id), Some(file)) = (id.clone(), file) {
        let read = move |s: &mut Store| s.readable_file(&by, &id, file);
        let file = board.call(read).await??;
        return file.map(blob_response).ok_or_else(|| {
            Refused::new(
                StatusCode::NOT_FOUND,
                "not_found",
                "this ask names no such file, or the board no longer has it",
            )
        });
    }
    let read = move |s: &mut Store| match &id {
        Some(id) => {
            let exchange = s.readable(&by, id)?;
            let mut reply = whole(&exchange);
            let problems = s.problems(&exchange.ask.id)?;
            put_problems(&mut reply, &exchange.ask, problems.as_ref());
            Ok(reply)
        }
        None => list(s, &by),
    };
    Ok(json_response(&board.call(read).await??))
}

/// What a query of `mine` asks for: an ask, and maybe one file of it.
fn wanted(query: &str) -> Option<(Option<String>, Option<BlobId>)> {
    let query = query.strip_prefix("id=")?;
    let (id, file) = match query.split_once("&file=") {
        Some((id, file)) => (id, Some(BlobId::parse(file)?)),
        None => (query, None),
    };
    let is_id = !id.is_empty() && id.bytes().all(|b| is_name_byte(b) || b == b':');
    is_id.then(|| (Some(id.to_owned()), file))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TakeBody {
    /// Left out for all of the role.
    id: Option<String>,
}

/// The calling session goes on in the place of another one.
async fn take(
    State(Shared { board, .. }): State<Shared>,
    Call(by, TakeBody { id }): Call<TakeBody>,
) -> Result<Response, Refused> {
    let take = move |s: &mut Store| {
        let taken = s.take(&by, id.as_deref())?;
        let mut is_any = id.is_some();
        for Exchange { ask, .. } in &taken {
            is_any |= s.was_taken(&ask.id)?;
        }
        // None may only mean that the other session has said its role in other words, or not at all.
        let others = match is_any {
            true => Vec::new(),
            false => s.of_others(&by)?,
        };
        Ok((taken, others))
    };
    let (taken, others) = board.call(take).await??;
    let yours = taken.iter().map(|Exchange { ask, answer }| {
        json!({
            "id": short_id(&ask.id),
            "question": ask.doc["question"],
            "state": state(ask, answer.as_ref()),
        })
    });
    let mut reply = json!({ "yours": yours.collect::<Value>() });
    if !others.is_empty() {
        let others = others.iter().map(|(id, role)| match role {
            Some(role) => json!({ "id": short_id(id), "role": role }),
            None => json!({ "id": short_id(id) }),
        });
        reply["others"] = others.collect();
        reply["if these are the ones"] =
            "take with that role, or by the id if there is none".into();
    }
    Ok(json_response(&reply))
}

fn list(store: &Store, by: &Asker) -> crate::Result<Value> {
    let topics = store.topics_of_others(by)?;
    let mut asks = Vec::new();
    for ask in store.seen_by(by)? {
        let answer = store.answer(&ask.id)?;
        let state = state(&ask, answer.as_ref());
        let refs = ask.doc.get("refs");
        let topic = refs.and_then(|r| r.get("topic")).and_then(Value::as_str);
        let mut entry = json!({
            "id": short_id(&ask.id),
            "version": ask.version,
            "state": state,
            "alsoAsked": topic.is_some_and(|topic| topics.contains(topic)),
        });
        if let Some(refs) = refs {
            entry["refs"] = refs.clone();
        }
        // "Later" is in no inbox, so what the owner wrote with it would reach nobody.
        if let Some(later) = answer.as_ref().filter(|_| state == "later") {
            put_trace(&mut entry, later);
            if let Some(note) = note(later) {
                entry["note"] = note.into();
            }
            put_prepared(&mut entry, later, Detail::Brief);
        }
        asks.push(entry);
    }
    let mut reply = json!({ "asks": asks });
    let others = store.with_another(by)?;
    if !others.is_empty() {
        // Their ids and no more: what the owner says to them is for that session (ADR-0026).
        reply["withAnotherSession"] = others.iter().map(|id| short_id(id)).collect();
        reply["if you go on in its place"] = "take".into();
    }
    Ok(reply)
}

// ---- what the calls have in common ----

/// An ask with its texts, and what the owner said to it.
fn whole(Exchange { ask, answer }: &Exchange) -> Value {
    let mut reply = json!({
        "id": short_id(&ask.id),
        "version": ask.version,
        "state": state(ask, answer.as_ref()),
        // As it can be pushed again.
        "ask": as_pushed(&ask.doc),
    });
    if let Some(template) = saved_in(ask) {
        reply["template"] = template;
    }
    put_answer(&mut reply, ask, answer.as_ref());
    reply
}

/// Name and version of the ask's template, if an agent has saved it: the ask itself has only the name.
fn saved_in(ask: &Versioned) -> Option<Value> {
    named_in(&ask.doc).filter(|template| template.get("version").is_some())
}

fn put_answer(reply: &mut Value, ask: &Versioned, answer: Option<&Versioned>) {
    if let Some(answer) = answer {
        reply["answer"] = said(ask, answer, Detail::Whole);
    }
}

/// What the owner's page has told of the ask's template.
fn put_problems(reply: &mut Value, ask: &Versioned, problems: Option<&Problems>) {
    if let Some(Problems { ask_version, seen }) = problems {
        reply["problems"] =
            json!({ "askVersion": ask_version, "template": named_in(&ask.doc), "seen": seen });
    }
}

/// How much of a template's data goes into a reply.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Detail {
    /// A list that is never cut says how big it is, and `mine` with the ask's id has it.
    Brief,
    Whole,
}

/// What a template made for this answer, and for which ask: the session that reads it is often not the
/// one that wrote the ask.
fn put_prepared(out: &mut Value, answer: &Versioned, detail: Detail) {
    let doc = &answer.doc;
    let words = text(doc, "words");
    let data = data(answer);
    if words.is_none() && data.is_none() {
        return;
    }
    if let Some(words) = words {
        out["words"] = words.into();
    }
    if let Some(data) = data {
        let size = data.to_string().len();
        // An answer that no longer counts is only looked up.
        let is_small = size <= INLINE_DATA_BYTES && doc.get("reopened").is_none();
        if is_small || detail == Detail::Whole {
            out["data"] = data.clone();
        } else {
            out["dataBytes"] = size.into();
        }
    }
    for field in ["askVersion", "template", "madeFor"] {
        if let Some(value) = doc.get(field) {
            out[field] = value.clone();
        }
    }
}

/// When an answer came, from where and how (ADR-0020). What isn't known is said, and not left out: nobody
/// should take an older answer for one that came from the page.
fn put_trace(out: &mut Value, answer: &Versioned) {
    for field in ["at", "auth"] {
        if let Some(value) = answer.doc.get(field) {
            out[field] = value.clone();
        }
    }
    let via = answer.doc.get("via").cloned();
    out["via"] = via.unwrap_or_else(|| json!({ "kind": "unknown" }));
}

/// What the owner said. A field that would be empty is left out, and so is `answerVersion` when there
/// is nothing to settle.
fn said(ask: &Versioned, answer: &Versioned, detail: Detail) -> Value {
    let doc = &answer.doc;
    let kind = kind(answer);
    let mut out = json!({ "kind": kind });
    if !matches!(kind, "later" | "reopened") {
        out["answerVersion"] = answer.version.into();
    }
    for field in ["choice", "choices", "record"] {
        if let Some(value) = doc.get(field).filter(|v| !v.is_null()) {
            out[field] = value.clone();
        }
    }
    put_trace(&mut out, answer);
    let can_be_settled = out.get("answerVersion").is_some() && ask.doc["status"] == "open";
    let confirm = match out["via"]["kind"].as_str() {
        Some("page" | "relayed") => None,
        Some("direct") => Some(CONFIRM_DIRECT),
        _ => Some(CONFIRM_UNKNOWN),
    };
    if let Some(confirm) = confirm.filter(|_| can_be_settled) {
        out["next"] = confirm.into();
    }
    if let Some(note) = note(answer) {
        out["note"] = note.into();
    }
    put_prepared(&mut out, answer, detail);
    // What the owner had written here before a relayed answer took its place (ADR-0021).
    if let Some(later) = doc.get("later").filter(|_| detail == Detail::Whole) {
        out["later"] = later.clone();
    }
    if kind != "later" && corrected_since(ask, answer) {
        out["corrected"] = true.into();
    } else if let Some(label) = label(ask, doc) {
        out["label"] = label.clone();
    } else if let Some(choices) = doc.get("choices").and_then(Value::as_array) {
        let label = |key| label(ask, &json!({ "choice": key })).cloned();
        out["labels"] = choices.iter().filter_map(label).collect();
    }
    out
}

fn kind(answer: &Versioned) -> &'static str {
    if answer.doc.get("reopened").is_some() {
        return "reopened";
    }
    let has_more =
        note(answer).is_some() || answer.doc.get("words").is_some() || data(answer).is_some();
    match text(&answer.doc, "choice") {
        Some("later") => "later",
        // Whatever comes with a choice can limit it.
        Some(_) if has_more => "choice_with_note",
        Some(_) => "choice",
        // An empty list is an answer too: none of them.
        None if answer.doc.get("choices").is_some() => "choices",
        None => "own_words",
    }
}

/// Where an ask stands, in one word: its status and, while it is open, what the owner said.
fn state<'a>(ask: &'a Versioned, answer: Option<&Versioned>) -> &'a str {
    match text(&ask.doc, "status").unwrap_or_default() {
        "open" => match answer.map(kind) {
            None => "open",
            Some(undecided @ ("later" | "reopened")) => undecided,
            Some(_) => "answered",
        },
        status => status,
    }
}

/// Whether the role has changed the ask since the owner answered it: then the text of the option may be
/// another one than the owner chose. A settle raises the version by one and a reopening by one more. An
/// answer from before `askVersion` existed can't tell.
fn corrected_since(ask: &Versioned, answer: &Versioned) -> bool {
    let by_the_board = if answer.doc.get("reopened").is_some() {
        2
    } else {
        i64::from(ask.doc.get("settledAt").is_some())
    };
    let answered = answer.doc.get("askVersion").and_then(Value::as_i64);
    answered.is_some_and(|answered| answered + by_the_board != ask.version)
}

fn label<'a>(ask: &'a Versioned, answer: &Value) -> Option<&'a Value> {
    let options = ask.doc.get("options").and_then(Value::as_array)?;
    let chosen = answer.get("choice")?;
    let chosen = options.iter().find(|o| o.get("key") == Some(chosen))?;
    chosen.get("label")
}

fn note(answer: &Versioned) -> Option<&str> {
    text(&answer.doc, "note").filter(|note| !note.is_empty())
}

/// A migrated one can be empty, and is none.
fn data(answer: &Versioned) -> Option<&Value> {
    let data = answer.doc.get("data");
    data.filter(|data| data.as_object().is_some_and(|fields| !fields.is_empty()))
}

fn text<'a>(doc: &'a Value, field: &str) -> Option<&'a str> {
    doc.get(field).and_then(Value::as_str)
}

/// A refusal because of the owner's answer brings that answer. It is read here because the reply needs the
/// ask it was given to, and the store may be another one a moment later.
fn or_answer<T>(store: &Store, out: crate::Result<T>) -> crate::Result<Result<T, Refused>> {
    let answer = match out {
        Ok(done) => return Ok(Ok(done)),
        Err(
            Error::AnswerMoved {
                current: ref answer,
                ..
            }
            | Error::Answered { ref answer, .. },
        ) => answer.clone(),
        Err(e) => return Err(e),
    };
    let ask = store.ask(&answer.id)?;
    let answer = ask.map(|ask| said(&ask, &answer, Detail::Whole));
    Ok(out.map_err(|e| Refused::from(e).with("answer", answer)))
}

pub(super) fn bad_query(message: &str) -> Refused {
    Refused::new(StatusCode::BAD_REQUEST, "bad_query", message)
}

pub(super) fn malformed(message: &str) -> Refused {
    Refused::new(StatusCode::BAD_REQUEST, "malformed", message)
}
