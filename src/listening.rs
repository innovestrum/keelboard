//! Whether an agent waits for the owner's answers, and which answers one has fetched (ADR-0009). In memory
//! only: after a restart every listener calls again, and until then the board says that it doesn't know.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::model::Role;

/// What the board knows of a role's agents at this moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Heard {
    /// One waits, or its wait has just ended and it calls again.
    Yes,
    No,
    /// The board has just started: a listener may not have come back yet.
    Unknown,
}

/// How long the board gives a listener to call again before it says that nobody listens.
#[derive(Debug, Clone, Copy)]
pub struct Patience {
    /// After a wait whose listener calls again.
    pub between_waits: Duration,
    /// After the board has started. The command line tries a board that was away every 5 s at least.
    pub after_start: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Patience {
            between_waits: Duration::from_secs(10),
            after_start: Duration::from_secs(30),
        }
    }
}

/// An answer as an inbox reply held it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fetched {
    pub ask: String,
    pub version: i64,
    pub at: String,
}

/// How many problems of a template an inbox reply held (ADR-0017).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ToldProblems {
    pub ask: String,
    pub ask_version: i64,
    pub count: usize,
}

#[derive(Debug, Default)]
struct Ear {
    waiting: usize,
    /// When the last wait ended whose listener calls again, unless another one has ended for good since.
    quiet_since: Option<Instant>,
    /// The answers in the last inbox reply. Each reply has everything that isn't settled.
    fetched: Vec<Fetched>,
    /// The same for problems in templates.
    problems: Vec<ToldProblems>,
    /// What the pages were told last.
    told: Option<Heard>,
}

#[derive(Debug)]
pub(crate) struct Listening {
    started: Instant,
    patience: Patience,
    /// At the home door a caller can name any role, so one of which there is nothing to say isn't kept.
    ears: HashMap<Role, Ear>,
    /// Whether the pages were told that the time after the start is over.
    settled_in: bool,
}

/// How a wait ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    /// The listener calls again at once: nothing new came, or it only peeked.
    Quiet,
    /// The caller got something to work on, hung up, or its token has ended.
    Gone,
}

impl Listening {
    pub fn new(started: Instant, patience: Patience) -> Self {
        Listening {
            started,
            patience,
            ears: HashMap::new(),
            settled_in: false,
        }
    }

    pub fn begin(&mut self, role: &Role) {
        self.ears.entry(role.clone()).or_default().waiting += 1;
    }

    pub fn end(&mut self, role: &Role, how: End, now: Instant) {
        let ear = self.ears.entry(role.clone()).or_default();
        ear.waiting = ear.waiting.saturating_sub(1);
        ear.quiet_since = (how == End::Quiet).then_some(now);
    }

    /// Takes in what an inbox reply held. True if the pages have something new to show.
    pub fn fetched(&mut self, role: &Role, mut answers: Vec<Fetched>) -> bool {
        if answers.is_empty() && !self.ears.contains_key(role) {
            return false;
        }
        let ear = self.ears.entry(role.clone()).or_default();
        for answer in &mut answers {
            let same = |old: &&Fetched| (&old.ask, old.version) == (&answer.ask, answer.version);
            if let Some(first) = ear.fetched.iter().find(same) {
                answer.at.clone_from(&first.at);
            }
        }
        let changed = answers != ear.fetched;
        ear.fetched = answers;
        changed
    }

    pub fn told_problems(&mut self, role: &Role, problems: Vec<ToldProblems>) {
        if problems.is_empty() && !self.ears.contains_key(role) {
            return;
        }
        self.ears.entry(role.clone()).or_default().problems = problems;
    }

    /// Whether the last inbox reply didn't hold all of them. After a restart they are new once more.
    pub fn are_new(&self, role: &Role, problems: &ToldProblems) -> bool {
        let told = self.ears.get(role).map_or(&[][..], |ear| &ear.problems);
        !told.contains(problems)
    }

    /// When this version of the answer to `ask` was first in an inbox reply.
    pub fn fetched_at(&self, role: &Role, ask: &str, version: i64) -> Option<&str> {
        let fetched = &self.ears.get(role)?.fetched;
        let found = fetched
            .iter()
            .find(|f| f.ask == ask && f.version == version)?;
        Some(&found.at)
    }

    pub fn heard(&self, role: &Role, now: Instant) -> Heard {
        let between_waits = |ear: &Ear| {
            let quiet_for = ear.quiet_since.map(|then| now.duration_since(then));
            quiet_for.is_some_and(|quiet| quiet < self.patience.between_waits)
        };
        let ear = self.ears.get(role);
        if ear.is_some_and(|ear| ear.waiting > 0 || between_waits(ear)) {
            Heard::Yes
        } else if self.is_settled_in(now) {
            Heard::No
        } else {
            Heard::Unknown
        }
    }

    fn is_settled_in(&self, now: Instant) -> bool {
        now.duration_since(self.started) >= self.patience.after_start
    }

    /// Time alone changes what is heard, so this is asked again and again. True if it is something else
    /// than the pages were told.
    pub fn changed(&mut self, now: Instant) -> bool {
        let settled_in = self.is_settled_in(now);
        // Matters to a role that hasn't called yet, too.
        let mut changed = settled_in != self.settled_in;
        self.settled_in = settled_in;
        let roles: Vec<Role> = self.ears.keys().cloned().collect();
        for role in roles {
            let heard = Some(self.heard(&role, now));
            if let Some(ear) = self.ears.get_mut(&role) {
                changed |= ear.told != heard;
                ear.told = heard;
            }
        }
        self.ears.retain(|_, ear| {
            ear.told == Some(Heard::Yes) || !ear.fetched.is_empty() || !ear.problems.is_empty()
        });
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    fn role(name: &str) -> Role {
        Role::new(name).unwrap()
    }

    /// A board that has been up for a minute, and the moment that is.
    fn long_up() -> (Listening, Instant) {
        let started = Instant::now();
        let listening = Listening::new(started, Patience::default());
        (listening, started + 60 * SECOND)
    }

    #[test]
    fn the_gap_between_two_waits_is_no_absence_and_a_longer_one_is() {
        let (mut listening, now) = long_up();
        let eng = role("engineering");
        assert_eq!(listening.heard(&eng, now), Heard::No);
        assert!(listening.changed(now), "the time after the start is over");
        for round in 0..3 {
            let now = now + 26 * round * SECOND;
            listening.begin(&eng);
            assert_eq!(listening.changed(now), round == 0, "it flickers");
            assert_eq!(listening.heard(&eng, now + 25 * SECOND), Heard::Yes);
            listening.end(&eng, End::Quiet, now + 25 * SECOND);
            assert!(!listening.changed(now + 26 * SECOND), "it flickers");
        }
        let ended = now + 77 * SECOND;
        assert_eq!(listening.heard(&eng, ended + 9 * SECOND), Heard::Yes);
        assert_eq!(listening.heard(&eng, ended + 10 * SECOND), Heard::No);
        assert!(listening.changed(ended + 10 * SECOND));
        assert!(!listening.changed(ended + 11 * SECOND), "told twice");
    }

    #[test]
    fn one_that_was_woken_or_hung_up_is_gone_at_once_and_another_of_its_role_stays() {
        let (mut listening, now) = long_up();
        let (eng, prod) = (role("engineering"), role("product"));
        for _ in 0..2 {
            listening.begin(&eng);
        }
        assert_eq!(listening.heard(&prod, now), Heard::No, "another role");
        listening.end(&eng, End::Gone, now);
        assert_eq!(listening.heard(&eng, now), Heard::Yes, "the second waits");
        listening.end(&eng, End::Gone, now);
        assert_eq!(listening.heard(&eng, now), Heard::No);
        listening.end(&eng, End::Gone, now);
        listening.begin(&eng);
        assert_eq!(listening.heard(&eng, now), Heard::Yes, "it counts below 0");
    }

    /// At the home door every name is one.
    #[test]
    fn roles_that_come_and_go_leave_nothing_behind() {
        let (mut listening, now) = long_up();
        listening.changed(now);
        for n in 0..100 {
            let made_up = role(&format!("role-{n}"));
            listening.fetched(&made_up, vec![]);
            listening.told_problems(&made_up, vec![]);
            assert!(!listening.changed(now), "a page is woken for nothing");
            listening.begin(&made_up);
            listening.changed(now);
            listening.end(&made_up, End::Quiet, now);
        }
        listening.changed(now);
        assert_eq!(listening.ears.len(), 100, "they may call again");
        assert!(listening.changed(now + 10 * SECOND));
        assert_eq!(listening.ears.len(), 0);
    }

    #[test]
    fn a_board_that_has_just_started_does_not_know() {
        let started = Instant::now();
        let mut listening = Listening::new(started, Patience::default());
        let eng = role("engineering");
        assert_eq!(listening.heard(&eng, started), Heard::Unknown);
        assert_eq!(listening.heard(&eng, started + 29 * SECOND), Heard::Unknown);
        assert_eq!(listening.heard(&eng, started + 30 * SECOND), Heard::No);
        assert!(!listening.changed(started + 29 * SECOND));
        assert!(listening.changed(started + 30 * SECOND), "nobody is told");
        listening.begin(&eng);
        assert_eq!(listening.heard(&eng, started), Heard::Yes);
    }

    #[test]
    fn an_answer_counts_as_fetched_from_the_first_reply_that_held_it_until_it_changes() {
        let (mut listening, _) = long_up();
        let eng = role("engineering");
        let answer = |version, at: &str| Fetched {
            ask: "q".into(),
            version,
            at: at.into(),
        };
        assert!(listening.fetched(&eng, vec![answer(1, "09:00")]));
        assert!(!listening.fetched(&eng, vec![answer(1, "09:05")]));
        assert_eq!(listening.fetched_at(&eng, "q", 1), Some("09:00"));
        assert_eq!(listening.fetched_at(&eng, "q", 2), None, "the new answer");
        assert_eq!(listening.fetched_at(&role("product"), "q", 1), None);
        assert!(listening.fetched(&eng, vec![answer(2, "09:10")]));
        assert_eq!(listening.fetched_at(&eng, "q", 2), Some("09:10"));
    }
}
