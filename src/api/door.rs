//! Who may pass (ADR-0011). One check stands before the owner's routes, one before files and one before
//! the agents' calls, which get their role from it. All three ask [`Door::holder`] or the keys file.
//!
//! The keys file is opened for each question and nothing of it is kept, so a key that was replaced or
//! a token that was revoked stops at once, whichever process did it.

use std::fmt;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use tokio::task::spawn_blocking;

use super::Refused;
use crate::access::{self, files_key, Access, AccessError, Holder, News, SignIns};
use crate::model::{OwnerAuth, Role};

/// The files cookie's name, before the board's id. A cookie goes to every port of its host, so two
/// boards on one machine would otherwise overwrite each other's.
const COOKIE: &str = "keelboard_files_";
/// A refused key is written to the log at most this often.
const LOGGED_EVERY: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub struct Door {
    data_dir: Arc<PathBuf>,
    refusals: Arc<Mutex<Refusals>>,
}

#[derive(Default)]
struct Refusals {
    logged: Option<Instant>,
    since: u32,
}

/// What a signed-in browser gets with the board.
pub(super) struct Session {
    pub sign_ins: SignIns,
    pub news: News,
    pub cookie: HeaderValue,
}

impl Door {
    /// The keys are those of the board in `data_dir`.
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Door {
            data_dir: Arc::new(data_dir.into()),
            refusals: Arc::default(),
        }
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

    /// Passes a browser the owner has signed in with, and nobody else.
    pub(super) async fn owner(&self, headers: &HeaderMap) -> Result<OwnerAuth, Refused> {
        let holder = self.holder(headers).await?;
        if holder == Some(Holder::Browser) {
            return Ok(OwnerAuth::OwnerKey);
        }
        if bearer(headers).is_some() {
            self.log_refusal();
        }
        match holder {
            Some(Holder::Role(_)) => Err(Refused::new(
                StatusCode::FORBIDDEN,
                "not_owner",
                "a role token can't do this, only the signed-in owner",
            )),
            _ => Err(signed_out()),
        }
    }

    /// Passes a role's token and says whose it is.
    pub(super) async fn role(&self, headers: &HeaderMap) -> Result<Role, Refused> {
        let holder = self.holder(headers).await?;
        if let Some(Holder::Role(role)) = holder {
            return Ok(role);
        }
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
        if bearer(headers).is_some() {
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

    /// Checks the caller again and says what goes with the board.
    pub(super) async fn session(&self, headers: &HeaderMap) -> Result<Session, Refused> {
        self.owner(headers).await?;
        let sign_in = bearer(headers).unwrap_or_default().to_owned();
        let session = self.ask(move |access| {
            let Some(news) = access.news(&sign_in)? else {
                return Ok(None);
            };
            Ok(Some(Session {
                sign_ins: access.sign_ins()?,
                news,
                cookie: set_cookie(&access.board_id()?, &sign_in),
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
    let mut all = headers.get_all(header::AUTHORIZATION).iter();
    let (Some(only), None) = (all.next(), all.next()) else {
        return None;
    };
    let (scheme, key) = only.to_str().ok()?.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then_some(key)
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
