//! Who may pass. One check stands before the owner's routes, one before files and one before the agents'
//! calls, which get their role from it. The outside door asks all three for a key (ADR-0011), by
//! [`Door::holder`] or the keys file. The home door asks for none (ADR-0019): whoever says there that they
//! are an agent is taken for that role and kept from what is the owner's, everybody else is the owner. Which
//! door a request came in at is known by its port, never by the caller's address: behind Docker that is the
//! same for this computer and for the network.
//!
//! The keys file is opened for each question and nothing of it is kept, so a key that was replaced or
//! a token that was revoked stops at once, whichever process did it.

use std::fmt;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use serde_json::{json, Value};
use tokio::task::spawn_blocking;

use super::Refused;
use crate::access::{self, files_key, is_sign_in, Access, AccessError, Holder, News, SignIns};
use crate::model::{with_project, OwnerAuth, Role};

/// The files cookie's name, before the board's id. A cookie goes to every port of its host, so two
/// boards on one machine would otherwise overwrite each other's.
const COOKIE: &str = "keelboard_files_";
/// A refused key is written to the log at most this often.
const LOGGED_EVERY: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub struct Door {
    side: Side,
    data_dir: Arc<PathBuf>,
    refusals: Arc<Mutex<Refusals>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Outside,
    Home {
        /// Whether the board has the other door too, and the page something to say of it.
        outside_open: bool,
    },
}

#[derive(Default)]
struct Refusals {
    logged: Option<Instant>,
    since: u32,
}

/// What the owner's page gets with the board.
pub(super) struct Session {
    /// Null if nobody can sign in anywhere.
    pub sign_ins: Value,
    /// At home files need none.
    pub cookie: Option<HeaderValue>,
}

impl Door {
    /// The outside door: it asks for a key, one of those of the board in `data_dir`.
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self::on(Side::Outside, data_dir.into())
    }

    /// The home door, for a port that only this computer can reach.
    pub fn home(data_dir: impl Into<PathBuf>, outside_open: bool) -> Self {
        Self::on(Side::Home { outside_open }, data_dir.into())
    }

    fn on(side: Side, data_dir: PathBuf) -> Self {
        Door {
            side,
            data_dir: Arc::new(data_dir),
            refusals: Arc::default(),
        }
    }

    pub(crate) fn is_home(&self) -> bool {
        self.side != Side::Outside
    }

    /// Runs `f` on the keys as they are now, off the reactor: it may wait for a command's write.
    pub(super) async fn ask<T, F>(&self, f: F) -> Result<T, Refused>
    where
        F: FnOnce(&mut Access) -> access::Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let dir = Arc::clone(&self.data_dir);
        let asked = spawn_blocking(move || f(&mut Access::open(&dir)?)).await;
        Ok(asked.map_err(|e| Refused::internal(&e))??)
    }

    /// Whose key came with the request.
    async fn holder(&self, headers: &HeaderMap) -> Result<Option<Holder>, Refused> {
        let Some(key) = bearer(headers).map(str::to_owned) else {
            return Ok(None);
        };
        self.ask(move |access| access.holder(&key)).await
    }

    /// Passes a browser the owner has signed in with, and nobody else. At home, everybody but an agent that
    /// says so.
    pub(super) async fn owner(&self, headers: &HeaderMap) -> Result<OwnerAuth, Refused> {
        if self.is_home() {
            return match comes_as_agent(headers) {
                true => Err(not_owner()),
                false => Ok(OwnerAuth::Local),
            };
        }
        let holder = self.holder(headers).await?;
        if holder == Some(Holder::Browser) {
            return Ok(OwnerAuth::OwnerKey);
        }
        if bearer(headers).is_some() {
            self.log_refusal();
        }
        match holder {
            Some(Holder::Role(_)) => Err(not_owner()),
            _ => Err(signed_out()),
        }
    }

    /// Passes a role's token and says whose it is. At home the role's name is enough. In front of either stands the
    /// caller's project (ADR-0025).
    pub(super) async fn role(&self, headers: &HeaderMap) -> Result<Role, Refused> {
        if self.is_home() && bearer(headers).is_none() {
            return named_role(headers).ok_or_else(no_role);
        }
        let said = bearer(headers).map(with_project).transpose()?;
        let holder = match said {
            Some((project, key)) => {
                let key = key.to_owned();
                let holder = self.ask(move |access| access.holder(&key)).await?;
                holder.map(|holder| (project, holder))
            }
            None => None,
        };
        let holder = match holder {
            Some((project, Holder::Role(role))) => return Ok(role.of(project)),
            other => other,
        };
        if bearer(headers).is_some() {
            self.log_refusal();
        }
        Err(match holder {
            Some(_) => Refused::new(
                StatusCode::FORBIDDEN,
                "not_a_role",
                "only a role token can do this, not the owner's key or sign-in",
            ),
            None => Refused::new(
                StatusCode::UNAUTHORIZED,
                "no_token",
                "send a role token that is still valid: keelboard role-token <role> makes one",
            ),
        })
    }

    /// As [`Door::owner`], for a file. An `<img>` sends no header, so here the cookie is enough.
    pub(super) async fn files(&self, headers: &HeaderMap) -> Result<(), Refused> {
        if self.is_home() || bearer(headers).is_some() {
            return self.owner(headers).await.map(drop);
        }
        // Each one: another port of this host can plant a cookie of the same name beside ours.
        let keys = files_cookies(headers);
        if keys.is_empty() {
            return Err(signed_out());
        }
        let opens = move |access: &mut Access| {
            for key in &keys {
                if access.opens_files(key)? {
                    return Ok(true);
                }
            }
            Ok(false)
        };
        match self.ask(opens).await? {
            true => Ok(()),
            false => Err(signed_out()),
        }
    }

    /// Whether the sign-in that `key` belongs to hasn't ended: for a frame, which can send neither.
    pub(super) async fn opens_files(&self, key: String) -> Result<bool, Refused> {
        self.ask(move |access| access.opens_files(&key)).await
    }

    /// Sign-ins ever made, for a page that shows them.
    pub(super) async fn sign_ins_made(&self) -> Result<Option<i64>, Refused> {
        if let Side::Home {
            outside_open: false,
        } = self.side
        {
            return Ok(None);
        }
        self.ask(|access| access.sign_ins_made()).await.map(Some)
    }

    /// Checks the caller again and says what goes with the board.
    pub(super) async fn session(&self, headers: &HeaderMap) -> Result<Session, Refused> {
        self.owner(headers).await?;
        if let Side::Home { outside_open } = self.side {
            let sign_ins = match outside_open {
                true => {
                    let known =
                        |access: &mut Access| Ok((access.sign_ins()?, access.news_at_home()?));
                    let (sign_ins, news) = self.ask(known).await?;
                    shown(&sign_ins, &news)
                }
                false => Value::Null,
            };
            let cookie = None;
            return Ok(Session { sign_ins, cookie });
        }
        let sign_in = bearer(headers).unwrap_or_default().to_owned();
        let session = self.ask(move |access| {
            let Some(news) = access.news(&sign_in)? else {
                return Ok(None);
            };
            Ok(Some(Session {
                sign_ins: shown(&access.sign_ins()?, &news),
                cookie: Some(set_cookie(&access.board_id()?, &sign_in)),
            }))
        });
        session.await?.ok_or_else(signed_out)
    }

    /// Without the key, and seldom: anybody who reaches the port can cause it.
    pub(super) fn log_refusal(&self) {
        let mut refusals = self.refusals.lock().unwrap_or_else(PoisonError::into_inner);
        refusals.since = refusals.since.saturating_add(1);
        if refusals
            .logged
            .is_some_and(|at| at.elapsed() < LOGGED_EVERY)
        {
            return;
        }
        log(format_args!(
            "refused a wrong or ended key ({} since the last such line)",
            refusals.since
        ));
        *refusals = Refusals {
            logged: Some(Instant::now()),
            since: 0,
        };
    }
}

/// Not `println!`, which panics when nobody reads the log any more: a stranger can cause a line here.
pub(super) fn log(line: fmt::Arguments) {
    let _ = writeln!(io::stdout(), "keelboard: {line}");
}

/// `signIns` of the page (ADR-0009).
fn shown(sign_ins: &SignIns, news: &News) -> Value {
    let code = news.code.as_ref();
    json!({
        "count": sign_ins.count,
        "latest": sign_ins.latest,
        "made": news.made,
        "unseen": news.unseen,
        "lastMade": news.last_made,
        "code": code.map(|code| json!({ "expiresAt": code.expires_at, "used": code.used })),
    })
}

fn not_owner() -> Refused {
    Refused::new(
        StatusCode::FORBIDDEN,
        "not_owner",
        "an agent can't do this, only the owner on the board's page",
    )
}

/// It doesn't repeat what was sent: that may be a token pasted by mistake.
fn no_role() -> Refused {
    Refused::new(
        StatusCode::UNAUTHORIZED,
        "no_role",
        "say which role this is, with KEELBOARD_ROLE_NAME or Authorization: Role <name>: up to 32 lower-case letters, digits and -, starting with a letter, and not `owner`. In front of it can stand its project: Role <project>:<name>",
    )
}

/// The owner gave the token out for a role of this board's project, and it opens nothing more than that.
pub(super) fn other_project() -> Refused {
    Refused::new(
        StatusCode::FORBIDDEN,
        "other_project",
        "at this door a token is for the board's own project. Leave out the project in front of it",
    )
}

pub(super) fn signed_out() -> Refused {
    Refused::new(
        StatusCode::UNAUTHORIZED,
        "signed_out",
        "sign in with the owner's key first",
    )
}

impl From<AccessError> for Refused {
    fn from(e: AccessError) -> Self {
        // Reworded: the errors name the file, and a caller without a key gets this too.
        match &e {
            AccessError::Busy(_) => Self::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "busy",
                "another program holds the keys: nothing was changed, try again",
            ),
            AccessError::DiskFull => Self::new(
                StatusCode::INSUFFICIENT_STORAGE,
                "disk_full",
                "the volume is full: nothing was changed",
            ),
            _ => Self::internal(&e),
        }
    }
}

/// The key in the one `Authorization: Bearer <key>`; two of them are none.
pub(super) fn bearer(headers: &HeaderMap) -> Option<&str> {
    authorized(headers, "bearer")
}

/// The name in the one `Authorization: Role <name>`, or `Role <project>:<name>`.
fn named_role(headers: &HeaderMap) -> Option<Role> {
    let (project, name) = with_project(authorized(headers, "role")?).ok()?;
    Some(Role::new(name).ok()?.of(project))
}

fn authorized<'a>(headers: &'a HeaderMap, scheme: &str) -> Option<&'a str> {
    let mut all = headers.get_all(header::AUTHORIZATION).iter();
    let (Some(only), None) = (all.next(), all.next()) else {
        return None;
    };
    let (said, what) = scheme_of(only)?;
    said.eq_ignore_ascii_case(scheme).then_some(what)
}

fn scheme_of(authorization: &HeaderValue) -> Option<(&str, &str)> {
    authorization.to_str().ok()?.split_once(' ')
}

/// The page at home sends no `Authorization`, and one from before the board had two doors its sign-in.
/// Whoever sends another is an agent, also if what it says is no role: with an unset variable in a script it
/// is `Role` or `Bearer` alone. It is a slip that this has to stop. An agent that wants to can leave it out.
fn comes_as_agent(headers: &HeaderMap) -> bool {
    let mut all = headers.get_all(header::AUTHORIZATION).iter();
    all.any(|said| !scheme_of(said).is_some_and(|(_, what)| is_sign_in(what)))
}

fn files_cookies(headers: &HeaderMap) -> Vec<String> {
    let lines = headers.get_all(header::COOKIE).iter();
    lines
        .filter_map(|line| line.to_str().ok())
        .flat_map(|line| line.split(';'))
        .filter_map(|cookie| cookie.trim().split_once('='))
        .filter(|(name, _)| name.starts_with(COOKIE))
        .map(|(_, key)| key.to_owned())
        .collect()
}

/// It ends with the browser's session; the next page load sets it again.
pub(super) fn set_cookie(board_id: &str, sign_in: &str) -> HeaderValue {
    cookie(board_id, files_key(sign_in).reveal(), "")
}

pub(super) fn end_cookie(board_id: &str) -> HeaderValue {
    cookie(board_id, "", "; Max-Age=0")
}

fn cookie(board_id: &str, value: &str, more: &str) -> HeaderValue {
    let line = format!("{COOKIE}{board_id}={value}; Path=/_blob; HttpOnly; SameSite=Strict{more}");
    let mut line = HeaderValue::try_from(line).expect("ids and keys are hex");
    line.set_sensitive(true);
    line
}
