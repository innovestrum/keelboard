//! The HTTP surface: routes, and the Host/Origin guard in front of every one of them.
//!
//! Guard threat model. It must stop a web page the owner visits from reaching the board through his
//! browser: DNS rebinding (a foreign name resolving to 127.0.0.1 arrives with a foreign `Host`) and
//! cross-site requests (a foreign `Origin`, or `Origin: null` from a sandboxed frame or a file).
//! It lets through any client that sends no `Origin` (CLI, `wget`, MCP clients), and any `Origin`
//! whose host is allowed whatever its port: a reverse proxy in front may rewrite `Host`, and telling
//! callers apart is the job of the door (`api::Door`), not this guard's.
//! At the home door (ADR-0019), which asks for no key, it also has to stop a tunnel or a proxy that was
//! pointed there by mistake: by the name it was called at, or by the headers it adds. It lets through a
//! proxy that rewrites `Host` and adds none, and a program elsewhere that writes `Host: localhost`, if the
//! port was published to its network.
//! One route has only the `Host` half of it, because the page that calls it has no origin: the frame of
//! a template (`api::frame`). It is for reading only, and its address is a secret.

use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant as Moment, SystemTime, UNIX_EPOCH};

use axum::extract::{Path, Request, State};
use axum::http::{header, HeaderMap, HeaderName, Method, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use thiserror::Error;
use tokio::sync::{watch, Mutex, Semaphore};
use tokio::task::JoinError;
use tokio::time::{sleep, timeout, Instant};

use crate::api::{self, Api, Frames, Needs, MAX_PUSHES};
use crate::asker::{Asker, Whose};
use crate::backup::Health;
use crate::blobs::{self, Blob, BlobId};
use crate::listening::{End, Fetched, Heard, Listening, Patience, ToldProblems};
use crate::page;
use crate::store::Store;
use crate::wake::Waker;

mod range;
use range::Wanted;

/// The store shared by every request. Callers queue on an async lock, so waiting holds no thread;
/// the call itself runs on the blocking pool, so a slow SQLite write never stalls the reactor.
#[derive(Clone)]
pub struct Board {
    store: Arc<Mutex<Option<Store>>>,
    signals: Arc<watch::Sender<Signals>>,
    /// One for each push whose files may be in memory at once, whichever door it came in at.
    pub(crate) pushes: Arc<Semaphore>,
    /// Only a board on the owner's own computer has one.
    waker: Option<Arc<Waker>>,
}

/// What a waiting poll wakes on.
struct Signals {
    /// The page's cursor after the last store call.
    seq: i64,
    /// Goes up with every sign-in, code for a device, notice seen and change of `backups` or `listening`,
    /// none of which moves the cursor. It starts at the time, so a page never takes the count of the
    /// process before for this one's.
    beside: i64,
    backups: Health,
    listening: Listening,
    stopping: bool,
}

/// How long [`Board::call`] tries a call that meets another process's write lock, SQLite's
/// own default wait, and the pause between two tries.
const BUSY_WAIT: Duration = Duration::from_secs(5);
const BUSY_PAUSE: Duration = Duration::from_millis(50);
/// How often a waiting page looks whether a listener has stayed away: nothing wakes it for that.
const LOOK_AGAIN: Duration = Duration::from_secs(1);

#[derive(Debug, Error)]
pub enum CallError {
    /// The process is stopping and the store has been taken to close it.
    #[error("the store is closed")]
    Closed,
    #[error("store call did not finish: {0}")]
    Task(#[from] JoinError),
}

impl Board {
    pub fn new(store: Store) -> Self {
        store
            .fail_when_busy()
            .expect("SQLite sets a busy timeout on any open connection");
        // A cursor that can't be read now only makes the first poll answer at once.
        let seq = store.page_cursor().unwrap_or_default();
        let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH);
        let signals = Signals {
            seq,
            beside: since_epoch.map_or(0, |t| i64::try_from(t.as_millis()).unwrap_or_default()),
            backups: Health::default(),
            listening: Listening::new(Moment::now(), Patience::default()),
            stopping: false,
        };
        Board {
            store: Arc::new(Mutex::new(Some(store))),
            signals: Arc::new(watch::Sender::new(signals)),
            pushes: Arc::new(Semaphore::new(MAX_PUSHES)),
            waker: None,
        }
    }

    pub(crate) fn with_waker(self, waker: Option<Arc<Waker>>) -> Self {
        Board { waker, ..self }
    }

    pub(crate) fn shared_waker(&self) -> Option<Arc<Waker>> {
        self.waker.clone()
    }

    pub(crate) fn waker(&self) -> Option<&Waker> {
        self.waker.as_deref()
    }

    /// The same board, just started, with another patience for its listeners.
    pub fn with_patience(self, patience: Patience) -> Self {
        self.signals
            .send_modify(|s| s.listening = Listening::new(Moment::now(), patience));
        self
    }

    /// Runs `f` with the store locked, then wakes the polls if it moved the cursor. The lock moves
    /// into the blocking task, so a call whose request was dropped still holds the store until it
    /// finishes, and `idle` waits for it. It doesn't wait for SQLite's write lock: a write that
    /// meets another process fails as busy, so writes go through [`Board::call`].
    pub async fn call_once<T, F>(&self, f: F) -> Result<T, CallError>
    where
        F: FnOnce(&mut Store) -> T + Send + 'static,
        T: Send + 'static,
    {
        let mut guard = Arc::clone(&self.store).lock_owned().await;
        let signals = Arc::clone(&self.signals);
        tokio::task::spawn_blocking(move || {
            guard.as_mut().map(|store| {
                let out = f(store);
                announce(store, &signals);
                out
            })
        })
        .await?
        .ok_or(CallError::Closed)
    }

    /// What a route uses: `call_once`, tried again while another process, such as an export, holds
    /// SQLite's write lock. The store is free between tries, so health checks and polls go on while
    /// a write waits.
    pub async fn call<T, F>(&self, f: F) -> Result<crate::Result<T>, CallError>
    where
        F: Fn(&mut Store) -> crate::Result<T> + Send + Sync + 'static,
        T: Send + 'static,
    {
        let f = Arc::new(f);
        let deadline = Instant::now() + BUSY_WAIT;
        loop {
            let f = Arc::clone(&f);
            match self.call_once(move |store| f(store)).await? {
                Err(e) if e.is_busy() && Instant::now() < deadline => sleep(BUSY_PAUSE).await,
                out => return Ok(out),
            }
        }
    }

    /// Resolves once the cursor is another one than `since`, at once if it already is, or when `limit`
    /// is over or the board stops. It compares with the last cursor announced rather than wait for the
    /// next announcement, so a change that came before this call isn't missed. False once there is
    /// nothing more to wait for: the limit is over, or the board stops.
    pub async fn moved_from(&self, since: i64, limit: Duration) -> bool {
        self.wait(limit, |s| s.seq != since).await
    }

    /// The same for the owner's page, which also shows who has signed in, whether the backups work and
    /// whether an agent listens: wakes too once one of these is another one than at `beside`.
    pub(crate) async fn moved_or_changed_beside(
        &self,
        since: i64,
        beside: i64,
        limit: Duration,
    ) -> bool {
        let until = Instant::now() + limit;
        loop {
            self.beside();
            let left = until.saturating_duration_since(Instant::now());
            let moved = self.wait(left.min(LOOK_AGAIN), |s| {
                s.seq != since || s.beside != beside
            });
            if moved.await {
                return true;
            }
            if left.is_zero() || self.signals.borrow().stopping {
                return false;
            }
        }
    }

    /// Where everything beside the cursor stands.
    pub(crate) fn beside(&self) -> i64 {
        let is_other = self.waker().is_some_and(Waker::sees_change);
        self.listeners(|listening| listening.changed(Moment::now()) || is_other);
        self.signals.borrow().beside
    }

    /// Wakes the pages if `change` says that they have something new to show.
    fn listeners(&self, change: impl FnOnce(&mut Listening) -> bool) {
        self.signals.send_if_modified(|s| {
            let changed = change(&mut s.listening);
            s.beside += i64::from(changed);
            changed
        });
    }

    /// An agent asks for its answers, and has just said which sessions there are.
    pub(crate) fn has_called(&self, by: &Asker) {
        self.listeners(|listening| {
            listening.forget_gone(by);
            false
        });
    }

    /// Counts the caller among the listeners until what it gets is dropped.
    pub(crate) fn listen(&self, by: &Asker) -> Listener {
        self.listeners(|listening| {
            listening.begin(by);
            listening.changed(Moment::now())
        });
        Listener {
            board: self.clone(),
            by: by.clone(),
            how: End::Gone,
        }
    }

    pub(crate) fn fetched(&self, by: &Asker, answers: Vec<Fetched>) {
        self.has_taken(by, &answers);
        self.listeners(|listening| listening.fetched(by, answers));
    }

    /// Notes that a hook hands these on, or that an agent has read one by its id, and returns those that the session
    /// hadn't got before.
    pub(crate) fn handed(&self, by: &Asker, mut answers: Vec<Fetched>) -> Vec<Fetched> {
        self.listeners(|listening| {
            listening.handed(by, &mut answers);
            !answers.is_empty()
        });
        answers.retain(|answer| !self.was_woken_with(by, &answer.ask, answer.version));
        self.has_taken(by, &answers);
        answers
    }

    fn has_taken(&self, by: &Asker, answers: &[Fetched]) {
        if let Some(waker) = self.waker() {
            let answers = answers.iter().map(|one| (&*one.ask, one.version));
            waker.took(by.from.session.as_ref(), answers);
        }
    }

    /// Whether a hook may take an answer for its session now, or is to try again in a moment.
    pub(crate) fn may_take(&self, by: &Asker) -> bool {
        self.waker()
            .is_none_or(|waker| waker.may_take(by.from.session.as_ref()))
    }

    pub(crate) fn has_fetched(&self, by: &Asker, ask: &str, version: i64) -> bool {
        self.has_read(by, ask, version) || self.was_woken_with(by, ask, version)
    }

    /// The same, without a wake: that says only that there is an answer.
    pub(crate) fn has_read(&self, by: &Asker, ask: &str, version: i64) -> bool {
        let signals = self.signals.borrow();
        signals.listening.has_fetched(by, ask, version)
    }

    fn was_woken_with(&self, by: &Asker, ask: &str, version: i64) -> bool {
        let session = by.from.session.as_ref();
        self.waker()
            .is_some_and(|waker| waker.has_given(session, ask, version))
    }

    /// Notes what an inbox reply holds. No page shows it, so none is woken.
    pub(crate) fn told_problems(&self, by: &Asker, problems: Vec<ToldProblems>) {
        self.listeners(|listening| {
            listening.told_problems(by, problems);
            false
        });
    }

    pub(crate) fn are_new(&self, by: &Asker, problems: &ToldProblems) -> bool {
        self.signals.borrow().listening.are_new(by, problems)
    }

    /// The same for what sessions that are gone have left.
    pub(crate) fn told_left(&self, by: &Asker, left: Vec<String>) {
        self.listeners(|listening| {
            listening.told_left(by, left);
            false
        });
    }

    pub(crate) fn is_new_left(&self, by: &Asker, id: &String) -> bool {
        self.signals.borrow().listening.is_new_left(by, id)
    }

    pub(crate) fn heard(&self, ask: &Whose) -> Heard {
        self.signals.borrow().listening.heard(ask, Moment::now())
    }

    pub(crate) fn fetched_at(&self, ask: &str, version: i64) -> Option<String> {
        let signals = self.signals.borrow();
        let at = signals.listening.fetched_at(ask, version);
        at.map(Into::into)
    }

    /// The page has something new to show that moves no cursor.
    pub(crate) fn changed_beside(&self) {
        self.signals.send_modify(|s| s.beside += 1);
    }

    /// How the backups stood after the last round. Costs nothing, so a page may ask as often as it likes.
    pub fn backups(&self) -> Health {
        self.signals.borrow().backups.clone()
    }

    pub fn set_backups(&self, health: Health) {
        self.signals.send_if_modified(|s| {
            let changed = s.backups != health;
            s.beside += i64::from(changed);
            s.backups = health;
            changed
        });
    }

    async fn wait(&self, limit: Duration, moved: impl Fn(&Signals) -> bool) -> bool {
        let mut signals = self.signals.subscribe();
        let moved = signals.wait_for(|s| s.stopping || moved(s));
        let moved = timeout(limit, moved).await;
        moved.is_ok_and(|signals| signals.is_ok_and(|s| !s.stopping))
    }

    /// Ends every `moved_from`, now and later: an open poll would hold the stop for the whole drain.
    pub fn end_waits(&self) {
        self.signals.send_modify(|s| s.stopping = true);
    }

    /// Resolves once no call holds the store.
    pub async fn idle(&self) {
        drop(self.store.lock().await);
    }

    /// Takes the store out to close it; later calls get `Closed`. `None` while a call still holds it.
    pub fn take(&self) -> Option<Store> {
        self.store.try_lock().ok()?.take()
    }
}

/// A waiting `inbox`. A client that hangs up drops its request, and this with it.
pub(crate) struct Listener {
    board: Board,
    by: Asker,
    how: End,
}

impl Listener {
    /// The listener calls again at once: nothing new came, or it only peeked.
    pub fn end_quietly(mut self) {
        self.how = End::Quiet;
    }

    /// The board has learned of sessions that came during the wait.
    pub fn goes_on_as(&mut self, by: Asker) {
        if self.by != by {
            self.board.listeners(|listening| {
                listening.knows(&by);
                true
            });
            self.by = by;
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.board.listeners(|listening| {
            let now = Moment::now();
            listening.end(&self.by, self.how, now);
            listening.changed(now)
        });
    }
}

/// Runs before the store is released, so no reader sees a cursor that isn't announced yet.
fn announce(store: &Store, signals: &watch::Sender<Signals>) {
    // Unreadable now, it is announced by the next call; a poll re-reads the board after its wait anyway.
    let Ok(seq) = store.page_cursor() else { return };
    signals.send_if_modified(|s| std::mem::replace(&mut s.seq, seq) != seq);
}

/// The names a request may address the board by: the loopback ones and, at the outside door,
/// `KEELBOARD_ALLOWED_HOSTS`.
#[derive(Clone, Debug)]
pub struct HostPolicy {
    names: Arc<[String]>,
    is_home: bool,
}

pub(crate) const LOOPBACK: [&str; 3] = ["localhost", "127.0.0.1", "::1"];

impl HostPolicy {
    pub fn new(extra: &[String]) -> Self {
        let names = LOOPBACK.iter().map(|n| (*n).to_owned());
        HostPolicy {
            names: names.chain(extra.iter().cloned()).collect(),
            is_home: false,
        }
    }

    fn home() -> Self {
        HostPolicy {
            is_home: true,
            ..Self::new(&[])
        }
    }

    /// `authority` is `host[:port]` as a `Host` header or a URI carries it.
    fn allows(&self, authority: &str) -> bool {
        host_of(authority).is_some_and(|h| self.names.iter().any(|n| n.eq_ignore_ascii_case(h)))
    }
}

/// The host part of `host[:port]` or `[v6][:port]`, without a trailing root dot.
fn host_of(authority: &str) -> Option<&str> {
    let host = if let Some(rest) = authority.strip_prefix('[') {
        let (v6, after) = rest.split_once(']')?;
        if !(after.is_empty() || port_ok(after.strip_prefix(':')?)) {
            return None;
        }
        v6
    } else {
        match authority.rsplit_once(':') {
            Some((h, port)) if port_ok(port) => h,
            Some(_) => return None,
            None => authority,
        }
    };
    let host = host.strip_suffix('.').unwrap_or(host);
    (!host.is_empty()).then_some(host)
}

fn port_ok(port: &str) -> bool {
    !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit())
}

/// The authority of an `http` or `https` origin; `null` and every other scheme have none.
fn origin_authority(origin: &str) -> Option<&str> {
    let rest = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))?;
    (!rest.contains(['/', '?', '#', '@'])).then_some(rest)
}

#[derive(Debug, PartialEq, Eq)]
enum Refusal {
    Host,
    Origin,
}

/// For a person who opens the home door from elsewhere, or finds out that others can.
const NOT_HOME: &str = "host not allowed

This is the door of a keelboard for its own computer, http://127.0.0.1 or http://localhost. It asks for no key.
If you see this from another device, or through a tunnel or a proxy, that door is open to more than its computer.
Close it: publish the port on 127.0.0.1 only, and point the tunnel at the outside door, which asks for a key:
https://github.com/innovestrum/keelboard/blob/main/docs/run.md#let-other-devices-in
";

impl Refusal {
    fn reply(self, policy: &HostPolicy) -> Response {
        let (status, why) = match self {
            Refusal::Host if policy.is_home => (StatusCode::MISDIRECTED_REQUEST, NOT_HOME),
            Refusal::Host => (StatusCode::MISDIRECTED_REQUEST, "host not allowed\n"),
            Refusal::Origin => (StatusCode::FORBIDDEN, "origin not allowed\n"),
        };
        // As on every other reply where a file could be.
        (status, inert(), why).into_response()
    }
}

/// What proxies and tunnels add, each by its own habit.
const PROXIED: [&str; 5] = [
    "forwarded",
    "via",
    "x-forwarded-for",
    "x-forwarded-host",
    "x-real-ip",
];

/// Exactly one `Host`, allowed, and the URI's authority too when the request names one. At home also nothing
/// that came through a proxy.
fn check_host(policy: &HostPolicy, headers: &HeaderMap, uri: &Uri) -> Result<(), Refusal> {
    if policy.is_home && PROXIED.iter().any(|name| headers.contains_key(*name)) {
        return Err(Refusal::Host);
    }
    let mut hosts = headers.get_all(header::HOST).iter();
    let host = match (hosts.next(), hosts.next()) {
        (Some(h), None) => h.to_str().map_err(|_| Refusal::Host)?,
        _ => return Err(Refusal::Host),
    };
    let uri_ok = uri.authority().is_none_or(|a| policy.allows(a.as_str()));
    if policy.allows(host) && uri_ok {
        Ok(())
    } else {
        Err(Refusal::Host)
    }
}

/// The same, and at most one `Origin`, its host allowed.
fn check(policy: &HostPolicy, headers: &HeaderMap, uri: &Uri) -> Result<(), Refusal> {
    check_host(policy, headers, uri)?;
    let mut origins = headers.get_all(header::ORIGIN).iter();
    match (origins.next(), origins.next()) {
        (None, _) => Ok(()),
        (Some(o), None) => {
            let authority = o.to_str().ok().and_then(origin_authority);
            match authority {
                Some(a) if policy.allows(a) => Ok(()),
                _ => Err(Refusal::Origin),
            }
        }
        (Some(_), Some(_)) => Err(Refusal::Origin),
    }
}

async fn guard(State(policy): State<HostPolicy>, request: Request, next: Next) -> Response {
    match check(&policy, request.headers(), request.uri()) {
        Ok(()) => next.run(request).await,
        Err(refusal) => refusal.reply(&policy),
    }
}

async fn guard_host(State(policy): State<HostPolicy>, request: Request, next: Next) -> Response {
    match check_host(&policy, request.headers(), request.uri()) {
        Ok(()) => next.run(request).await,
        Err(refusal) => refusal.reply(&policy),
    }
}

/// `200 ok` once SQLite answers, `503` otherwise: what the container's `HEALTHCHECK` polls.
async fn health(State(board): State<Board>) -> Response {
    match board.call_once(|s| s.ping()).await {
        Ok(Ok(())) => (StatusCode::OK, "ok\n").into_response(),
        _ => (StatusCode::SERVICE_UNAVAILABLE, "store unavailable\n").into_response(),
    }
}

/// A blob as the page loads it, or the part of it that a player asks for.
async fn blob(
    State(board): State<Board>,
    Path(id): Path<String>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    match BlobId::parse(&id) {
        Some(id) => stored_file(&board, id, &method, &headers).await,
        None => no_such_blob(),
    }
}

pub(crate) fn no_such_blob() -> Response {
    (StatusCode::NOT_FOUND, "no such blob\n").into_response()
}

pub(crate) async fn stored_file(
    board: &Board,
    id: BlobId,
    method: &Method,
    headers: &HeaderMap,
) -> Response {
    let range = range::asked(method, headers);
    // Size and bytes under one lock, so nothing can delete the file in between.
    let read = move |s: &mut Store| {
        let Some(meta) = s.blob_info(id)? else {
            return Ok(None);
        };
        let size = meta.size;
        Ok(match range::wanted(range.as_deref(), size) {
            Wanted::Whole => s.blob_part(meta, 0..size)?.map(whole_response),
            Wanted::Part(part) => s
                .blob_part(meta, part.clone())?
                .map(|blob| part_response(blob, &part)),
            Wanted::Outside => Some(outside_response(size)),
        })
    };
    match board.call(read).await {
        Ok(Ok(Some(response))) => response,
        Ok(Ok(None)) => no_such_blob(),
        Ok(Err(e)) => {
            eprintln!("keelboard: blob {id}: {e}");
            (StatusCode::INTERNAL_SERVER_ERROR, "blob unreadable\n").into_response()
        }
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "store unavailable\n").into_response(),
    }
}

fn whole_response(blob: Blob) -> Response {
    ([(header::ACCEPT_RANGES, "bytes")], blob_response(blob)).into_response()
}

fn part_response(blob: Blob, part: &Range<u64>) -> Response {
    let (first, last, size) = (part.start, part.end - 1, blob.meta.size);
    let place = format!("bytes {first}-{last}/{size}");
    let headers = [(header::CONTENT_RANGE, place)];
    (StatusCode::PARTIAL_CONTENT, headers, whole_response(blob)).into_response()
}

fn outside_response(size: u64) -> Response {
    let headers = [(header::CONTENT_RANGE, format!("bytes */{size}"))];
    let why = "the range is outside the file\n";
    (StatusCode::RANGE_NOT_SATISFIABLE, headers, why).into_response()
}

/// Nothing in a blob may run: the type is one the store allows inline or a download, the browser may not
/// sniff another, and opened on its own it gets no origin.
pub(crate) fn blob_response(blob: Blob) -> Response {
    let disposition = if blobs::is_inline(&blob.meta.content_type) {
        "inline"
    } else {
        "attachment"
    };
    let headers = [
        (header::CONTENT_TYPE, blob.meta.content_type),
        (header::CONTENT_DISPOSITION, disposition.to_owned()),
    ];
    (inert(), headers, blob.bytes).into_response()
}

pub(crate) fn inert() -> [(HeaderName, &'static str); 2] {
    [
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; sandbox",
        ),
    ]
}

/// The board as one door shows it. Every route, the fallback included, sits behind the guard. `policy` is for
/// the outside door: at home (`api.door`) only this computer's own names count.
pub fn router(board: Board, policy: HostPolicy, api: Api) -> Router {
    let is_home = api.door.is_home();
    let policy = if is_home { HostPolicy::home() } else { policy };
    let files = Router::new()
        .route("/_blob/{id}", get(blob))
        .with_state(board.clone());
    // Its refusals too, the sign-in's among them.
    let files = api::guarded(files, Needs::SignInOrCookie, &api).layer(middleware::map_response(
        |reply: Response| async { (inert(), reply).into_response() },
    ));
    let frames = Frames::default();
    let framed = api::frame_routes(board.clone(), &api, frames.clone())
        .layer(middleware::from_fn_with_state(policy.clone(), guard_host));
    // Open to anybody: the health check, and the page, which holds no board data and has the form.
    Router::new()
        .route("/healthz", get(health))
        .with_state(board.clone())
        .merge(page::routes(api.language, is_home))
        .merge(files)
        .nest("/api", api::routes(board, api, frames))
        .layer(middleware::from_fn_with_state(policy, guard))
        .merge(framed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn policy() -> HostPolicy {
        HostPolicy::new(&["mac.tailnet.ts.net".into()])
    }

    fn headers(pairs: &[(header::HeaderName, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.append(k, HeaderValue::from_str(v).unwrap());
        }
        h
    }

    #[test]
    fn host_forms() {
        let p = policy();
        for ok in [
            "localhost",
            "LOCALHOST:8080",
            "localhost.",
            "127.0.0.1:1",
            "[::1]:8080",
            "[::1]",
        ] {
            assert!(p.allows(ok), "{ok}");
        }
        assert!(p.allows("Mac.Tailnet.ts.net:443"));
        for bad in [
            "",
            ":80",
            "evil.example",
            "localhost.evil.example",
            "localhost:x",
            "[::1]x",
            "127.0.0.2",
        ] {
            assert!(!p.allows(bad), "{bad}");
        }
    }

    #[test]
    fn origin_forms() {
        let p = policy();
        let uri = Uri::from_static("/healthz");
        let with = |o: &str| {
            check(
                &p,
                &headers(&[(header::HOST, "localhost"), (header::ORIGIN, o)]),
                &uri,
            )
        };
        assert_eq!(with("http://localhost:8080"), Ok(()));
        assert_eq!(with("https://mac.tailnet.ts.net"), Ok(()));
        for bad in [
            "null",
            "file://",
            "ws://localhost",
            "http://evil.example",
            "http://localhost@evil.example",
            "http://localhost/x",
        ] {
            assert_eq!(with(bad), Err(Refusal::Origin), "{bad}");
        }
    }

    #[test]
    fn duplicate_or_missing_headers_refused() {
        let p = policy();
        let uri = Uri::from_static("/");
        assert_eq!(check(&p, &HeaderMap::new(), &uri), Err(Refusal::Host));
        let two_hosts = headers(&[(header::HOST, "localhost"), (header::HOST, "evil.example")]);
        assert_eq!(check(&p, &two_hosts, &uri), Err(Refusal::Host));
        let two_origins = headers(&[
            (header::HOST, "localhost"),
            (header::ORIGIN, "http://localhost"),
            (header::ORIGIN, "http://localhost"),
        ]);
        assert_eq!(check(&p, &two_origins, &uri), Err(Refusal::Origin));
    }

    #[test]
    fn absolute_uri_authority_is_checked_too() {
        let p = policy();
        let h = headers(&[(header::HOST, "localhost")]);
        assert_eq!(
            check(&p, &h, &Uri::from_static("http://evil.example/healthz")),
            Err(Refusal::Host)
        );
        assert_eq!(
            check(&p, &h, &Uri::from_static("http://localhost/healthz")),
            Ok(())
        );
    }
}
