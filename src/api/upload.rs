//! A push that brings files (ADR-0014): its first line is the JSON of the call, which says how many bytes
//! each file takes, and then come the bytes. It has a content type of its own, which no page of another
//! origin can send without a preflight, as with JSON.
//!
//! Such a body is a thousand times what any other call sends, so it isn't read before its caller is known:
//! the token is checked on the headers, and again once the files are in. No more than [`MAX_AT_ONCE`] of
//! them are in memory; the next one waits with its bytes unread. A refusal goes out at once, while the
//! client may still be sending, and [`discard`] takes what still comes: closing on it would reset the
//! connection, and the client would never hear why.

use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::{FromRequest, Request};
use axum::http::{HeaderMap, StatusCode};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use tokio::sync::OwnedSemaphorePermit;
use tokio::task::spawn_blocking;
use tokio::time::timeout;

use super::agent::{call_of, caller, malformed, Call};
use super::{in_time, is_of_type, next_bytes, Api, Refused, Shared, MAX_AGENT_BYTES};
use crate::blobs::{is_inline, stored_type, Upload};
use crate::error::Error;

pub(crate) const CONTENT_TYPE: &str = "application/vnd.keelboard.push";
/// Pushes whose files are in memory at the same time.
pub(crate) const MAX_AT_ONCE: usize = 2;
/// Each file is a sync to disk of its own: 100 of them took 5 s in a container on a Mac.
const MAX_FILES: usize = 100;

pub(super) fn brings_files(headers: &HeaderMap) -> bool {
    is_of_type(headers, CONTENT_TYPE)
}

/// A call that files can come with.
pub(super) trait Brings: DeserializeOwned {
    /// How long its first line may be.
    const MAX_LINE: usize = MAX_AGENT_BYTES;

    /// Its files, in the order in which their bytes follow.
    fn uploads(&self) -> &[Announced];
}

/// A file as the first line announces it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Announced {
    #[serde(rename = "type")]
    declared_type: String,
    size: u64,
}

/// The files of a push, and the place in memory they take until it is saved.
#[derive(Default)]
pub(super) struct Files {
    pub uploads: Vec<Upload>,
    _place: Option<OwnedSemaphorePermit>,
}

impl Files {
    /// Puts the bytes on the disk before the store is locked for the push: each file is synced, and with
    /// many of them the health check would run out of time.
    async fn stage(mut self, shared: &Shared) -> Result<Self, Refused> {
        let Some(dir) = shared.board.call(|store| Ok(store.staging())).await?? else {
            return Ok(self);
        };
        let staged = spawn_blocking(move || {
            let mut files = self.uploads.iter_mut();
            files.try_for_each(|file| file.stage(&dir)).map(|()| self)
        });
        let staged = staged.await.map_err(|e| Refused::internal(&e))?;
        staged.map_err(|e| Error::from(e).into())
    }

    /// The ones the page will only offer as a download, by the names the ask has for them.
    pub fn downloads(&self) -> Vec<String> {
        let files = self.uploads.iter().enumerate();
        files
            .filter(|(_, file)| !is_inline(stored_type(&file.declared_type)))
            .map(|(n, _)| format!("upload:{n}"))
            .collect()
    }
}

/// A call that came with files or as plain JSON. `what` it is, for the refusal of one that announces files and brings
/// none.
pub(super) async fn received<T: Brings>(
    request: Request,
    shared: &Shared,
    what: &str,
) -> Result<(Call<T>, Files), Refused> {
    if brings_files(request.headers()) {
        return receive(request, shared).await;
    }
    let call: Call<T> = Call::from_request(request, shared).await?;
    if !call.1.uploads().is_empty() {
        return Err(malformed(&format!(
            "uploads: {what} with files is Content-Type: {CONTENT_TYPE}, this JSON on its first line and then the bytes"
        )));
    }
    Ok((call, Files::default()))
}

/// The call and its files, for a caller whose token was good before the first byte and is after the last.
async fn receive<T: Brings>(
    request: Request,
    shared: &Shared,
) -> Result<(Call<T>, Files), Refused> {
    let (mut parts, body) = request.into_parts();
    let mut incoming = Incoming {
        body,
        held: Bytes::new(),
    };
    let received = async {
        caller(&mut parts, shared).await?;
        read(&mut incoming, shared).await
    };
    let (call, files) = match received.await {
        Ok(received) => received,
        Err(refused) => {
            // A client that was too slow has had its time.
            if refused.status != StatusCode::REQUEST_TIMEOUT {
                discard(incoming.body, &shared.api);
            }
            return Err(refused);
        }
    };
    let files = files.stage(shared).await?;
    // Last, because staging takes a while too.
    let by = shared.api.asker(&parts.headers).await?;
    Ok((Call(by, call), files))
}

async fn read<T: Brings>(incoming: &mut Incoming, shared: &Shared) -> Result<(T, Files), Refused> {
    // For each step, so a client that has to wait for a place still has all of it for the bytes.
    let within = shared.api.body_timeout;
    let call: T = call_of(&in_time(within, incoming.line(T::MAX_LINE)).await?)?;
    check(call.uploads(), shared.api.max_push)?;
    let place = timeout(within, Arc::clone(&shared.board.pushes).acquire_owned()).await;
    let place = place.map_err(|_| {
        Refused::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "busy",
            "the board is taking in the files of other calls: not saved, try again",
        )
    })?;
    let place = place.map_err(|e| Refused::internal(&e))?;
    let uploads = in_time(within, incoming.files(call.uploads())).await?;
    let files = Files {
        uploads,
        _place: Some(place),
    };
    Ok((call, files))
}

/// What the first line announces, before any of it is read.
fn check(files: &[Announced], max: u64) -> Result<(), Refused> {
    let too_big = |message: String, limit: u64| {
        Refused::new(StatusCode::PAYLOAD_TOO_LARGE, "uploads_too_big", message).with("limit", limit)
    };
    if files.len() > MAX_FILES {
        let message = format!("{} files, one call takes at most {MAX_FILES}", files.len());
        return Err(too_big(message, MAX_FILES as u64));
    }
    if let Some(n) = files.iter().position(|file| file.size == 0) {
        return Err(malformed(&format!("uploads: file {n} is empty")));
    }
    let size = files.iter().fold(0_u64, |n, f| n.saturating_add(f.size));
    if size > max {
        let message = format!("the files take {size} bytes, one call takes at most {max}");
        return Err(too_big(message, max));
    }
    Ok(())
}

/// Reads on what a refused client still sends and throws it away, for as long and as much as a push may
/// take. A client that sends more and doesn't listen meanwhile finds the connection closed.
pub(super) fn discard(mut body: Body, api: &Api) {
    let mut left = api.max_push.saturating_add(MAX_AGENT_BYTES as u64);
    let within = api.body_timeout;
    tokio::spawn(timeout(within, async move {
        while let Ok(Some(data)) = next_bytes(&mut body).await {
            left = left.saturating_sub(data.len() as u64);
            if left == 0 {
                break;
            }
        }
    }));
}

/// A body read piece by piece.
struct Incoming {
    body: Body,
    /// Came with the piece before and belongs to the next one.
    held: Bytes,
}

impl Incoming {
    async fn next(&mut self) -> Result<Option<Bytes>, Refused> {
        if self.held.is_empty() {
            return next_bytes(&mut self.body).await;
        }
        Ok(Some(std::mem::take(&mut self.held)))
    }

    /// Up to the first line break, or the end.
    async fn line(&mut self, limit: usize) -> Result<Vec<u8>, Refused> {
        let mut line = Vec::new();
        while let Some(mut data) = self.next().await? {
            let end = data.iter().position(|b| *b == b'\n');
            if line.len() + end.unwrap_or(data.len()) > limit {
                return Err(Refused::new(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "too_big",
                    format!("the first line is over {limit} bytes"),
                ));
            }
            let Some(end) = end else {
                line.extend_from_slice(&data);
                continue;
            };
            self.held = data.split_off(end + 1);
            line.extend_from_slice(&data[..end]);
            break;
        }
        Ok(line)
    }

    /// The files, if exactly their bytes come and nothing after them.
    async fn files(&mut self, announced: &[Announced]) -> Result<Vec<Upload>, Refused> {
        let mut files = Vec::new();
        for (
            n,
            Announced {
                declared_type,
                size,
            },
        ) in announced.iter().enumerate()
        {
            files.push(Upload::new(
                declared_type.clone(),
                self.file(n, *size).await?,
            ));
        }
        match self.next().await? {
            None => Ok(files),
            Some(_) => Err(malformed("the body goes on after the last file")),
        }
    }

    async fn file(&mut self, n: usize, size: u64) -> Result<Vec<u8>, Refused> {
        let size = usize::try_from(size).map_err(|e| Refused::internal(&e))?;
        // All at once: growing would copy it, and need room for both. It isn't filled until bytes come.
        let mut file = Vec::with_capacity(size);
        while file.len() < size {
            let Some(mut data) = self.next().await? else {
                return Err(malformed(&format!(
                    "the body ends after {} of the {size} bytes of file {n}",
                    file.len()
                )));
            };
            self.held = data.split_off(data.len().min(size - file.len()));
            file.extend_from_slice(&data);
        }
        Ok(file)
    }
}
