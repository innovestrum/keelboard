//! Finds the question that a message of an agent ends with. The hook has only the message's text.
//!
//! It goes by the form alone, in any language that writes a question mark, and would rather miss a question
//! than take something for one: a missed one is still in the chat. What it has to find is a question as the
//! last words, with its options under it, or with one short sentence after it. What it lets through on
//! purpose: a question further up, one without a question mark, and one in quotation marks or brackets, which
//! is mostly not the agent's own. What it takes by mistake: a rhetorical question as the last words, and "How
//! can I help you?". ADR-0032 has the rates on real messages.
//!
//! What the form can't say, whether the owner has to do something first, Claude says with a sign before the question.

use std::iter::repeat_n;
use std::ops::Range;

use crate::waits::unsigned;

/// A message that ends with a question.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Asks {
    /// The last question, or several in a row, on one line.
    pub question: String,
    /// Claude has marked it as a step that the owner takes somewhere else, before they answer.
    pub is_step: bool,
    /// Its paragraph from there on, the links that stand alone below, and one that ends the paragraph above.
    pub beside: String,
}

/// Greek has a mark of its own, which mostly is a semicolon.
pub(super) const MARKS: &str = "?\u{ff1f}\u{61f}\u{55e}\u{1367}\u{203d}\u{2047}\u{2048}\u{37e}";
/// The other ends of a sentence. A colon is none: "Still open: which colour?"
const STOPS: &str = ".!\u{2026}\u{3002}\u{ff01}\u{6d4}";
/// Right after a question they say that it is quoted, or asked by the way.
const CLOSERS: &str = "\"'\u{201d}\u{2019}\u{201c}\u{bb}\u{ab}\u{203a}\u{300d}\u{300f})]\u{ff09}";
/// Where a link or a piece of code ends.
const BREAKS: [char; 7] = ['`', ' ', '\n', '(', ')', '<', '>'];
/// Of the sentence after a question, in characters.
const MOST_AFTER: usize = 200;

/// The question at the end of `message`, if there is one.
pub(super) fn asks(message: &str) -> Option<Asks> {
    let blocks = blocks(message);
    let last = blocks.iter().rposition(|block| block.is_said)?;
    let found = question_in(&blocks[last].text).map(|question| (last, question));
    let found = found.or_else(|| {
        // The options stand under their question.
        let is_list = blocks[last].text.lines().all(is_item);
        let above = blocks[..last].iter().rposition(|block| block.is_said);
        let above = above.filter(|_| is_list)?;
        Some((above, question_in(&blocks[above].text)?))
    });
    let (at, mut question) = found?;
    // "\u{1f449} Sign in there. Did it work?" is one.
    let line = blocks[at].text[..question.start].rfind('\n');
    let line = line.map_or(0, |end| end + 1);
    let is_step = [line, question.start].into_iter().find(|start| {
        let said = blocks[at].text[*start..].trim_start();
        item_mark(said) == 0 && unsigned(said).1
    });
    question.start = is_step.unwrap_or(question.start);
    let mut beside = blocks[at].text[question.start..].to_owned();
    let below = blocks[at + 1..].iter().map(|block| &*block.text);
    // Links in the options, or under another heading, are about something else.
    let below = below.take_while(|text| !text.starts_with('#'));
    let below = below.flat_map(str::lines).map(str::trim);
    let above = at.checked_sub(1).map(|above| &*blocks[above].text);
    let above = above.and_then(|text| text.split_whitespace().last());
    for text in below.chain(above).filter(|text| is_link(text)) {
        beside += "\n";
        beside += text;
    }
    let asked = &blocks[at].text[question];
    let mark = match asked.lines().skip(1).any(is_item) {
        true => 0,
        false => item_mark(asked),
    };
    Some(Asks {
        question: on_one_line(&asked[mark..]),
        is_step: is_step.is_some(),
        beside,
    })
}

/// A paragraph, a list, or a piece of code.
struct Block {
    text: String,
    /// The agent's own words, not code, a quotation, a table, a heading or a comment.
    is_said: bool,
}

fn blocks(message: &str) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut code = None;
    let mut goes_on = false;
    for line in message.lines() {
        let fence = ["```", "~~~"]
            .into_iter()
            .find(|f| line.trim().starts_with(f));
        let is_said = code.is_none() && fence.is_none() && is_said(line.trim());
        let is_blank = code.is_none() && line.trim().is_empty();
        let is_opening = code.is_none() && fence.is_some();
        // Options can stand right under their question.
        let is_first_item = |last: &Block| {
            is_said && item_mark(line) > 0 && !last.text.lines().last().is_some_and(is_item)
        };
        let goes_with =
            |last: &Block| last.is_said == is_said && !is_opening && !is_first_item(last);
        match blocks.last_mut() {
            _ if is_blank => {}
            Some(last) if goes_on && goes_with(last) => {
                last.text += "\n";
                last.text += line;
            }
            _ => blocks.push(Block {
                text: line.to_owned(),
                is_said,
            }),
        }
        let is_closing = code.is_some() && fence == code;
        goes_on = !is_blank && !is_closing;
        code = match is_closing {
            true => None,
            false => code.or(fence),
        };
    }
    blocks
}

fn is_said(line: &str) -> bool {
    let is_other = line.starts_with(['>', '|', '#']) || line.starts_with("<!--");
    // A line between two sections has no letter.
    !is_other && !is_link(line) && line.chars().any(char::is_alphanumeric)
}

fn is_link(line: &str) -> bool {
    line.starts_with("http") && !line.contains(' ')
}

/// `- a`, `* a`, `1. a`, `b) a`, and the lines under one that belong to it.
fn is_item(line: &str) -> bool {
    line.starts_with("  ") || item_mark(line) > 0
}

/// How long the mark of a list is that `line` begins with, the space after it included.
fn item_mark(line: &str) -> usize {
    let Some((mark, _)) = line.split_once(' ') else {
        return 0;
    };
    let number = mark.trim_matches('*').strip_suffix(['.', ')']);
    let is_number = number.is_some_and(|n| n.len() < 3 && n.chars().all(char::is_alphanumeric));
    match matches!(mark, "-" | "*" | "+" | "•") || is_number {
        true => mark.len() + 1,
        false => 0,
    }
}

/// Where the last question of `text` stands, if at most one short sentence comes after it.
fn question_in(text: &str) -> Option<Range<usize>> {
    let hidden = without_code_and_links(text);
    let is_mark = |at: usize, c: char| MARKS.contains(c) || (c == ';' && is_greek(&hidden[..at]));
    let ends_word = |end: usize| !hidden[end..].starts_with(|c: char| c.is_ascii_alphanumeric());
    let marks = hidden.char_indices().rev();
    let marks = marks.filter(|(at, c)| is_mark(*at, *c));
    let mut marks = marks.map(|(at, c)| at + c.len_utf8());
    let end = marks.find(|end| ends_word(*end))?;
    let after = hidden[end..].trim_start_matches(['*', '_']);
    if after.starts_with(|c| CLOSERS.contains(c)) || !is_one_sentence(after.trim()) {
        return None;
    }
    let start = start_of(&hidden, end);
    let start = start + text[start..].len() - text[start..].trim_start().len();
    // "- Which file? The first one." So a list answers itself.
    if item_mark(&text[start..]) > 0 && !after.trim().is_empty() {
        return None;
    }
    let letters = hidden[start..end].chars().filter(|c| c.is_alphabetic());
    // The mark in place of a word, or alone.
    (letters.count() > 1).then_some(start..end)
}

/// Whether at least half the words of the last sentence of `text` are. "Δ" or "μs" is a sign, and no word.
fn is_greek(text: &str) -> bool {
    let ends = |c: char| STOPS.contains(c) || MARKS.contains(c) || c == '\n';
    let sentence = text.rsplit(ends).next().unwrap_or_default();
    let is_greek =
        |c: &char| ('\u{370}'..='\u{3ff}').contains(c) || ('\u{1f00}'..='\u{1fff}').contains(c);
    let words = sentence.split_whitespace();
    let (greek, others): (Vec<_>, Vec<_>) =
        words.partition(|word| word.chars().filter(is_greek).count() > 1);
    !greek.is_empty() && greek.len() >= others.len()
}

fn is_one_sentence(text: &str) -> bool {
    let stops = text.char_indices().filter(|(at, c)| {
        let next = text[at + c.len_utf8()..].chars().next();
        STOPS.contains(*c) && next.is_some_and(|next| next.is_whitespace() || !c.is_ascii())
    });
    stops.count() == 0 && !text.contains('\n') && text.chars().count() <= MOST_AFTER
}

/// Where the question begins that ends at `end`: after another sentence, or with the item of a list.
fn start_of(hidden: &str, end: usize) -> usize {
    let mut after = end;
    for (at, c) in hidden[..end].char_indices().rev() {
        let rest = &hidden[after..];
        let is_item = c == '\n' && item_mark(rest.trim_start_matches(' ')) > 0;
        let is_stop = STOPS.contains(c) && (!c.is_ascii() || rest.starts_with(char::is_whitespace));
        // "1. Which file? 2. Which colour?" is asked together.
        let is_asked = hidden[..at].trim_end().ends_with(|c| MARKS.contains(c));
        if (is_item && !is_asked) || (is_stop && !(c == '.' && is_within(&hidden[..at], rest))) {
            return after;
        }
        after = at;
    }
    0
}

/// Whether the full stop between the two ends no sentence: `e.g.`, `3.`, or a small letter follows.
fn is_within(before: &str, after: &str) -> bool {
    let word = before.rsplit(char::is_whitespace).next();
    let word = word.unwrap_or_default();
    let has_digit = word.contains(|c: char| c.is_ascii_digit());
    let is_number = has_digit && word.chars().all(|c| c.is_ascii_digit());
    let is_short = word.contains('.') && !has_digit;
    is_number || is_short || after.trim_start().starts_with(char::is_lowercase)
}

/// `text` with spaces in their place, so that every other place stays.
fn without_code_and_links(text: &str) -> String {
    let mut hidden = String::with_capacity(text.len());
    let mut is_code = false;
    for part in text.split_inclusive(BREAKS) {
        let body = part.strip_suffix(BREAKS).unwrap_or(part);
        let is_link = body.starts_with("http://") || body.starts_with("https://");
        // What ends the sentence is no part of the link.
        let hides = match (is_code, is_link) {
            (true, _) => body.len(),
            (false, true) => body.trim_end_matches(['.', ',', '!', '?']).len(),
            (false, false) => 0,
        };
        hidden.extend(repeat_n(' ', hides));
        hidden += &body[hides..];
        let end = &part[body.len()..];
        is_code ^= end == "`";
        // Something stood there, so that a full stop after it ends a sentence.
        hidden += if end == "`" { "_" } else { end };
    }
    hidden
}

/// Without the marks of bold letters.
fn on_one_line(text: &str) -> String {
    let text = text.replace("**", "");
    let words: Vec<_> = text.split_whitespace().collect();
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(message: &str) -> Option<String> {
        asks(message).map(|asks| asks.question)
    }

    /// Texts of this repository's issues are among them, and the forms that agents' messages have.
    #[test]
    fn a_question_at_the_end_is_found_in_many_languages() {
        for (message, question) in [
            ("All is done.\n\nShall I commit it?", "Shall I commit it?"),
            (
                "Ask on the board (q70-1): Зливаємо PR #93, приймаємо правила й оновлюємо борду?",
                "Ask on the board (q70-1): Зливаємо PR #93, приймаємо правила й оновлюємо борду?",
            ),
            ("Готово. Коммитить?", "Коммитить?"),
            ("Listo. ¿Lo subo ahora?", "¿Lo subo ahora?"),
            ("好了。要提交吗？", "要提交吗？"),
            ("تم. هل أتابع؟", "هل أتابع؟"),
            ("Έγινε. Να συνεχίσω;", "Να συνεχίσω;"),
            ("Να κάνω commit;", "Να κάνω commit;"),
            ("**Red or blue?** 🙂", "Red or blue?"),
            ("Red? Or blue?", "Red? Or blue?"),
            (
                "Do we use a cache, e.g. Redis?",
                "Do we use a cache, e.g. Redis?",
            ),
            ("I moved `a.rs`. Is that right?", "Is that right?"),
            (
                "Two tasks hold the port. Are they yours? If not, I stop them.",
                "Are they yours?",
            ),
            ("Which one?\n\n1. The old one\n2. The new one", "Which one?"),
            (
                "Which one:\n- The old one?\n- The new one?",
                "- The old one? - The new one?",
            ),
            (
                "Two things:\n\n- the name\n- a place, or is any fine?",
                "a place, or is any fine?",
            ),
            ("Which one?\n- The old one\n- The new one", "Which one?"),
            ("Is this right?\n\n```\nlet a = 1;\n```", "Is this right?"),
            ("I made https://example.org/a. Is it right?", "Is it right?"),
            ("Do we take it? https://example.org/a?b=c", "Do we take it?"),
        ] {
            assert_eq!(asked(message).as_deref(), Some(question), "{message}");
        }
    }

    #[test]
    fn the_sign_of_a_step_is_seen_before_the_last_question_only() {
        for (message, is_step, question) in [
            (
                "It is ready.\n\n👉 Have you signed in?",
                true,
                "Have you signed in?",
            ),
            (
                "It is ready.\n\n❓ 👉 Have you signed in?",
                true,
                "Have you signed in?",
            ),
            (
                "👉❓\u{fe0f} Have you signed in?",
                true,
                "Have you signed in?",
            ),
            ("👉🏽 **Have you signed in?**", true, "Have you signed in?"),
            ("**👉 Have you signed in?**", true, "Have you signed in?"),
            (
                "It is ready. 👉 Have you signed in?",
                true,
                "Have you signed in?",
            ),
            // As Claude has written it in a trial.
            (
                "It is ready.\n\n❓ 👉 Please sign in and turn it on. Did it work?",
                true,
                "Please sign in and turn it on. Did it work?",
            ),
            (
                "👉 Which plan have you chosen?\n\n- Small\n- Large",
                true,
                "Which plan have you chosen?",
            ),
            ("❓ Which colour?", false, "Which colour?"),
            ("👉 Sign in there.\n\nWhich colour?", false, "Which colour?"),
            (
                "👉 The page is here.\nWhich colour?",
                false,
                "Which colour?",
            ),
            ("It is 👉 this one. Which colour?", false, "Which colour?"),
            (
                "- 👉 the name\n- 👉 a place, or is any fine?",
                false,
                "a place, or is any fine?",
            ),
            (
                "Which one?\n\n- 👉 The old one\n- The new one",
                false,
                "Which one?",
            ),
        ] {
            let asks = asks(message).unwrap();
            assert_eq!(
                (asks.is_step, unsigned(&asks.question).0),
                (is_step, question),
                "{message}"
            );
        }
        for alone in ["👉", "❓ ❓", "👉 Sign in there."] {
            assert_eq!(asked(alone), None, "{alone}");
        }
    }

    #[test]
    fn what_is_no_question_to_the_owner_is_left_alone() {
        for message in [
            "",
            "?",
            "Really?!\n\nAll tests pass.",
            "Open `index.html?v=3` to see it.",
            "See https://example.org/?q",
            "Why did it fail? The port was taken. I freed it, and all tests pass now.",
            "- Which file? The first one.",
            "The page asks \"Which colour?\"",
            "The button says «Продолжить?»",
            "It stays as it is (or does it?)",
            "They wrote:\n\n> Can you mend it?",
            "| Question | Answer |\n|---|---|\n| Ready? | Is it? |",
            "It runs:\n\n```\nread -p 'Go on?'\n```",
            "Done.\n\n## What is next?",
            "Να συνεχίσω· όχι.",
            "It takes 12 μs less; all tests pass.",
            "Δ is small;",
        ] {
            assert_eq!(asked(message), None, "{message}");
        }
    }

    #[test]
    fn a_link_beside_the_question_is_told_from_the_others() {
        // One with a label below is the end of the message, and then there is no question.
        for message in [
            "http://a/1\n\nIs it right?",
            "It is here: http://a/1\n\nIs it right?",
            "Is it right? http://a/1",
            "Is it right?\n\nOn the board: http://a/1",
            "Is it right?\n\n1. Yes\n2. No\n\nhttp://a/1",
            "Is it right?\n\n```\na\n```\n\n[open](http://a/1)",
        ] {
            assert!(
                asks(message).is_none_or(|asks| asks.beside.contains("http")),
                "{message}"
            );
        }
        for message in [
            "It is here: http://a/1\nand there.\n\nIs it right?",
            "I made http://a/1. Is it right?\n\n#4: Which file? http://a/2",
            "Is it right?\n\n## Open\n\nhttp://a/1",
            "Is it right?\n\n- Yes\n- Still open too: http://a/1",
            "Is it right?\n\n| Open |\n|---|\n| http://a/1 |",
        ] {
            assert!(
                asks(message).is_some_and(|asks| !asks.beside.contains("http")),
                "{message}"
            );
        }
    }
}
