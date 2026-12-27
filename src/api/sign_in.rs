//! Signing in with the owner's key or a code from a signed-in browser, and out again (ADR-0011).

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::json;

use super::door::{bearer, end_cookie, log, set_cookie, signed_out};
use super::{from_json, json_response, Refused, Shared};
use crate::access::DeviceCode;

/// Whether there is a key to sign in with. Open to anybody: without one the form has to say how to
/// make it.
pub(super) async fn has_key(State(shared): State<Shared>) -> Result<Response, Refused> {
    let has_key = shared.api.door.ask(|access| access.has_owner_key()).await?;
    Ok(json_response(&json!({ "hasOwnerKey": has_key })))
}

/// `{"key": …}` or `{"code": …}`, never both.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum SignIn {
    Key(String),
    Code(String),
}

/// Every key that doesn't work gets the same reply, and so does every code. No limit on attempts: 256 random bits can't be
/// guessed, and a lockout would let any program on this computer lock the owner out.
pub(super) async fn sign_in(
    State(shared): State<Shared>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, Refused> {
    let shown: SignIn = from_json(&headers, &body).map_err(|refused| Refused {
        // The parser quotes what it stumbled over, and here that can be the key.
        message: r#"send {"key": "<the owner's key>"} or {"code": "<a device code>"} as application/json"#
            .into(),
        ..refused
    })?;
    let (how, code, message) = match &shown {
        SignIn::Key(_) => ("", "wrong_key", "this key doesn't work"),
        SignIn::Code(_) => (
            " with a device code",
            "wrong_code",
            "this code doesn't work, or no longer",
        ),
    };
    let door = &shared.api.door;
    let made = door
        .ask(move |access| {
            let made = match &shown {
                SignIn::Key(key) => access.sign_in(key)?,
                SignIn::Code(code) => access.sign_in_with_code(code)?,
            };
            made.map(|sign_in| Ok((sign_in, access.board_id()?)))
                .transpose()
        })
        .await?;
    let Some((sign_in, board_id)) = made else {
        door.log_refusal();
        return Err(Refused::new(StatusCode::UNAUTHORIZED, code, message));
    };
    log(format_args!("the owner signed in{how}"));
    shared.board.changed_beside();
    let cookie = set_cookie(&board_id, sign_in.reveal());
    let body = json_response(&json!({ "signIn": sign_in.reveal() }));
    Ok(([(header::SET_COOKIE, cookie)], body).into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SignOut {
    everywhere: bool,
}

/// The board forgets the sign-in, not only the page: a copy of it is worth nothing afterwards.
pub(super) async fn sign_out(
    State(shared): State<Shared>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, Refused> {
    let SignOut { everywhere } = from_json(&headers, &body)?;
    let sign_in = bearer(&headers).unwrap_or_default().to_owned();
    let board_id = shared
        .api
        .door
        .ask(move |access| {
            if everywhere {
                access.sign_out_everywhere()?;
            } else {
                access.sign_out(&sign_in)?;
            }
            access.board_id()
        })
        .await?;
    let scope = if everywhere { " everywhere" } else { "" };
    log(format_args!("the owner signed out{scope}"));
    let cookie = [(header::SET_COOKIE, end_cookie(&board_id))];
    Ok((StatusCode::NO_CONTENT, cookie).into_response())
}

/// Takes no fields. It is still JSON, which a page of another origin can't send.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoFields {}

/// The code goes to the page only; the page makes the link, because the board doesn't know the address
/// it is reached at.
pub(super) async fn device_code(
    State(shared): State<Shared>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, Refused> {
    let NoFields {} = from_json(&headers, &body)?;
    let sign_in = bearer(&headers).unwrap_or_default().to_owned();
    let made = shared
        .api
        .door
        .ask(move |access| access.new_device_code(&sign_in));
    let DeviceCode { code, expires_at } = made.await?.ok_or_else(signed_out)?;
    log(format_args!("the owner made a device code"));
    shared.board.changed_beside();
    let body = json!({ "code": code.reveal(), "expiresAt": expires_at });
    Ok(json_response(&body))
}

/// `made` is the count the page showed: a sign-in made since then stays to be told of.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Seen {
    made: i64,
}

pub(super) async fn seen(
    State(shared): State<Shared>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, Refused> {
    let Seen { made } = from_json(&headers, &body)?;
    let sign_in = bearer(&headers).unwrap_or_default().to_owned();
    let noted = shared
        .api
        .door
        .ask(move |access| access.note_seen(&sign_in, made));
    noted.await?;
    // For the other tabs of that browser.
    shared.board.changed_beside();
    Ok(StatusCode::NO_CONTENT)
}
