//! The owner's answer wakes a session of Claude Code that is closed (ADR-0029). The board has `claude` go on with it in
//! the background, once for each answer, and tells the page how that went.
//!
//! **At most once:** what is about to be started is on the disk before it is. A board that ends in between has perhaps
//! not woken the session, says so on the page, and doesn't try again. An open session is the business of its own hook
//! ([`crate::hook::answers`]), which tells it nothing that this has.
//!
//! Which session, folder and program it is comes from what the plugin's hooks have written down in `~/.keelboard`, and
//! from nothing that a call or an ask says but the session's id. The prompt has no word of the board's texts in it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::time::sleep;

use crate::config::{has_home_bind, Config};
use crate::data_dir;
use crate::http::Board;
use crate::model::short_id;
use crate::project::{self, Place as Project};
use crate::session::{self, Again, Place};
use crate::store::{Owed, Store};

mod claude;
use claude::{Claude, Now, Started};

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
            start: faster(PACE.start),
            gather: faster(PACE.gather),
            comes_up: faster(PACE.comes_up),
            looks: PACE.looks.map(faster),
            again: faster(PACE.again),
            until: PACE.until,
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
    /// It belongs to the desktop app, or to an editor.
    App,
    Editor,
    NoProgram,
    NoFolder,
    /// Claude Code clears old ones away.
    NoConversation,
    /// The folder isn't trusted.
    Trust,
    /// Sessions in the background are turned off.
    Off,
    SignedOut,
    /// The board ended while it was at it.
    Interrupted,
    Other,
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
    Waking,
    Woken,
    /// It is up, and Claude Code waits for the owner there, mostly for a permission.
    NeedsOwner,
    Cannot(Why),
}

impl How {
    /// Whether the session has the answer by this, or is about to.
    fn is_given(self) -> bool {
        matches!(self, How::Waking | How::Woken | How::NeedsOwner)
    }
}

/// What the file holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    /// The `seq` of the last answer that was looked at. No session is woken for one before it.
    seen: i64,
    wakes: Vec<Wake>,
}

/// For the page, about one ask.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Shown {
    #[serde(flatten)]
    pub how: How,
    pub session: String,
}

/// How a session is at this moment.
enum Standing {
    /// No matter of ours: it isn't known here, or the owner has turned this off.
    Unknown,
    /// Its hook waits for its answers, or will at the end of the turn.
    Open {
        waits: bool,
    },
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
    /// The sessions on the page, and whether each was open.
    shown: Mutex<BTreeMap<String, bool>>,
}

#[derive(Debug, Clone)]
struct Woken {
    at: Instant,
    looked: usize,
    asks: Vec<Owed>,
    /// Not by the board before this one, whose memory of what an agent has read is gone.
    by_us: bool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A session to go on with, and its asks that have an answer.
struct Sleeper {
    session: String,
    again: Again,
    asks: Vec<Owed>,
}

/// About the sessions on one page.
pub(crate) struct Look<'a> {
    waker: &'a Waker,
    there: Vec<String>,
    standings: HashMap<String, Standing>,
}

/// An answer on the page.
pub(crate) struct Given {
    pub version: i64,
    /// Of the event.
    pub seq: i64,
    pub is_fetched: bool,
}

impl Look<'_> {
    /// What to say about the session that has put up `ask`, and whether it is open and will be told by its hook.
    pub fn at(
        &mut self,
        session: &str,
        ask: &str,
        answer: Option<&Given>,
    ) -> (Option<Shown>, bool) {
        let standing = self
            .standings
            .entry(session.to_owned())
            .or_insert_with(|| self.waker.standing(session, &self.there));
        let is_fetched = answer.is_some_and(|answer| answer.is_fetched);
        let kept = lock(&self.waker.kept);
        let said = answer.and_then(|answer| {
            let mut wakes = kept.wakes.iter();
            let wake =
                wakes.find(|wake| (&*wake.owed.ask, wake.owed.version) == (ask, answer.version))?;
            Some(wake.how)
        });
        let how = match (said, &*standing) {
            // The owner has opened it themselves since.
            (Some(How::Cannot(_)), Standing::Open { .. }) => None,
            // It has gone on, and is closed again.
            (Some(How::Woken | How::NeedsOwner), Standing::Closed(_))
                if is_fetched || !self.waker.is_coming_up(session) =>
            {
                None
            }
            (Some(how), _) => Some(how),
            (None, Standing::Closed(can)) => match (can, answer) {
                (Err(why), _) => Some(How::Cannot(*why)),
                (Ok(_), None) => Some(How::Asleep),
                (Ok(_), Some(answer)) => (answer.seq > kept.seen).then_some(How::Waking),
            },
            (None, _) => None,
        };
        let listens = matches!(standing, Standing::Open { waits: true });
        let session = session.to_owned();
        (how.map(|how| Shown { how, session }), listens)
    }
}

impl Drop for Look<'_> {
    /// From now on the page shows these.
    fn drop(&mut self) {
        let shown = self.standings.iter();
        let shown = shown.map(|(id, now)| (id.clone(), matches!(now, Standing::Open { .. })));
        *lock(&self.waker.shown) = shown.collect();
    }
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
                wakes: Vec::new(),
            })),
            woken: Mutex::default(),
            shown: Mutex::default(),
        };
        if is_new {
            if let Err(e) = waker.save() {
                eprintln!("keelboard: closed sessions aren't woken: {FILE}: {e}");
                return None;
            }
        }
        Some(waker)
    }

    /// Survives a power cut too.
    fn save(&self) -> io::Result<()> {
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

    /// Whether a session on the page has been opened or closed since it was drawn.
    pub fn sees_change(&self) -> bool {
        let mut shown = lock(&self.shown);
        if shown.is_empty() {
            return false;
        }
        let there = session::there();
        let mut changed = false;
        for (session, was_there) in shown.iter_mut() {
            let is_there = there.contains(session);
            changed |= std::mem::replace(was_there, is_there) != is_there;
        }
        changed
    }

    /// What there is to say on the page about sessions, read once for all of it.
    pub fn look(&self) -> Look<'_> {
        Look {
            waker: self,
            there: session::there(),
            standings: HashMap::new(),
        }
    }

    fn standing(&self, session: &str, there: &[String]) -> Standing {
        let known = is_session_id(session).then(|| session::known(session));
        let Some(known) = known.flatten() else {
            return Standing::Unknown;
        };
        if there.iter().any(|id| id == session) {
            return Standing::Open { waits: known.waits };
        }
        match known.again {
            Some(again) if self.is_on_in(&again.folder) => {
                Standing::Closed(can_go_on(&again).map(|()| again))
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

    /// Writes down what is about to be done about the answers in `owed`, up to `seen`, and returns whom to wake.
    fn plan(&self, owed: Vec<Owed>, seen: i64, open: &BTreeSet<String>) -> Vec<Sleeper> {
        let there = session::there();
        let (mut new, mut sleepers) = (Vec::new(), Vec::new());
        for (session, asks) in by_session(owed.into_iter()) {
            // The hook of one that is open or coming up has the answer.
            if self.is_coming_up(&session) {
                continue;
            }
            let how = match self.standing(&session, &there) {
                Standing::Closed(Err(why)) => How::Cannot(why),
                Standing::Closed(Ok(again)) if !self.is_listed(&session, &again) => {
                    let asks = asks.clone();
                    sleepers.push(Sleeper {
                        session,
                        again,
                        asks,
                    });
                    How::Waking
                }
                _ => continue,
            };
            new.extend(asks.into_iter().map(|owed| Wake { owed, how }));
        }
        if let Err(e) = self.keep(new, seen, open) {
            eprintln!("keelboard: no session is woken: {FILE}: {e}");
            for sleeper in sleepers.drain(..) {
                self.say(&sleeper.asks, How::Cannot(Why::Other));
            }
        }
        sleepers
    }

    fn keep(&self, mut new: Vec<Wake>, seen: i64, open: &BTreeSet<String>) -> io::Result<()> {
        {
            let mut kept = lock(&self.kept);
            let before = kept.clone();
            kept.seen = seen;
            let is_old = |wake: &Wake| new.iter().any(|new| new.owed.ask == wake.owed.ask);
            let is_open = |wake: &Wake| open.contains(&wake.owed.ask);
            kept.wakes.retain(|wake| is_open(wake) && !is_old(wake));
            kept.wakes.append(&mut new);
            if *kept == before {
                return Ok(());
            }
        }
        self.save()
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

    /// Changes what is said of these answers, for the page and for a hook. False if that was said already.
    fn say(&self, asks: &[Owed], how: How) -> bool {
        let mut kept = lock(&self.kept);
        let mut is_new = false;
        for wake in kept.wakes.iter_mut() {
            if asks.contains(&wake.owed) {
                is_new |= wake.how != how;
                wake.how = how;
            }
        }
        is_new
    }

    /// The next answer writes it again. Until then a restart takes this for a wake that was interrupted.
    fn note(&self) {
        if let Err(e) = self.save() {
            eprintln!("keelboard: {FILE}: {e}");
        }
    }

    fn wake(&self, sleeper: Sleeper) {
        at("planned");
        let Sleeper {
            session,
            again,
            asks,
        } = sleeper;
        let started = match self.claude(&session, &again) {
            Some(claude) => claude.start(&prompt(&asks)).map(|started| match started {
                Started::Itself => true,
                // The owner has opened it in the same moment, and its hook has the answer. An older Claude Code
                // makes a copy in any case.
                Started::Copy(copy) => {
                    claude.remove(&copy);
                    false
                }
            }),
            None => Err(Why::NoProgram),
        };
        at("started");
        match started {
            Ok(true) => {
                println!("keelboard: woke the session {session} with the owner's answer");
                self.say(&asks, How::Woken);
                self.watch(session, asks, true);
            }
            Ok(false) if self.is_listed(&session, &again) => {
                lock(&self.kept)
                    .wakes
                    .retain(|wake| !asks.contains(&wake.owed));
            }
            Ok(false) => {
                self.say(&asks, How::Cannot(Why::Other));
            }
            Err(why) => {
                self.say(&asks, How::Cannot(why));
            }
        }
        self.note();
    }

    /// How long after its wake a session is to be looked at next.
    fn next_look_at(&self, woken: &Woken) -> Option<Duration> {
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
        due.min().unwrap_or(LONG)
    }

    /// Those that are due for a look, with what they were woken with. One that has settled it all is left alone.
    fn due(&self) -> Vec<(String, Woken)> {
        let kept = lock(&self.kept);
        let is_open = |owed: &Owed| kept.wakes.iter().any(|wake| wake.owed == *owed);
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
            if is_due && woken.asks.iter().any(is_open) {
                due.push((session.clone(), woken.clone()));
            }
        }
        due
    }

    /// Whether a session that was woken gets on. True if there is something new to say.
    fn look_after(&self, session: &str, asks: &[Owed], may_have_read: bool) -> bool {
        let again = session::known(session).and_then(|known| known.again);
        let claude = again.as_ref();
        let Some(claude) = claude.and_then(|again| self.claude(session, again)) else {
            return false;
        };
        let how = match claude.now() {
            Some(Now::WaitsForTheOwner) => How::NeedsOwner,
            Some(Now::Stuck) if !may_have_read && claude.is_signed_out() => {
                // Or its hook would take the answer to where nobody can read it.
                claude.stop();
                How::Cannot(Why::SignedOut)
            }
            Some(Now::Closed) if !may_have_read => How::Cannot(Why::Other),
            // Also after a permission was given.
            _ => How::Woken,
        };
        if matches!(how, How::Cannot(_)) {
            // The next answer is another try.
            lock(&self.woken).remove(session);
        }
        let is_new = self.say(asks, how);
        if is_new {
            self.note();
        }
        is_new
    }

    /// What the board before this one was at when it ended.
    fn pick_up(&self) {
        let given: Vec<Wake> = {
            let kept = lock(&self.kept);
            let given = kept.wakes.iter().filter(|wake| wake.how.is_given());
            given.cloned().collect()
        };
        let there = session::there();
        let mut is_new = false;
        for (session, asks) in by_session(given.iter().map(|wake| wake.owed.clone())) {
            let known = session::known(&session).and_then(|known| known.again);
            let is_open = there.contains(&session)
                || known.is_some_and(|again| self.is_listed(&session, &again));
            let is_waking = |wake: &&Wake| wake.how == How::Waking && wake.owed.session == session;
            let waking = given.iter().filter(is_waking);
            let waking: Vec<_> = waking.map(|wake| wake.owed.clone()).collect();
            is_new |= match is_open {
                true => self.say(&waking, How::Woken),
                false => self.say(&waking, How::Cannot(Why::Interrupted)),
            };
            if is_open {
                self.watch(session, asks, false);
            }
        }
        if is_new {
            self.note();
        }
    }

    /// To be looked at from now on.
    fn watch(&self, session: String, asks: Vec<Owed>, by_us: bool) {
        let woken = Woken {
            at: Instant::now(),
            looked: 0,
            asks,
            by_us,
        };
        lock(&self.woken).insert(session, woken);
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

fn can_go_on(again: &Again) -> Result<(), Why> {
    match again.place {
        Place::App => Err(Why::App),
        Place::Editor => Err(Why::Editor),
        Place::Terminal if !again.folder.is_dir() => Err(Why::NoFolder),
        Place::Terminal if !again.conversation.is_file() => Err(Why::NoConversation),
        Place::Terminal if claude::program(again).is_none() => Err(Why::NoProgram),
        Place::Terminal => Ok(()),
    }
}

const PROMPT: &str = "The owner answered ";

/// Whether a session has this from a board, and not from somebody who wrote it.
pub(crate) fn is_prompt(text: &str) -> bool {
    text.starts_with(PROMPT) && text.contains(" on the board. Read ")
}

/// English, whatever the owner speaks: it is for Claude, and an id is all that is the board's in it. A session in the
/// background is told by Claude Code to commit and push its work without asking, which an open one isn't.
fn prompt(asks: &[Owed]) -> String {
    let answered = match asks {
        [one] => format!("your ask {} on the board. Read it", short_id(&one.ask)),
        _ => format!("{} of your asks on the board. Read them", asks.len()),
    };
    format!(
        "{PROMPT}{answered} with inbox and go on. You are in the background now, and that allows nothing \
         new: commit, push or open a pull request only if you would have done so anyway."
    )
}

/// Wakes whoever has an answer, for as long as the board runs.
pub(crate) async fn run(board: Board, waker: Arc<Waker>) {
    sleep(waker.pace.start).await;
    on_thread(&waker, |waker| waker.pick_up()).await;
    loop {
        let Some(looked_at) = round(&board, &waker).await else {
            sleep(waker.pace.comes_up).await;
            continue;
        };
        while !board.moved_from(looked_at, waker.next_look()).await {
            for (session, woken) in waker.due() {
                let has_read = |owed: &Owed| board.fetched_at(&owed.ask, owed.version).is_some();
                let may_have_read = !woken.by_us || woken.asks.iter().any(has_read);
                let look =
                    move |waker: &Waker| waker.look_after(&session, &woken.asks, may_have_read);
                if on_thread(&waker, look).await == Some(true) {
                    board.changed_beside();
                }
            }
        }
        sleep(waker.pace.gather).await;
    }
}

/// Looks at the answers since the last one, and returns where the board stood then.
async fn round(board: &Board, waker: &Arc<Waker>) -> Option<i64> {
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
    let has_news = !owed.is_empty();
    if has_news {
        at("answered");
    }
    owed.retain(|owed| board.fetched_at(&owed.ask, owed.version).is_none());
    let sleepers = on_thread(waker, move |waker| waker.plan(owed, seen, &open)).await?;
    for sleeper in sleepers {
        board.changed_beside();
        on_thread(waker, move |waker| waker.wake(sleeper)).await;
    }
    if has_news {
        board.changed_beside();
    }
    Some(cursor)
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
