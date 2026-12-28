//! Whether a session that the board has woken stands still where it needs the owner (#224). Below an open ask the page
//! says that anyway. But an agent often settles its ask first and then does the work, and nothing on the page is about
//! it any more when it stops at a permission. So the board looks after each session for an hour after its last answer,
//! and beyond that as long as it is at work or waits for the owner.
//!
//! It is written down with the wakes, before the session is started, so the next board goes on with it.

use std::collections::HashMap;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::{lock, How, Waker};
use crate::session::{Place, Session};
use crate::store::Owed;

/// The board ends one of the app within this time. Until then, and if it can't, the app doesn't go on with it.
const ENDS_WITHIN_MS: u64 = 15_000;

/// A session that the board has woken.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Followed {
    /// What it was woken with, and what it has got since. The last one is what it is at.
    pub asks: Vec<Owed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stands: Option<Stands>,
}

impl Followed {
    pub fn is_ended(&self) -> bool {
        self.stands.as_ref().is_some_and(|stands| stands.is_ended)
    }
}

/// It waits for the owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Stands {
    /// In milliseconds since 1970.
    since: u64,
    /// The board has ended it there: nothing but its being opened again tells that the owner was there.
    is_ended: bool,
    /// The owner wants to hear no more of it.
    is_seen: bool,
}

/// For the page, which knows the ask.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Stopped {
    pub session: String,
    /// The title of the session, if somebody has given it one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub ask: String,
    /// To be opened in the desktop app, and not in a terminal.
    pub app: bool,
    pub since: u64,
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| {
        u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
    })
}

impl Waker {
    /// From now on, and returns what was known of it before.
    pub(super) fn follow(&self, session: &str, asks: Vec<Owed>) -> Option<Followed> {
        let one = Followed { asks, stands: None };
        lock(&self.kept).followed.insert(session.to_owned(), one)
    }

    /// It wasn't woken after all.
    pub(super) fn follow_as_before(&self, session: &str, before: Option<Followed>) {
        let mut kept = lock(&self.kept);
        match before {
            Some(before) => kept.followed.insert(session.to_owned(), before),
            None => kept.followed.remove(session),
        };
    }

    /// It has got more to do by itself, and may stop at that.
    pub(super) fn follow_on(&self, session: &str, new: Vec<Owed>) {
        if let Some(one) = lock(&self.kept).followed.get_mut(session) {
            one.asks.extend(new);
        }
        if let Some(woken) = lock(&self.woken).get_mut(session) {
            (woken.from, woken.looked) = (Instant::now(), 0);
            // Its next look may be the last one of an hour.
            self.news.notify_one();
        }
    }

    pub(super) fn stands(&self, session: &str) -> bool {
        let kept = lock(&self.kept);
        let one = kept.followed.get(session);
        one.is_some_and(|one| one.stands.is_some())
    }

    /// Takes in how it was at the last look. True if that is news.
    pub(super) fn note_stand(&self, session: &str, how: How, is_gone: bool) -> bool {
        let is_waiting = matches!(how, How::NeedsOwner | How::EndedForOwner);
        if let Some(woken) = lock(&self.woken).get_mut(session) {
            if woken.waits && !is_waiting {
                // The owner was there. It may need them again in a moment.
                (woken.from, woken.looked) = (Instant::now(), 0);
            }
            woken.waits = is_waiting;
        }
        let mut kept = lock(&self.kept);
        let Some(one) = kept.followed.get_mut(session) else {
            return false;
        };
        let before = one.stands.clone();
        one.stands = is_waiting.then(|| Stands {
            is_ended: how == How::EndedForOwner,
            ..before.clone().unwrap_or(Stands {
                since: now(),
                is_ended: false,
                is_seen: false,
            })
        });
        let is_new = one.stands != before;
        if is_gone || matches!(how, How::Ended | How::Cannot(_)) {
            kept.followed.remove(session);
        }
        is_new
    }

    /// Those that wait for the owner now, but for the ones in `asking`, whose question is on the board.
    pub(super) fn stopped(
        &self,
        known: &HashMap<String, Session>,
        asking: &[&str],
    ) -> Vec<Stopped> {
        let mut kept = lock(&self.kept);
        // Opened in the app, and something was written there: the owner has been there.
        kept.followed.retain(|session, one| {
            let own = known.get(session);
            !one.is_ended() || own.is_some_and(|own| own.is_copy || own.is_untouched)
        });
        let stopped = kept.followed.iter().filter_map(|(session, one)| {
            let stands = one.stands.as_ref().filter(|stands| !stands.is_seen)?;
            let own = known.get(session)?;
            let is_there = kept.copies.contains(session)
                && now().saturating_sub(stands.since) > ENDS_WITHIN_MS;
            let is_app = own.again.as_ref()?.place == Place::App;
            Some(Stopped {
                session: session.clone(),
                name: own.name.clone(),
                ask: one.asks.last()?.ask.clone(),
                app: is_app && !is_there,
                since: stands.since,
            })
        });
        let mut stopped: Vec<_> = stopped
            .filter(|one| !asking.contains(&&*one.session))
            .collect();
        stopped.sort_by_key(|one| one.since);
        stopped
    }

    /// The owner has put this one away. If it stops once more, that is another one.
    pub fn put_away(&self, session: &str, since: u64) {
        let mut kept = lock(&self.kept);
        let one = kept.followed.get_mut(session);
        let stands = one.and_then(|one| one.stands.as_mut());
        let Some(stands) = stands.filter(|stands| stands.since == since) else {
            return;
        };
        stands.is_seen = true;
        drop(kept);
        self.note();
    }
}
