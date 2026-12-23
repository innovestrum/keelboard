//! The frame in which the owner's browser runs the template of an ask (ADR-0017): code that an agent wrote.
//!
//! Threat model. A template may be careless or hostile. It must not reach the sign-in, the page around it,
//! another ask or another address. So the browser is told to give it no origin (`sandbox`, here and on the
//! `<iframe>`), and without one it gets neither the page's storage nor the files cookie, and `/api` and
//! `/_blob` refuse it. What it may read hangs on its address instead, a random key for one ask in one version
//! and one sign-in, that opens this ask's document and files and nothing else. What it sends to the page is
//! the page's to check. Not stopped: false text in its own frame, and after a press in it a text on the owner's
//! clipboard. A browser that doesn't know `Connection-Allowlist` leaves four ways out: a call by WebRTC,
//! `preconnect`, a name looked up by `dns-prefetch`, and the connection for an address that the frame then
//! isn't let go to.

use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::door::bearer;
use super::{from_json, json_response, kind_of, Api, Door, Refused, Shared};
use crate::access::files_key;
use crate::blobs::{refs_in, BlobId};
use crate::http::{inert, no_such_blob, stored_file, Board};
use crate::store::{Store, MAX_ANSWER_DATA_BYTES, MAX_WORDS_CHARS};

/// Far more than one owner has open. The page asks for a new key whenever it opens an ask.
const MAX_KEYS: usize = 256;
/// In a function of their own, so that no name in them is in the way of a template's.
const SCRIPT: &str = concat!(
    "(() => {",
    include_str!("../page/frame.js"),
    include_str!("../page/parts.js"),
    "})();"
);
const STYLE: &str = concat!(
    include_str!("../page/frame.css"),
    include_str!("../page/parts.css")
);
/// The fields of an ask that its template gets, beside `id`, `version` and `data`.
const TEXTS: [&str; 4] = ["title", "question", "options", "recommended"];

/// What a key opens.
#[derive(Clone, PartialEq)]
struct Frame {
    ask: String,
    created_at: String,
    version: i64,
    /// Shows the `files` of the ask, not its template.
    files: bool,
    /// Of the sign-in that asked for it, and it ends with that.
    files_key: String,
    /// How the browser addresses this board: a proxy in front may have rewritten `Host`.
    origin: String,
}

/// In memory only. A key is 128 random bits, like the id of a file.
#[derive(Clone, Default)]
pub(crate) struct Frames(Arc<Mutex<VecDeque<(BlobId, Frame)>>>);

impl Frames {
    /// The same frame keeps its key, so a page that is loaded again and again uses up none.
    fn key_of(&self, frame: Frame) -> std::io::Result<BlobId> {
        let mut keys = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((key, _)) = keys.iter().find(|(_, known)| *known == frame) {
            return Ok(*key);
        }
        if keys.len() == MAX_KEYS {
            keys.pop_front();
        }
        let key = BlobId::random()?;
        keys.push_back((key, frame));
        Ok(key)
    }

    fn at(&self, key: &str) -> Option<Frame> {
        let key = BlobId::parse(key)?;
        let keys = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let found = keys.iter().find(|(known, _)| *known == key);
        found.map(|(_, frame)| frame.clone())
    }
}

/// The ask the page shows, as in an answer to it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct FrameBody {
    #[serde(rename = "for")]
    for_created_at: String,
    ask_version: i64,
    #[serde(default)]
    files: bool,
}

/// `POST /api/asks/{id}/frame`, by the owner's page: the address for its `<iframe>`, and whether the code in
/// it is ours.
pub(super) async fn open(
    State(Shared { board, frames, .. }): State<Shared>,
    Path(ask): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, Refused> {
    let body: FrameBody = from_json(&headers, &body)?;
    // The guard has checked that it names this board.
    let origin = headers.get(header::ORIGIN).and_then(|o| o.to_str().ok());
    let Some(origin) = origin else {
        let why = "a browser says with a POST where the page is from, and the frame needs that";
        return Err(Refused::new(StatusCode::BAD_REQUEST, "malformed", why));
    };
    let sign_in = bearer(&headers).unwrap_or_default();
    let frame = Frame {
        ask,
        created_at: body.for_created_at,
        version: body.ask_version,
        files: body.files,
        files_key: files_key(sign_in).reveal().to_owned(),
        origin: origin.to_owned(),
    };
    let wanted = frame.clone();
    let is_ours = move |store: &mut Store| {
        let (ask, _) = framed(store, &wanted)?;
        Ok(store.is_framed_by_ours(&ask, wanted.files))
    };
    let ours = board.call(is_ours).await??;
    let key = frames.key_of(frame).map_err(|e| Refused::internal(&e))?;
    Ok(json_response(
        &json!({ "url": format!("/_frame/{key}/"), "ours": ours }),
    ))
}

fn framed<'a>(store: &'a Store, frame: &Frame) -> crate::Result<(Value, &'a str)> {
    let (id, created, version) = (&frame.ask, &frame.created_at, frame.version);
    if frame.files {
        store.framed_files(id, created, version)
    } else {
        store.framed(id, created, version)
    }
}

#[derive(Clone)]
pub(crate) struct Stage {
    board: Board,
    door: Door,
    frames: Frames,
}

impl Stage {
    /// The frame that `key` opens now: its sign-in may have ended, and its ask may be another one.
    async fn enter(&self, key: &str) -> Option<(Frame, Value, String)> {
        let frame = self.open(key).await?;
        let wanted = frame.clone();
        let read = move |store: &mut Store| {
            framed(store, &wanted).map(|(ask, html)| (ask, html.to_owned()))
        };
        let (ask, html) = self.board.call(read).await.ok()?.ok()?;
        Some((frame, ask, html))
    }

    async fn open(&self, key: &str) -> Option<Frame> {
        let frame = self.frames.at(key)?;
        let opens = self.door.opens_files(frame.files_key.clone()).await;
        opens.ok()?.then_some(frame)
    }

    /// A player asks for a clip in many parts, each through here.
    async fn shows(&self, key: &str, id: BlobId) -> Option<bool> {
        let frame = self.open(key).await?;
        let read = move |store: &mut Store| {
            let (ask, created, version) = (&frame.ask, &frame.created_at, frame.version);
            if frame.files {
                return store.is_framed_file(ask, created, version, id);
            }
            let (ask, _) = store.framed(ask, created, version)?;
            let mut files = HashSet::new();
            refs_in(&ask["data"], &mut files);
            Ok(files.contains(&id))
        };
        self.board.call(read).await.ok()?.ok()
    }
}

/// For the frame itself, which has no origin: any page may ask, but only with the key.
pub(crate) fn routes(board: Board, api: &Api, frames: Frames) -> Router {
    Router::new()
        .route("/_frame/{key}/", get(document))
        .route("/_frame/{key}/{file}", get(file))
        .with_state(Stage {
            board,
            door: api.door.clone(),
            frames,
        })
}

async fn document(State(stage): State<Stage>, Path(key): Path<String>) -> Response {
    let Some((frame, ask, html)) = stage.enter(&key).await else {
        return (StatusCode::NOT_FOUND, common(), inert(), "no such frame\n").into_response();
    };
    let base = format!("{}/_frame/{key}/", frame.origin);
    let mut given = given(&frame, &ask, &base);
    given["kinds"] = kinds(&stage, ask, base.clone()).await;
    let headers = [
        (header::CONTENT_TYPE, "text/html; charset=utf-8".to_owned()),
        (
            header::CONTENT_SECURITY_POLICY,
            policy(&frame.origin, &base),
        ),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_owned()),
    ];
    // Without a process of its own a template that hangs takes the page along, and every later one.
    let apart = [
        ("document-isolation-policy", "isolate-and-credentialless"),
        ("connection-allowlist", "(response-origin)"),
    ];
    let page = page_of(&html, &given);
    (common(), headers, apart, page).into_response()
}

/// A file that the ask's `data` names. The frame can't send a cookie.
async fn file(
    State(stage): State<Stage>,
    Path((key, id)): Path<(String, String)>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    let found = match BlobId::parse(&id) {
        Some(id) => stage.shows(&key, id).await.unwrap_or(false).then_some(id),
        None => None,
    };
    let mut response = match found {
        Some(id) => stored_file(&stage.board, id, &method, &headers).await,
        None => no_such_blob(),
    };
    // A template reads it with `fetch` or on a canvas. Whoever has the key may read it anyway.
    let anybody = HeaderValue::from_static("*");
    response
        .headers_mut()
        .insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, anybody);
    (common(), inert(), response).into_response()
}

/// What each file in `data` is, by its address in the frame: a browser can't tell from the address, nor
/// a missing file from one that it can't show. Without it a part goes by what loads.
async fn kinds(stage: &Stage, ask: Value, base: String) -> Value {
    let read = move |store: &mut Store| {
        let mut files = HashSet::new();
        refs_in(&ask["data"], &mut files);
        let kinds = files
            .into_iter()
            .map(|id| Ok((format!("{base}{id}"), kind_of(store, id)?.into())));
        kinds.collect::<crate::Result<Map<String, Value>>>()
    };
    let known = stage.board.call(read).await.ok().and_then(Result::ok);
    known.unwrap_or_default().into()
}

/// The address is a secret, and nothing here may outlive its key.
fn common() -> [(header::HeaderName, &'static str); 2] {
    [
        (header::CACHE_CONTROL, "no-store"),
        (header::REFERRER_POLICY, "no-referrer"),
    ]
}

/// Code from the file itself, pictures and data from this frame's own address, nothing else. `sandbox` stands
/// here too, for an address that is opened by itself.
fn policy(origin: &str, base: &str) -> String {
    format!(
        "default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval' blob:; style-src 'unsafe-inline'; \
         img-src {base} data: blob:; media-src {base} data: blob:; connect-src {base} data: blob:; \
         font-src data:; worker-src blob:; base-uri 'none'; form-action 'none'; \
         frame-ancestors {origin}; sandbox allow-scripts allow-forms"
    )
}

/// What stands ready for the template before its first line: the ask, with addresses that work in the frame.
fn given(frame: &Frame, ask: &Value, base: &str) -> Value {
    let mut shown: Map<String, Value> = TEXTS
        .iter()
        .filter_map(|&name| Some((name.to_owned(), ask.get(name)?.clone())))
        .collect();
    shown.insert("id".into(), frame.ask.as_str().into());
    shown.insert("version".into(), frame.version.into());
    shown.entry("options").or_insert_with(|| json!([]));
    let data = ask
        .get("data")
        .map_or_else(|| json!({}), |data| at_base(data, base));
    shown.insert("data".into(), data);
    json!({
        "ask": shown,
        "files": base,
        "limits": { "words": MAX_WORDS_CHARS, "data": MAX_ANSWER_DATA_BYTES },
    })
}

/// `/_blob/<id>` becomes the address of the same file in the frame.
fn at_base(data: &Value, base: &str) -> Value {
    match data {
        Value::String(text) => match BlobId::from_url(text) {
            Some(id) => format!("{base}{id}").into(),
            None => data.clone(),
        },
        Value::Array(items) => items.iter().map(|item| at_base(item, base)).collect(),
        Value::Object(fields) => {
            let fields = fields.iter();
            let moved = fields.map(|(name, value)| (name.clone(), at_base(value, base)));
            Value::Object(moved.collect())
        }
        _ => data.clone(),
    }
}

/// The template's file behind what is ours. `data-lines` counts our lines, so that an error can name the one
/// in the author's own file.
fn page_of(html: &str, given: &Value) -> String {
    let before = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <style>{STYLE}</style>"
    );
    let after = format!("<script>{SCRIPT}</script></head><body>\n");
    let lines = before.matches('\n').count() + after.matches('\n').count();
    // `</script>` in a text of the ask would end it.
    let given = given.to_string().replace('<', "\\u003c");
    format!(
        "{before}<script type=\"application/json\" id=\"keelboard-given\" data-lines=\"{lines}\">\
         {given}</script>{after}{html}"
    )
}
