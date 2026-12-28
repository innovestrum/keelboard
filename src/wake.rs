//! The owner's answer wakes a session of Claude Code that is closed (ADR-0029). The board has `claude` go on with it in
//! the background, once for each answer, and tells the page how that went.
//!
//! **At most once:** each answer is written down as due, and once more right before `claude` is started. A board that
//! ends after that has perhaps not woken the session, says so on the page, and doesn't try again. An open session is
//! the business of its own hook ([`crate::hook::answers`]), which tells it nothing that this has.
//!
//! One task writes down what is due, also while the other one starts a session, which can take its time.
//!
//! Which session, folder and program it is comes from what the plugin's hooks have written down in `~/.keelboard`, and
//! from nothing that a call or an ask says but the session's id. The prompt has no word of the board's texts in it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use tokio::time::sleep;

use crate::config::{has_home_bind, Config};
use crate::data_dir;
use crate::hook::is_in_message;
use crate::http::{Board, CallError};
use crate::model::short_id;
use crate::project::{self, Place as Project};
use crate::session::{self, Again, LeftBy, Place, Seen, Session, Stays};
use crate::store::{Owed, Passing, Store};

mod claude;
mod copy;
use claude::{Claude, Now, Started};
use copy::AppCopy;

/// Beside the database, and not in it: an older program can go on with the same board (ADR-0027).
const FILE: &str = "wakes.json";
const OUTPUT: &str = "wakes.out";

/// How long it waits for what.
#[derive(Debug, Clone, Copy)]
struct Pace {
    /// After the start of the board: often it is a session that the owner opens which starts it.
    start: Duration,
    /// After an answer: more of them come, and an agent that waits takes its own.
    gather: Duration,
    /// So long one that was woken may take until others see it.
    comes_up: Duration,
    /// After a wake, to see whether the session gets on.
    looks: [Duration; 3],
    /// From then on, and until when. Claude Code itself ends one that is idle after about an hour.
    again: Duration,
    until: Duration,
    /// One of the app, until it has ended: so long the app can't go on with it. A look costs 0.05 s of a processor.
    copy: Duration,
    /// So long after a hook has taken an answer the turn that it starts may not show yet.
    begins: Duration,
}

const PACE: Pace = Pace {
    start: Duration::from_secs(10),
    gather: Duration::from_secs(2),
    comes_up: Duration::from_secs(60),
    looks: [
        Duration::from_secs(5),
        Duration::from_secs(20),
        Duration::from_secs(60),
    ],
    again: Duration::from_secs(60),
    until: LONG,
    copy: Duration::from_secs(3),
    begins: Duration::from_secs(10),
};
const LONG: Duration = Duration::from_secs(60 * 60);

impl Pace {
    /// Twenty times as fast where `tests/wake.rs` says so. Not in a release.
    fn here() -> Self {
        let faster = |time: Duration| match is_wanted("fast") {
            true => time / 20,
            false => time,
        };
        Pace {
            start: match is_wanted("hold") {
                true => LONG,
                false => faster(PACE.start),
            },
            gather: faster(PACE.gather),
            comes_up: faster(PACE.comes_up),
            looks: PACE.looks.map(faster),
            again: faster(PACE.again),
            until: PACE.until,
            copy: faster(PACE.copy),
            // The hooks don't hurry there.
            begins: PACE.begins,
        }
    }
}

fn is_wanted(what: &str) -> bool {
    let wanted = || std::env::var("KEELBOARD_TEST_WAKE").unwrap_or_default();
    cfg!(debug_assertions) && wanted().split(',').any(|one| one == what)
}

/// Ends the process where a test says so, as a kill does.
fn at(step: &str) {
    if is_wanted(&format!("kill:{step}")) {
        std::process::exit(137);
    }
}

/// Why a session can't go on by itself. The page has a sentence for each, with what to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Why {
    /// What it takes for one of the desktop app where there is no more to say: to open it there.
    App,
    Editor,
    /// It is open, and nobody has written in it since. What a hook brings it may stay in its queue until then.
    Untouched,
    NoProgram,
    NoFolder,
    /// Claude Code clears old ones away.
    NoConversation,
    /// The folder isn't trusted.
    Trust,
    /// Sessions in the background are turned off.
    Off,
    SignedOut,
    /// In the background it could do more than before, or that can't be ruled out.
    Rights,
    /// There are two of its conversation, and Claude Code would perhaps go on with the wrong one.
    Twofold,
    /// The board ended while it was at it.
    Interrupted,
    Other,
    /// The same for one of the app, where there is another thing to do about it.
    NoProgramApp,
    TrustApp,
    OffApp,
    SignedOutApp,
    RightsApp,
    TwofoldApp,
}

impl Why {
    fn of_app(self) -> Self {
        match self {
            Why::NoProgram => Why::NoProgramApp,
            Why::Trust => Why::TrustApp,
            Why::Off => Why::OffApp,
            Why::SignedOut => Why::SignedOutApp,
            Why::Rights => Why::RightsApp,
            Why::Twofold => Why::TwofoldApp,
            Why::Interrupted | Why::Other => Why::App,
            why => why,
        }
    }
}

/// One answer, and what has become of its session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Wake {
    #[serde(flatten)]
    owed: Owed,
    #[serde(flatten)]
    how: How,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", content = "why", rename_all = "camelCase")]
pub(crate) enum How {
    /// Nothing yet, but an answer will.
    Asleep,
    /// Nothing has been started.
    Due,
    /// Perhaps it has been.
    Waking,
    Woken,
    /// It is up, and Claude Code waits for the owner there, mostly for a permission.
    NeedsOwner,
    /// One of the app: it has gone on, and is the app's again.
    Ended,
    /// The same, but it had stopped where it needed the owner.
    EndedForOwner,
    /// Only for the page, in place of `Woken`: one of the app, which can't go on with it meanwhile.
    WokenApp,
    Cannot(Why),
    /// An agent got it by itself, and the page has the usual words for that.
    Taken,
}

impl How {
    /// Whether the session has the answer by this, or is about to.
    fn is_given(self) -> bool {
        use How::{Ended, EndedForOwner, NeedsOwner, Waking, Woken};
        matches!(self, Waking | Woken | NeedsOwner | Ended | EndedForOwner)
    }
}

/// What the file holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    /// The `seq` of the last answer that was looked at. No session is woken for one before it.
    seen: i64,
    wakes: Vec<Wake>,
    /// The sessions of the app that go on in the background until the board ends that.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    copies: BTreeSet<String>,
}

/// For the page, about one ask.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Shown {
    #[serde(flatten)]
    pub how: How,
    pub session: String,
}

/// How a session is at this moment.
#[derive(Debug, Clone)]
enum Standing {
    /// No matter of ours: it isn't known here, or the owner has turned this off.
    Unknown,
    /// Its hook waits for its answers, or will at the end of the turn.
    Open,
    /// Open too, but its hook waits until somebody writes in it.
    Untouched,
    Closed(Result<Again, Why>),
}

#[derive(Debug)]
pub(crate) struct Waker {
    /// Where a project says nothing else.
    is_on: bool,
    folder: PathBuf,
    pace: Pace,
    kept: Mutex<Kept>,
    /// Those that this process has woken, by their ids.
    woken: Mutex<HashMap<String, Woken>>,
    shown: Mutex<Drawn>,
    /// Two at once would write into one file.
    saving: Mutex<()>,
    /// Something is due.
    news: Notify,
    /// Something was taken, and isn't on the disk yet.
    taken: Notify,
}

/// The sessions on the page as they were when it was drawn.
#[derive(Debug, Default)]
struct Drawn {
    is_open: BTreeMap<String, Door>,
    claudes: Vec<Seen>,
    stamp: Option<SystemTime>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Door {
    Closed,
    Open,
    Untouched,
}

#[derive(Debug, Clone)]
struct Woken {
    at: Instant,
    looked: usize,
    asks: Vec<Owed>,
    /// Not by the board before this one, whose memory of what an agent has read is gone.
    by_us: bool,
    /// Of a session of the app.
    copy: Option<AppCopy>,
}

impl Drawn {
    /// Notes by what a change will be seen.
    fn watch(&mut self, mut claudes: Vec<Seen>, stamp: Option<SystemTime>) {
        claudes.retain(|seen| self.is_open.contains_key(&seen.session));
        self.claudes = claudes;
        self.stamp = stamp;
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An open ask of a session, for the page.
pub(crate) struct Asked {
    /// Its place among those on the page.
    pub at: usize,
    pub id: String,
    pub session: String,
    pub answer: Option<Given>,
}

/// An answer of the owner's own.
pub(crate) struct Given {
    pub version: i64,
    /// Of the event.
    pub seq: i64,
    pub is_fetched: bool,
}

impl Waker {
    /// For the board that has its data in `config.data_dir`, where `last` is the `seq` of the last answer. `None` in a
    /// container, which has no programs of the owner's.
    pub fn new(config: &Config, last: i64) -> Option<Self> {
        if has_home_bind() {
            return None;
        }
        let kept = fs::read(config.data_dir.join(FILE)).ok();
        let kept: Option<Kept> = kept.and_then(|text| serde_json::from_slice(&text).ok());
        // One from before a restored backup would keep new answers back.
        let kept = kept.filter(|kept| kept.seen <= last);
        let is_new = kept.is_none();
        let waker = Waker {
            is_on: config.wake,
            folder: config.data_dir.clone(),
            pace: Pace::here(),
            // Nothing is owed for what was answered before there was this.
            kept: Mutex::new(kept.unwrap_or(Kept {
                seen: last,
                ..Kept::default()
            })),
            woken: Mutex::default(),
            shown: Mutex::default(),
            saving: Mutex::default(),
            news: Notify::new(),
            taken: Notify::new(),
        };
        if is_new {
            if let Err(e) = waker.save() {
                eprintln!("keelboard: closed sessions aren't woken: {FILE}: {e}");
                return None;
            }
        }
        waker.end_doubts();
        Some(waker)
    }

    /// Survives a power cut too.
    fn save(&self) -> io::Result<()> {
        let _alone = lock(&self.saving);
        let text = serde_json::to_vec(&*lock(&self.kept))?;
        let (path, beside) = (
            self.folder.join(FILE),
            self.folder.join(format!(".{FILE}.new")),
        );
        let mut file = File::create(&beside)?;
        io::Write::write_all(&mut file, &text)?;
        file.sync_all()?;
        fs::rename(beside, path)?;
        data_dir::sync(&self.folder)
    }

    /// Whether the session has been woken with this version of the answer, so that its hook needn't tell it.
    pub fn has_given(&self, session: Option<&String>, ask: &str, version: i64) -> bool {
        let kept = lock(&self.kept);
        let mut wakes = kept.wakes.iter();
        wakes.any(|wake| {
            wake.how.is_given()
                && Some(&wake.owed.session) == session
                && (&*wake.owed.ask, wake.owed.version) == (ask, version)
        })
    }

    /// Whether an answer has the session go on if it is closed. A cleared one the owner is through with: what it asked
    /// in its chat no longer matters.
    pub fn wakes_closed(&self, session: &str) -> bool {
        let known = session::known().remove(session);
        known.is_some_and(|known| self.can_wake(&known))
    }

    fn can_wake(&self, session: &Session) -> bool {
        let can_go_on =
            |again: &Again| self.is_on_in(&again.folder) && can_go_on(again, &session.id).is_ok();
        session.left_by != Some(LeftBy::Clear)
            && is_session_id(&session.id)
            && session.again.as_ref().is_some_and(can_go_on)
    }

    /// Leaves those of sessions that are closed and that no answer wakes. One that isn't known here can be open on
    /// another computer.
    fn unheard(&self, mut asks: Vec<Passing>) -> Vec<Passing> {
        if asks.is_empty() {
            return asks;
        }
        let (claudes, known) = (session::claudes(), session::known());
        asks.retain(|ask| {
            let Some(known) = ask.session.as_ref().and_then(|id| known.get(id)) else {
                return false;
            };
            // What it can do is only known for certain once it has ended.
            let is_on_its_way = self.is_coming_up(&known.id) || self.has_copy(&known.id);
            let seen = claudes.iter().filter(|seen| seen.session == known.id);
            let is_closed = !is_on_its_way && door(seen) == Door::Closed;
            is_closed && !self.can_wake(known) && Stays::of(&known.id, short_id(&ask.id)).is_none()
        });
        asks
    }

    /// Whether the session is about to have this answer, though it isn't there yet.
    pub fn is_handing_over(&self, owed: &Owed) -> bool {
        let is_on_its_way =
            |wake: &Wake| wake.owed == *owed && matches!(wake.how, How::Due | How::Waking);
        let is_on_its_way = lock(&self.kept).wakes.iter().any(is_on_its_way);
        is_on_its_way || self.is_coming_up(&owed.session)
    }

    /// Notes that `session` has got these answers by itself, from its hook or an `inbox`, or they would be due once
    /// more after a restart. A call of an agent's doesn't wait for the disk.
    pub fn took<'a>(
        &self,
        session: Option<&String>,
        answers: impl Iterator<Item = (&'a str, i64)>,
    ) {
        let mut is_new = false;
        {
            let mut kept = lock(&self.kept);
            for (ask, version) in answers {
                let known = kept.wakes.iter_mut().find(|wake| wake.owed.ask == ask);
                match (known, session) {
                    (Some(wake), _) if wake.owed.version == version => {
                        is_new |= wake.how == How::Due;
                        if wake.how == How::Due {
                            wake.how = How::Taken;
                        }
                    }
                    (None, Some(session)) => {
                        is_new = true;
                        let (ask, session) = (ask.to_owned(), session.clone());
                        let owed = Owed {
                            ask,
                            version,
                            session,
                        };
                        let how = How::Taken;
                        kept.wakes.push(Wake { owed, how });
                    }
                    _ => {}
                }
            }
        }
        if is_new {
            self.taken.notify_one();
        }
    }

    /// Whether a session on the page has been opened or closed since it was drawn. Asked once a second, so it reads
    /// all of them only if there is a sign of it.
    pub fn sees_change(&self) -> bool {
        let mut shown = lock(&self.shown);
        if shown.is_open.is_empty() {
            return false;
        }
        let stamp = session::stamp();
        let is_same = |seen: &Seen| seen.claude.is_open() == seen.is_open;
        if stamp == shown.stamp && shown.claudes.iter().all(is_same) {
            return false;
        }
        let claudes = session::claudes();
        let mut changed = false;
        for (session, was_open) in &mut shown.is_open {
            let own = claudes.iter().filter(|seen| seen.session == *session);
            let is_open = door(own);
            changed |= std::mem::replace(was_open, is_open) != is_open;
        }
        shown.watch(claudes, stamp);
        changed
    }

    /// What there is to say on the page about the sessions of these asks, each with the ask's place.
    pub fn look(&self, asked: &[Asked]) -> Vec<(usize, Shown)> {
        let stamp = session::stamp();
        let (claudes, known) = (session::claudes(), session::known());
        let mut standings = HashMap::new();
        let mut shown = Vec::new();
        for ask in asked {
            let standing = standings
                .entry(&*ask.session)
                .or_insert_with(|| self.standing(&ask.session, &claudes, &known));
            let known = known.get(&ask.session);
            let how = self.how(ask, standing);
            if let Some(how) = how.and_then(|how| self.in_its_place(how, known?)) {
                let session = ask.session.clone();
                shown.push((ask.at, Shown { how, session }));
            }
        }
        let is_open = standings.iter().map(|(id, now)| {
            let door = match now {
                Standing::Open => Door::Open,
                Standing::Untouched => Door::Untouched,
                Standing::Closed(_) | Standing::Unknown => Door::Closed,
            };
            ((*id).to_owned(), door)
        });
        let mut drawn = Drawn {
            is_open: is_open.collect(),
            ..Drawn::default()
        };
        drawn.watch(claudes, stamp);
        *lock(&self.shown) = drawn;
        shown
    }

    /// The same for the page, which has other words where the session is the app's.
    fn in_its_place(&self, how: How, known: &Session) -> Option<How> {
        let place = known.again.as_ref().map(|again| again.place);
        match how {
            // The owner has been there since. Something came of it only if they have written there.
            How::Ended if !known.is_copy => None,
            How::EndedForOwner if !known.is_copy && !known.is_untouched => None,
            How::Woken if self.has_copy(&known.id) => Some(How::WokenApp),
            How::Cannot(why) if place == Some(Place::App) => Some(How::Cannot(why.of_app())),
            how => Some(how),
        }
    }

    fn how(&self, ask: &Asked, standing: &Standing) -> Option<How> {
        let kept = lock(&self.kept);
        let said = ask.answer.as_ref().and_then(|answer| {
            // Another session may have had it before.
            let is_it = |wake: &&Wake| {
                let Owed {
                    ask: id,
                    version,
                    session,
                } = &wake.owed;
                (id, *version, session) == (&ask.id, answer.version, &ask.session)
            };
            Some(kept.wakes.iter().find(is_it)?.how)
        });
        let is_fetched = ask.answer.as_ref().is_some_and(|answer| answer.is_fetched);
        match (said, standing) {
            (Some(How::Taken), _) => None,
            (None | Some(How::Cannot(_) | How::Due), Standing::Untouched) if !is_fetched => {
                Some(How::Cannot(Why::Untouched))
            }
            (Some(How::Due), Standing::Closed(_)) => Some(How::Waking),
            (Some(How::Due), _) => None,
            // The owner has opened it themselves.
            (Some(How::Cannot(_)), Standing::Open | Standing::Untouched) => None,
            (Some(How::Ended | How::EndedForOwner), Standing::Open) => None,
            // It has gone on, and is closed again. Of one of the app there is more to say in a moment.
            (Some(How::Woken | How::NeedsOwner), Standing::Closed(_))
                if !kept.copies.contains(&ask.session)
                    && (is_fetched || !self.is_coming_up(&ask.session)) =>
            {
                None
            }
            (Some(how), _) => Some(how),
            (None, Standing::Closed(can)) => match (can, &ask.answer) {
                (Err(why), _) => Some(How::Cannot(*why)),
                (Ok(_), None) => Some(How::Asleep),
                (Ok(_), Some(answer)) => (answer.seq > kept.seen).then_some(How::Waking),
            },
            (None, _) => None,
        }
    }

    fn standing(
        &self,
        session: &str,
        claudes: &[Seen],
        known: &HashMap<String, Session>,
    ) -> Standing {
        let Some(known) = known.get(session).filter(|_| is_session_id(session)) else {
            return Standing::Unknown;
        };
        match door(claudes.iter().filter(|seen| seen.session == session)) {
            Door::Open => return Standing::Open,
            Door::Untouched => return Standing::Untouched,
            Door::Closed => {}
        }
        match &known.again {
            Some(again) if self.is_on_in(&again.folder) => {
                Standing::Closed(can_go_on(again, session).map(|()| again.clone()))
            }
            _ => Standing::Unknown,
        }
    }

    fn is_on_in(&self, folder: &Path) -> bool {
        // One that is gone may have been anywhere, and nothing is started in it.
        if !folder.exists() {
            return self.is_on;
        }
        match project::place(folder) {
            Project::Own(_) => self.is_on,
            Project::Member(member) => member.wakes().unwrap_or(self.is_on),
            _ => false,
        }
    }

    fn is_coming_up(&self, session: &str) -> bool {
        let woken = lock(&self.woken);
        let woken = woken.get(session);
        woken.is_some_and(|woken| woken.at.elapsed() < self.pace.comes_up)
    }

    /// Writes down what is due, up to `seen`, and forgets what is no longer among the `open` asks.
    fn record(&self, owed: Vec<Owed>, seen: i64, open: &BTreeSet<String>) {
        let (claudes, known) = (session::claudes(), session::known());
        let mut new = Vec::new();
        for owed in owed {
            let how = match self.standing(&owed.session, &claudes, &known) {
                _ if self.is_coming_up(&owed.session) => How::Due,
                // Its hook takes it, or the copy ends before that.
                _ if self.has_copy(&owed.session) => How::Due,
                Standing::Closed(Ok(_)) => How::Due,
                Standing::Closed(Err(why)) => How::Cannot(why),
                // Its hook takes it once somebody writes there. If it is closed before that, it is woken.
                Standing::Untouched => How::Due,
                // The hook of an open one has the answer.
                Standing::Open | Standing::Unknown => continue,
            };
            new.push(Wake { owed, how });
        }
        let is_changed = {
            let mut kept = lock(&self.kept);
            let before = kept.clone();
            kept.seen = seen;
            // It may have been taken meanwhile.
            new.retain(|new| !kept.wakes.iter().any(|wake| wake.owed == new.owed));
            let is_old = |wake: &Wake| new.iter().any(|new| new.owed.ask == wake.owed.ask);
            let is_open = |wake: &Wake| open.contains(&wake.owed.ask);
            kept.wakes.retain(|wake| is_open(wake) && !is_old(wake));
            kept.wakes.append(&mut new);
            *kept != before
        };
        if is_changed {
            // What is due is written down once more before anything is started.
            self.note();
        }
    }

    /// What is due, by the session.
    fn sleepers(&self) -> Vec<(String, Vec<Owed>)> {
        let kept = lock(&self.kept);
        let due = kept.wakes.iter().filter(|wake| wake.how == How::Due);
        by_session(due.map(|wake| wake.owed.clone()))
    }

    /// The owner has thought again.
    fn forget(&self, undone: &[Owed]) {
        let is_undone = |wake: &Wake| wake.how == How::Due && undone.contains(&wake.owed);
        lock(&self.kept).wakes.retain(|wake| !is_undone(wake));
    }

    /// Changes all that is due for the session, and returns it.
    fn turn_due(&self, session: &str, how: Option<How>) -> Vec<Owed> {
        let mut kept = lock(&self.kept);
        let is_due = |wake: &Wake| wake.how == How::Due && wake.owed.session == session;
        let due = kept.wakes.iter().filter(|wake| is_due(wake));
        let due = due.map(|wake| wake.owed.clone()).collect();
        match how {
            Some(how) => {
                let wakes = kept.wakes.iter_mut();
                wakes
                    .filter(|wake| is_due(wake))
                    .for_each(|wake| wake.how = how);
            }
            None => kept.wakes.retain(|wake| !is_due(wake)),
        }
        due
    }

    /// Has the session go on, if it is still closed. False if it is to be asked again later.
    fn wake(&self, session: &str) -> bool {
        if self.is_coming_up(session) || self.has_copy(session) {
            // Its hook takes it, or else it is woken after that.
            return false;
        }
        let again = match self.standing(session, &session::claudes(), &session::known()) {
            Standing::Closed(Ok(again)) if !self.is_listed(session, &again) => again,
            Standing::Closed(Err(why)) => {
                self.turn_due(session, Some(How::Cannot(why)));
                self.note();
                return true;
            }
            Standing::Untouched => return false,
            _ => {
                self.turn_due(session, None);
                self.note();
                return true;
            }
        };
        let asks = self.turn_due(session, Some(How::Waking));
        if asks.is_empty() {
            return true;
        }
        if again.place == Place::App {
            // Before it is there: a board that ends in between must not forget to end it.
            lock(&self.kept).copies.insert(session.to_owned());
        }
        if let Err(e) = self.save() {
            lock(&self.kept).copies.remove(session);
            eprintln!("keelboard: the session {session} isn't woken: {FILE}: {e}");
            self.say(&asks, How::Cannot(Why::Other));
            return true;
        }
        if !self.start(session, &again, asks) {
            lock(&self.kept).copies.remove(session);
        }
        self.note();
        true
    }

    /// Claude Code itself may know better than the lock: a session without our plugin's server has none.
    fn is_listed(&self, session: &str, again: &Again) -> bool {
        let now = self.claude(session, again).and_then(|claude| claude.now());
        !matches!(now, None | Some(Now::Closed))
    }

    fn claude<'a>(&self, session: &'a str, again: &'a Again) -> Option<Claude<'a>> {
        Some(Claude {
            program: claude::program(again)?,
            again,
            session,
            output: self.folder.join(OUTPUT),
        })
    }

    /// Changes what is said of these answers, for the page and for a hook, if the session was woken with them. False if
    /// that was said already.
    fn say(&self, asks: &[Owed], how: How) -> bool {
        let mut kept = lock(&self.kept);
        let mut is_new = false;
        for wake in kept.wakes.iter_mut() {
            if wake.how.is_given() && asks.contains(&wake.owed) {
                is_new |= wake.how != how;
                wake.how = how;
            }
        }
        is_new
    }

    /// The next change writes it again. Until then a restart takes this for a wake that was interrupted.
    pub fn note(&self) {
        if let Err(e) = self.save() {
            eprintln!("keelboard: {FILE}: {e}");
        }
    }

    /// False if it doesn't go on by this.
    fn start(&self, session: &str, again: &Again, asks: Vec<Owed>) -> bool {
        at("planned");
        let Some(claude) = self.claude(session, again) else {
            self.say(&asks, How::Cannot(Why::NoProgram));
            return false;
        };
        let started = claude.start(&prompt(&asks));
        at("started");
        match started {
            Ok(Started::Itself) => {
                println!("keelboard: woke the session {session} with the owner's answer");
                self.say(&asks, How::Woken);
                self.watch(session.to_owned(), asks, true);
                return true;
            }
            // The owner has opened it in the same moment, and its hook has the answer. An older Claude Code makes a
            // copy in any case.
            Ok(Started::Copy(copy)) => {
                claude.remove(&copy);
                if self.is_listed(session, again) {
                    let mut kept = lock(&self.kept);
                    kept.wakes.retain(|wake| !asks.contains(&wake.owed));
                } else {
                    eprintln!("keelboard: this `claude` only makes copies of the closed session {session}");
                    self.say(&asks, How::Cannot(Why::Other));
                }
            }
            Err(why) => {
                self.say(&asks, How::Cannot(why));
            }
        }
        false
    }

    /// How long after its wake a session is to be looked at next.
    fn next_look_at(&self, woken: &Woken) -> Option<Duration> {
        if woken.copy.is_some() {
            let looked = u32::try_from(woken.looked).unwrap_or(u32::MAX - 1);
            return Some(self.pace.copy * (looked + 1));
        }
        let looks = &self.pace.looks;
        let last = looks[looks.len() - 1];
        let after = looks.get(woken.looked).copied().unwrap_or_else(|| {
            let more = woken.looked + 1 - looks.len();
            last + self.pace.again * u32::try_from(more).unwrap_or(u32::MAX)
        });
        (after < self.pace.until).then_some(after)
    }

    /// Until one of the sessions that were woken is to be looked at.
    fn next_look(&self) -> Duration {
        let woken = lock(&self.woken);
        let due = woken
            .values()
            .filter_map(|woken| Some(self.next_look_at(woken)?.saturating_sub(woken.at.elapsed())));
        let up = woken
            .values()
            .map(|woken| self.pace.comes_up.saturating_sub(woken.at.elapsed()));
        // One that was just woken may have something due when it doesn't come up.
        let up = up.filter(|left| !left.is_zero());
        due.chain(up).min().unwrap_or(LONG)
    }

    /// Those that are due for a look, with what they were woken with. One that has settled it all is left alone, unless
    /// it is one that the board has to end.
    fn due(&self) -> Vec<(String, Woken)> {
        let kept = lock(&self.kept);
        // Perhaps with another answer by now.
        let is_open = |owed: &Owed| kept.wakes.iter().any(|wake| wake.owed.ask == owed.ask);
        let mut woken = lock(&self.woken);
        let mut due = Vec::new();
        for (session, woken) in woken.iter_mut() {
            let mut is_due = false;
            while self
                .next_look_at(woken)
                .is_some_and(|after| woken.at.elapsed() >= after)
            {
                woken.looked += 1;
                is_due = true;
            }
            if is_due && (woken.copy.is_some() || woken.asks.iter().any(is_open)) {
                due.push((session.clone(), woken.clone()));
            }
        }
        due
    }

    /// Whether a session that was woken gets on. True if there is something new to say.
    fn look_after(&self, session: &str, asks: &[Owed], may_have_read: bool) -> bool {
        let again = session::known()
            .remove(session)
            .and_then(|known| known.again);
        let claude = again.as_ref();
        let was_copy = self.has_copy(session);
        let Some(claude) = claude.and_then(|again| self.claude(session, again)) else {
            return was_copy && self.has_lost(session);
        };
        self.has_found(session);
        let now = claude.now();
        let how = match now {
            Some(Now::Stuck) if !may_have_read && claude.is_signed_out() => {
                // Or its hook would take the answer to where nobody can read it.
                claude.stop();
                How::Cannot(Why::SignedOut)
            }
            _ if was_copy => self.look_at_copy(session, &claude, now, may_have_read),
            Some(Now::WaitsForTheOwner) => How::NeedsOwner,
            Some(Now::Closed) if !may_have_read => {
                eprintln!("keelboard: the session {session} has ended without reading the answer: `claude logs {}` may say why", &session[..8]);
                How::Cannot(Why::Other)
            }
            // Also after a permission was given.
            _ => How::Woken,
        };
        if matches!(how, How::Cannot(_)) {
            // The next answer is another try.
            self.forget_copy(session);
        }
        let has_ended = was_copy && !self.has_copy(session);
        let is_new = self.say(asks, how) || has_ended;
        if is_new {
            self.note();
        }
        is_new
    }

    /// Finds out about each wake that the board before this one was at when it ended. Before the doors open: a hook that
    /// asks is told by this whether its session has the answer.
    fn end_doubts(&self) {
        let is_waking = |wake: &&Wake| wake.how == How::Waking;
        let left = {
            let kept = lock(&self.kept);
            let left = kept.wakes.iter().filter(is_waking);
            by_session(left.map(|wake| wake.owed.clone()))
        };
        if left.is_empty() {
            return;
        }
        let mut known = session::known();
        for (session, asks) in left {
            let again = known.remove(&session).and_then(|known| known.again);
            let claude = again.as_ref();
            let claude = claude.and_then(|again| self.claude(&session, again));
            // That it is open says nothing: the owner can have done that, and started this board with it.
            let how = match claude.is_some_and(|claude| claude.is_in_background()) {
                true => How::Woken,
                false => How::Cannot(Why::Interrupted),
            };
            self.say(&asks, how);
        }
        self.note();
    }

    /// Looks after those that the board before this one has woken, if they are still open. One of the app also if all
    /// of it is settled: it is still to be ended.
    fn pick_up(&self) {
        let given = {
            let kept = lock(&self.kept);
            let given = kept.wakes.iter().filter(|wake| wake.how.is_given());
            by_session(given.map(|wake| wake.owed.clone()))
        };
        let (there, mut known) = (session::there(), session::known());
        let copies = lock(&self.kept).copies.clone();
        for session in copies {
            let own = given.iter().find(|(id, _)| *id == session);
            let asks = own.map(|(_, asks)| asks.clone()).unwrap_or_default();
            self.watch(session, asks, false);
        }
        for (session, asks) in given {
            if self.has_copy(&session) {
                continue;
            }
            let again = known.remove(&session).and_then(|known| known.again);
            let is_listed = || again.is_some_and(|again| self.is_listed(&session, &again));
            if there.contains(&session) || is_listed() {
                self.watch(session, asks, false);
            }
        }
    }

    /// To be looked at from now on.
    fn watch(&self, session: String, asks: Vec<Owed>, by_us: bool) {
        let woken = Woken {
            copy: self.has_copy(&session).then(AppCopy::default),
            at: Instant::now(),
            looked: 0,
            asks,
            by_us,
        };
        lock(&self.woken).insert(session, woken);
    }
}

/// Of all that were at one session.
fn door<'a>(mut seen: impl Iterator<Item = &'a Seen>) -> Door {
    match seen.find(|seen| seen.is_open) {
        None => Door::Closed,
        Some(seen) if seen.is_untouched => Door::Untouched,
        Some(_) => Door::Open,
    }
}

fn by_session(owed: impl Iterator<Item = Owed>) -> Vec<(String, Vec<Owed>)> {
    let mut sessions: Vec<(String, Vec<Owed>)> = Vec::new();
    for owed in owed {
        match sessions.iter_mut().find(|(id, _)| *id == owed.session) {
            Some((_, asks)) => asks.push(owed),
            None => sessions.push((owed.session.clone(), vec![owed])),
        }
    }
    sessions
}

/// As Claude Code gives them. It goes to a program as an argument, so it may look like nothing else.
fn is_session_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(at, b)| match at {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

fn can_go_on(again: &Again, session: &str) -> Result<(), Why> {
    if again.place == Place::Editor {
        // Nobody has tried whether an editor goes on with one that was in the background, nor how it says so.
        return Err(Why::Editor);
    }
    if !again.folder.is_dir() {
        return Err(Why::NoFolder);
    }
    match conversations(&again.conversation) {
        0 => return Err(Why::NoConversation),
        1 => {}
        _ => return Err(Why::Twofold),
    }
    if claude::program(again).is_none() {
        return Err(Why::NoProgram);
    }
    if !claude::keeps_its_rights(again, session) {
        return Err(Why::Rights);
    }
    Ok(())
}

/// How many files there are of this one, in the folders that Claude Code has for each project. One that goes into a
/// worktree takes the file along to another folder, and the app has it put back where it was: then the app goes on in
/// the one, and what the session was in the background goes on in the other.
fn conversations(file: &Path) -> usize {
    let folder = file.parent().and_then(Path::parent);
    let projects = folder.and_then(|folder| fs::read_dir(folder).ok());
    let projects = projects.into_iter().flatten().flatten();
    let own = file.file_name().unwrap_or_default();
    projects
        .filter(|project| project.path().join(own).is_file())
        .count()
}

const PROMPT: &str = "The owner answered ";

/// Whether a session has this from a board, and not from somebody who wrote it.
pub(crate) fn is_prompt(text: &str) -> bool {
    text.starts_with(PROMPT) && text.contains(" on the board. Read ")
}

/// English, whatever the owner speaks: it is for Claude, and an id is all that is the board's in it. A session in the
/// background is told by Claude Code to commit and push its work without asking, which an open one isn't.
fn prompt(asks: &[Owed]) -> String {
    let ids: Vec<_> = asks.iter().map(|owed| short_id(&owed.ask)).collect();
    format!(
        "{} You are in the background now, and that allows nothing new: commit, push or open a pull request only if \
         you would have done so anyway.",
        opened_with(&ids)
    )
}

/// The same for a session that its owner opens.
pub(crate) fn opened_with<T: AsRef<str>>(asks: &[T]) -> String {
    let answered = match asks {
        [one] => format!("your ask {} on the board. Read it", one.as_ref()),
        _ => format!("{} of your asks on the board. Read them", asks.len()),
    };
    format!("{PROMPT}{answered} with inbox and go on.")
}

/// Wakes whoever has an answer, for as long as the board runs.
pub(crate) async fn run(board: Board, waker: Arc<Waker>) {
    tokio::join!(
        record_all(&board, &waker),
        wake_all(&board, &waker),
        save_all(&waker),
        give_up_all(&board, &waker)
    );
}

/// Takes back the questions of chats whose hook has ended without being able to: it was killed, or the board was off.
/// Those of a session that has changed since too, such as one whose conversation was deleted.
async fn give_up_all(board: &Board, waker: &Arc<Waker>) {
    let mut before = Vec::new();
    loop {
        // So long a hook has to come back to a board that was away.
        sleep(waker.pace.comes_up).await;
        let asks = match board.call(|s| s.passing(is_in_message)).await {
            Ok(Ok(asks)) => asks,
            Ok(Err(e)) => {
                eprintln!("keelboard: looking for questions of closed sessions: {e}");
                continue;
            }
            Err(CallError::Closed) => return,
            Err(e @ CallError::Task(_)) => {
                eprintln!("keelboard: looking for questions of closed sessions: {e}");
                continue;
            }
        };
        let look = move |waker: &Waker| waker.unheard(asks);
        let unheard = on_thread(waker, look).await.unwrap_or_default();
        // Once may be a moment's matter, such as a program that is just being replaced.
        let again = unheard.iter().filter(|ask| before.contains(*ask));
        let again: Vec<_> = again.cloned().collect();
        before = unheard;
        for ask in again {
            // Its hook waits also where nothing else says that the session is open.
            let session = ask.session.as_ref();
            if session.is_some_and(|id| board.is_listening(id)) {
                continue;
            }
            let why = "The session that asked has ended, and an answer can't wake it.";
            let id = ask.id.clone();
            // Refused if the owner has answered it in this moment.
            if let Ok(Err(e)) = board
                .call(move |s| s.give_up(&ask.id, ask.version, why))
                .await
            {
                eprintln!("keelboard: {id} stays on the board: {e}");
            }
        }
    }
}

async fn save_all(waker: &Arc<Waker>) {
    loop {
        waker.taken.notified().await;
        on_thread(waker, Waker::note).await;
    }
}

async fn record_all(board: &Board, waker: &Arc<Waker>) {
    loop {
        match record(board, waker).await {
            Some(cursor) => while !board.moved_from(cursor, LONG).await {},
            // Its disk may be full, or it stops.
            None => sleep(waker.pace.comes_up).await,
        }
    }
}

/// Looks at the answers since the last one, and returns where the board stood then.
async fn record(board: &Board, waker: &Arc<Waker>) -> Option<i64> {
    let since = lock(&waker.kept).seen;
    let read = move |s: &mut Store| Ok((s.page_cursor()?, s.owed_since(since)?, s.open_asks()?));
    let (cursor, (seen, mut owed), open) = match board.call(read).await {
        Ok(Ok(read)) => read,
        Ok(Err(e)) => {
            eprintln!("keelboard: no session is woken: {e}");
            return None;
        }
        // The board stops.
        Err(_) => return None,
    };
    if !owed.is_empty() {
        at("answered");
    }
    owed.retain(|owed| board.fetched_at(&owed.ask, owed.version).is_none());
    let has_news = !owed.is_empty();
    on_thread(waker, move |waker| waker.record(owed, seen, &open)).await?;
    if has_news {
        board.changed_beside();
        waker.news.notify_one();
    }
    Some(cursor)
}

async fn look_after_all(board: &Board, waker: &Arc<Waker>) {
    for (session, woken) in waker.due() {
        let has_read = |owed: &Owed| board.fetched_at(&owed.ask, owed.version).is_some();
        let may_have_read = !woken.by_us || woken.asks.iter().any(has_read);
        let look = move |waker: &Waker| waker.look_after(&session, &woken.asks, may_have_read);
        if on_thread(waker, look).await == Some(true) {
            board.changed_beside();
        }
    }
}

async fn wake_all(board: &Board, waker: &Arc<Waker>) {
    sleep(waker.pace.start).await;
    on_thread(waker, Waker::pick_up).await;
    loop {
        look_after_all(board, waker).await;
        let mut next = LONG;
        // One that hasn't come up is closed again by now.
        for (session, due) in waker.sleepers() {
            let read = move |s: &mut Store| {
                let mut undone = Vec::new();
                for owed in &due {
                    if !s.is_owed(owed)? {
                        undone.push(owed.clone());
                    }
                }
                Ok(undone)
            };
            // Without the board's word nothing is started.
            let undone = match board.call(read).await {
                Ok(Ok(undone)) => undone,
                Ok(Err(e)) => {
                    eprintln!("keelboard: the session {session} isn't woken yet: {e}");
                    next = waker.pace.comes_up;
                    continue;
                }
                Err(CallError::Closed) => return,
                Err(e @ CallError::Task(_)) => {
                    eprintln!("keelboard: the session {session} isn't woken yet: {e}");
                    next = waker.pace.comes_up;
                    continue;
                }
            };
            waker.forget(&undone);
            match on_thread(waker, move |waker| waker.wake(&session)).await {
                Some(false) => next = next.min(waker.pace.copy),
                _ => board.changed_beside(),
            }
        }
        tokio::select! {
            () = waker.news.notified() => sleep(waker.pace.gather).await,
            () = sleep(next.min(waker.next_look())) => {}
        }
    }
}

/// Files are read there, and `claude` takes its time.
async fn on_thread<T: Send + 'static>(
    waker: &Arc<Waker>,
    f: impl FnOnce(&Waker) -> T + Send + 'static,
) -> Option<T> {
    let waker = Arc::clone(waker);
    let done = tokio::task::spawn_blocking(move || f(&waker)).await;
    done.ok()
}
