//! A session of the desktop app that the board has woken (#216). It goes on in the background as any other, and as long
//! as it is there the app refuses to go on with it. So the board ends it once its turn is over or it waits for the
//! owner. What it did stays in the conversation, which the app reads.
//!
//! An answer that comes meanwhile stays due until a hook of the copy has taken it or the copy has ended. While it is
//! being ended its hooks get nothing, so an answer is never handed to one that is about to be gone.

use std::mem;
use std::thread;
use std::time::{Duration, Instant};

use super::claude::{Claude, Now};
use super::{at, lock, How, Waker, Why};

/// Its hooks look once a second whether it is still there, and would take an answer with them until then.
const HOOKS_END_WITHIN: Duration = Duration::from_secs(2);

/// What the board knows of one that it has woken.
#[derive(Debug, Clone, Default)]
pub(super) struct AppCopy {
    /// It was at the last look too: the hook that puts its question on the board takes a moment.
    rested: bool,
    /// A hook has taken something for it, and Claude Code begins the next turn a moment later.
    handed: Option<Instant>,
    is_ending: bool,
    /// Since then there is no program to look at it with.
    lost: Option<Instant>,
}

impl Waker {
    /// Whether a hook of the session may take an answer for it now. Not while the board ends it: it is to try again,
    /// and the answer is the next wake if there is nobody left to do that.
    pub fn may_take(&self, session: Option<&String>) -> bool {
        let mut woken = lock(&self.woken);
        let one = session.and_then(|session| woken.get_mut(session));
        let Some(copy) = one.and_then(|one| one.copy.as_mut()) else {
            return true;
        };
        if !copy.is_ending {
            copy.handed = Some(Instant::now());
        }
        !copy.is_ending
    }

    pub(super) fn has_copy(&self, session: &str) -> bool {
        lock(&self.kept).copies.contains(session)
    }

    /// How it is, and its end if that is due.
    pub(super) fn look_at_copy(
        &self,
        session: &str,
        claude: &Claude,
        now: Option<Now>,
        may_have_read: bool,
    ) -> How {
        let is_waiting = match now {
            Some(Now::Closed) => self.has_waited(session),
            now => now == Some(Now::WaitsForTheOwner),
        };
        let is_over = match now {
            // At the first look it may not be up yet.
            Some(Now::Closed) => self.rests(session, true),
            Some(Now::WaitsForTheOwner) => self.end(session, claude),
            // Or it is only just about to begin.
            Some(Now::Rests | Now::Stuck) if may_have_read || !self.is_coming_up(session) => {
                self.end(session, claude)
            }
            _ => {
                self.rests(session, false);
                false
            }
        };
        if !is_over {
            return match is_waiting {
                true => How::NeedsOwner,
                false => How::Woken,
            };
        }
        self.set_ending(session, true);
        thread::sleep(HOOKS_END_WITHIN);
        self.forget_copy(session);
        match may_have_read {
            _ if is_waiting => How::EndedForOwner,
            true => How::Ended,
            false => {
                eprintln!("keelboard: the session {session} went on, but its turn is over and it hasn't read the answer");
                How::Cannot(Why::Other)
            }
        }
    }

    /// At the look before this one.
    fn has_waited(&self, session: &str) -> bool {
        let kept = lock(&self.kept);
        let mut own = kept.wakes.iter();
        own.any(|wake| wake.how == How::NeedsOwner && wake.owed.session == session)
    }

    /// Notes whether it rests, and returns whether it did before.
    fn rests(&self, session: &str, now: bool) -> bool {
        let mut woken = lock(&self.woken);
        let copy = woken.get_mut(session).and_then(|one| one.copy.as_mut());
        copy.is_some_and(|copy| mem::replace(&mut copy.rested, now))
    }

    /// Ends it, if it is at rest for the second time and nothing was handed to it just now. False if it goes on: the
    /// next look is another try.
    fn end(&self, session: &str, claude: &Claude) -> bool {
        if !self.rests(session, true) || !self.begin_end(session) {
            return false;
        }
        // Looked at once more, now that nothing can begin a turn there any more.
        let is_ended = claude.can_be_ended() && {
            at("ending");
            claude.stop()
        };
        if !is_ended {
            self.set_ending(session, false);
            return false;
        }
        at("ended");
        true
    }

    /// From here on its hooks get nothing. False if one of them has got something just now.
    fn begin_end(&self, session: &str) -> bool {
        let mut woken = lock(&self.woken);
        let Some(copy) = woken.get_mut(session).and_then(|one| one.copy.as_mut()) else {
            return false;
        };
        let begins = |at: Instant| at.elapsed() < self.pace.begins;
        copy.is_ending = !copy.handed.is_some_and(begins);
        copy.is_ending
    }

    fn set_ending(&self, session: &str, is_ending: bool) {
        let mut woken = lock(&self.woken);
        if let Some(copy) = woken.get_mut(session).and_then(|one| one.copy.as_mut()) {
            copy.is_ending = is_ending;
        }
    }

    pub(super) fn has_found(&self, session: &str) {
        let mut woken = lock(&self.woken);
        if let Some(copy) = woken.get_mut(session).and_then(|one| one.copy.as_mut()) {
            copy.lost = None;
        }
    }

    /// Without `claude` nothing can be known of it, nor can it be ended. An update may just be putting another program
    /// in its place, so it is given up only after a while. True then: what is due must not wait for its end for ever.
    pub(super) fn has_lost(&self, session: &str) -> bool {
        let since = {
            let mut woken = lock(&self.woken);
            let copy = woken.get_mut(session).and_then(|one| one.copy.as_mut());
            copy.map(|copy| *copy.lost.get_or_insert_with(Instant::now))
        };
        if since.is_some_and(|since| since.elapsed() < self.pace.comes_up) {
            return false;
        }
        eprintln!(
            "keelboard: there is no `claude` any more to end the session {session} in the background with. If the app \
             refuses to go on with it: `claude stop {}`",
            &session[..8]
        );
        self.forget_copy(session);
        self.note();
        true
    }

    /// The app has the session again, and what is due wakes it anew.
    pub(super) fn forget_copy(&self, session: &str) {
        lock(&self.woken).remove(session);
        lock(&self.kept).copies.remove(session);
    }
}
