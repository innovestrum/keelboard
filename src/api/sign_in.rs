//! Signing in with the owner's key, and out again (ADR-0011).

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::json;

use super::door::{bearer, end_cookie, log, set_cookie};
use super::{from_json, json_response, Refused, Shared};

/// Whether there is a key to sign in with. Open to anybody: without one the form has to say how to
/// make it.
pub(super) async fn has_key(State(shared): State<Shared>) -> Result<Response, Refused> {
    let has_key = shared.api.door.ask(|access| access.has_owner_key()).await?;
    Ok(json_response(&json!({ "hasOwnerKey": has_key })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SignIn {
    key: String,
}

/// Every key that doesn't work gets the same reply. No limit on attempts: 256 random bits can't be
/// guessed, and a lockout would let any program on this computer lock the owner out.
pub(super) async fn sign_in(
    State(shared): State<Shared>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, Refused> {
    let SignIn { key } = from_json(&headers, &body).map_err(|refused| Refused {
        // The parser quotes what it stumbled over, and here that can be the key.
        message: r#"send {"key": "<the owner's key>"} as application/json"#.into(),
        ..refused
    })?;
    let door = &shared.api.door;
    let made = door
        .ask(move |access| match access.sign_in(&key)? {
            Some(sign_in) => Ok(Some((sign_in, access.board_id()?))),
            None => Ok(None),
        })
        .await?;
    let Some((sign_in, board_id)) = made else {
        door.log_refusal();
        return Err(Refused::new(
            StatusCode::UNAUTHORIZED,
            "wrong_key",
            "this key doesn't work",
        ));
    };
    log(format_args!("the owner signed in"));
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
