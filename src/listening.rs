//! Whether an agent waits for the owner's answers, and which answers one has fetched (ADR-0009). In memory
//! only: after a restart every listener calls again, and until then the board says that it doesn't know.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::asker::{Asker, Whose};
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

/// An answer as an inbox reply held it, or that the owner took the ask off the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fetched {
    pub ask: String,
    /// The answer's, or below zero the ask's, which nothing but a settling can change any more.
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

/// Callers that count as one: a role, and at a session only that.
type Who = (Role, Option<String>);

fn who(by: &Asker) -> Who {
    (by.role.clone(), by.from.session.clone())
}

#[derive(Debug)]
struct Ear {
    /// As it has waited last: which other sessions there are can be another matter each time.
    by: Asker,
    waiting: usize,
    /// When the last wait ended whose listener calls again, unless another one has ended for good since.
    quiet_since: Option<Instant>,
    /// The answers in the last inbox reply. Each reply has everything that isn't settled.
    fetched: Vec<Fetched>,
    /// The same for problems in templates.
    problems: Vec<ToldProblems>,
    /// The asks of sessions that are gone, in the last inbox reply.
    left: Vec<String>,
    /// What the pages were told last.
    told: Option<Heard>,
}

#[derive(Debug)]
pub(crate) struct Listening {
    started: Instant,
    patience: Patience,
    /// At the home door a caller can name any role, so one of which there is nothing to say isn't kept.
    ears: HashMap<Who, Ear>,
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

    /// What a session that is gone had fetched and not settled, nobody has any more. Only for a call that has just come:
    /// at the end of a wait the caller doesn't know of a session that has begun since.
    pub fn forget_gone(&mut self, by: &Asker) {
        if by.from.session.is_some() {
            self.ears.retain(|(_, session), ear| {
                let is_there =
                    |id| by.from.there.contains(id) || by.from.session.as_ref() == Some(id);
                ear.waiting > 0 || session.as_ref().is_none_or(is_there)
            });
        }
    }

    /// Of a caller that waits, which sessions there are by now.
    pub fn knows(&mut self, by: &Asker) {
        self.ear(by).by.clone_from(by);
    }

    fn ear(&mut self, by: &Asker) -> &mut Ear {
        self.ears.entry(who(by)).or_insert_with(|| Ear {
            by: by.clone(),
            waiting: 0,
            quiet_since: None,
            fetched: Vec::new(),
            problems: Vec::new(),
            left: Vec::new(),
            told: None,
        })
    }

    pub fn begin(&mut self, by: &Asker) {
        self.knows(by);
        self.ear(by).waiting += 1;
    }

    pub fn end(&mut self, by: &Asker, how: End, now: Instant) {
        let ear = self.ear(by);
        ear.waiting = ear.waiting.saturating_sub(1);
        ear.quiet_since = (how == End::Quiet).then_some(now);
    }

    /// Takes in what an inbox reply held. True if the pages have something new to show.
    pub fn fetched(&mut self, by: &Asker, mut answers: Vec<Fetched>) -> bool {
        if answers.is_empty() && !self.ears.contains_key(&who(by)) {
            return false;
        }
        let ear = self.ear(by);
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

    /// Takes in what a hook of the session hands on beside its inbox, and leaves in `answers` what nothing had handed
    /// to it before: two that ask at once don't both get it.
    pub fn handed(&mut self, by: &Asker, answers: &mut Vec<Fetched>) {
        answers.retain(|answer| !self.has_fetched(by, &answer.ask, answer.version));
        if !answers.is_empty() {
            self.ear(by).fetched.extend(answers.iter().cloned());
        }
    }

    /// Whether this very caller has it, whatever role it said. After a restart nobody has.
    pub fn has_fetched(&self, by: &Asker, ask: &str, version: i64) -> bool {
        let same = self
            .ears
            .iter()
            .filter(|((_, session), _)| *session == by.from.session);
        let mut fetched = same.flat_map(|(_, ear)| &ear.fetched);
        fetched.any(|f| f.ask == ask && f.version == version)
    }

    pub fn told_problems(&mut self, by: &Asker, problems: Vec<ToldProblems>) {
        if problems.is_empty() && !self.ears.contains_key(&who(by)) {
            return;
        }
        self.ear(by).problems = problems;
    }

    pub fn told_left(&mut self, by: &Asker, left: Vec<String>) {
        if left.is_empty() && !self.ears.contains_key(&who(by)) {
            return;
        }
        self.ear(by).left = left;
    }

    /// Whether the last inbox reply didn't hold this ask of a session that is gone. After a restart it is new once
    /// more.
    pub fn is_new_left(&self, by: &Asker, id: &String) -> bool {
        let ear = self.ears.get(&who(by));
        !ear.is_some_and(|ear| ear.left.contains(id))
    }

    /// Whether the last inbox reply didn't hold all of them. After a restart they are new once more.
    pub fn are_new(&self, by: &Asker, problems: &ToldProblems) -> bool {
        let told = self.ears.get(&who(by)).map_or(&[][..], |ear| &ear.problems);
        !told.contains(problems)
    }

    /// When this version of the answer to `ask` was first in an inbox reply.
    pub fn fetched_at(&self, ask: &str, version: i64) -> Option<&str> {
        let mut fetched = self.ears.values().flat_map(|ear| &ear.fetched);
        let found = fetched.find(|f| f.ask == ask && f.version == version)?;
        Some(&found.at)
    }

    /// Whether anybody listens who would be told of the owner's answer to `ask`.
    pub fn heard(&self, ask: &Whose, now: Instant) -> Heard {
        let mut ears = self.ears.values().filter(|ear| ear.by.sees(ask));
        self.is_any(ears.any(|ear| self.listens(ear, now)), now)
    }

    fn listens(&self, ear: &Ear, now: Instant) -> bool {
        let quiet_for = ear.quiet_since.map(|then| now.duration_since(then));
        ear.waiting > 0 || quiet_for.is_some_and(|quiet| quiet < self.patience.between_waits)
    }

    fn is_any(&self, listens: bool, now: Instant) -> Heard {
        if listens {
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
        let callers: Vec<Who> = self.ears.keys().cloned().collect();
        for who in callers {
            let listens = self.ears.get(&who).map(|ear| self.listens(ear, now));
            let heard = listens.map(|listens| self.is_any(listens, now));
            if let Some(ear) = self.ears.get_mut(&who) {
                changed |= ear.told != heard;
                ear.told = heard;
            }
        }
        self.ears.retain(|_, ear| {
            let was_told =
                !(ear.fetched.is_empty() && ear.problems.is_empty() && ear.left.is_empty());
            ear.told == Some(Heard::Yes) || was_told
        });
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    fn role(name: &str) -> Asker {
        Asker::from(&Role::new(name).unwrap())
    }

    /// The same at the session `id`, beside those that are `there`.
    fn at(name: &str, id: &str, there: &[&str]) -> Asker {
        let mut asker = role(name);
        asker.from.session = Some(id.into());
        asker.from.there = there.iter().map(|id| (*id).into()).collect();
        asker
    }

    fn ask_of(by: &Asker) -> Whose {
        Whose {
            role: by.role.clone(),
            session: by.from.session.clone(),
            no_role: false,
            name: None,
        }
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
        assert_eq!(listening.heard(&ask_of(&eng), now), Heard::No);
        assert!(listening.changed(now), "the time after the start is over");
        for round in 0..3 {
            let now = now + 26 * round * SECOND;
            listening.begin(&eng);
            assert_eq!(listening.changed(now), round == 0, "it flickers");
            assert_eq!(
                listening.heard(&ask_of(&eng), now + 25 * SECOND),
                Heard::Yes
            );
            listening.end(&eng, End::Quiet, now + 25 * SECOND);
            assert!(!listening.changed(now + 26 * SECOND), "it flickers");
        }
        let ended = now + 77 * SECOND;
        assert_eq!(
            listening.heard(&ask_of(&eng), ended + 9 * SECOND),
            Heard::Yes
        );
        assert_eq!(
            listening.heard(&ask_of(&eng), ended + 10 * SECOND),
            Heard::No
        );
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
        assert_eq!(
            listening.heard(&ask_of(&prod), now),
            Heard::No,
            "another role"
        );
        listening.end(&eng, End::Gone, now);
        assert_eq!(
            listening.heard(&ask_of(&eng), now),
            Heard::Yes,
            "the second waits"
        );
        listening.end(&eng, End::Gone, now);
        assert_eq!(listening.heard(&ask_of(&eng), now), Heard::No);
        listening.end(&eng, End::Gone, now);
        listening.begin(&eng);
        assert_eq!(
            listening.heard(&ask_of(&eng), now),
            Heard::Yes,
            "it counts below 0"
        );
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
        assert_eq!(listening.heard(&ask_of(&eng), started), Heard::Unknown);
        assert_eq!(
            listening.heard(&ask_of(&eng), started + 29 * SECOND),
            Heard::Unknown
        );
        assert_eq!(
            listening.heard(&ask_of(&eng), started + 30 * SECOND),
            Heard::No
        );
        assert!(!listening.changed(started + 29 * SECOND));
        assert!(listening.changed(started + 30 * SECOND), "nobody is told");
        listening.begin(&eng);
        assert_eq!(listening.heard(&ask_of(&eng), started), Heard::Yes);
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
        assert_eq!(listening.fetched_at("q", 1), Some("09:00"));
        assert_eq!(listening.fetched_at("q", 2), None, "the new answer");
        assert!(listening.fetched(&eng, vec![answer(2, "09:10")]));
        assert_eq!(listening.fetched_at("q", 2), Some("09:10"));
    }

    #[test]
    fn a_session_listens_for_its_own_asks_and_for_those_that_one_that_is_gone_has_left() {
        let (mut listening, now) = long_up();
        let both = ["one", "two"];
        let (one, two) = (
            at("engineering", "one", &both),
            at("engineering", "two", &both),
        );
        listening.begin(&two);
        assert_eq!(listening.heard(&ask_of(&two), now), Heard::Yes);
        assert_eq!(listening.heard(&ask_of(&one), now), Heard::No);
        let got = Fetched {
            ask: "q".into(),
            version: 1,
            at: "09:00".into(),
        };
        listening.fetched(&one, vec![got]);
        assert_eq!(listening.fetched_at("q", 1), Some("09:00"));
        // The next wait of the second one finds the first one gone, and with it what it had fetched.
        let alone = at("engineering", "two", &["two"]);
        listening.forget_gone(&alone);
        listening.begin(&alone);
        assert_eq!(listening.heard(&ask_of(&one), now), Heard::Yes);
        assert_eq!(listening.fetched_at("q", 1), None);
        assert_eq!(listening.ears.len(), 1);
        // One without a session has all of its role.
        listening.end(&two, End::Gone, now);
        listening.begin(&role("engineering"));
        assert_eq!(listening.heard(&ask_of(&one), now), Heard::Yes);
    }

    #[test]
    fn a_wait_does_not_take_a_session_that_has_begun_since_for_one_that_is_gone() {
        let (mut listening, now) = long_up();
        let old = at("engineering", "old", &["old"]);
        let new = at("engineering", "new", &["old", "new"]);
        listening.begin(&old);
        let got = Fetched {
            ask: "q".into(),
            version: 1,
            at: "09:00".into(),
        };
        listening.fetched(&new, vec![got]);
        listening.knows(&at("engineering", "old", &["old", "new"]));
        assert_eq!(listening.heard(&ask_of(&new), now), Heard::No);
        listening.end(&old, End::Quiet, now);
        assert_eq!(listening.heard(&ask_of(&new), now), Heard::No);
        assert!(listening.has_fetched(&new, "q", 1));
    }
}
