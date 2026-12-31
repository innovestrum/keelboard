//! The question at the end of a session's message, and the turns that have ended since (ADR-0032). The hooks of a session
//! are processes of their own, several at once, and leave word for each other here.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::PathBuf;

use super::{folder, make, plain};
use crate::store::is_id;

/// Before a turn that counts.
const COUNTS: &str = "+";

/// Notes the question that this turn has ended with, by the id of its ask, and waits until it is [`alone`].
pub(crate) fn asks_this(id: &str, ask: &str, turn: &str) -> io::Result<File> {
    note(id, ask)?;
    // Without it no turn is counted, and the line stays.
    let _ = turns_since(id, ask).map(|turns| {
        File::options().append(true).create(true).open(&turns)?;
        add(turns, "", turn)
    });
    alone(id)
}

/// Waits until no other hook of the session is putting a question up or taking it off, and keeps them waiting.
pub(crate) fn alone(id: &str) -> io::Result<File> {
    let folder = folder().ok_or(io::ErrorKind::NotFound)?;
    let turn = File::open(folder.join(asked_by(id)))?;
    turn.lock()?;
    Ok(turn)
}

/// The owner has written since, or is through with that conversation.
pub(crate) fn asks_nothing(id: &str) -> io::Result<()> {
    note(id, "")
}

/// Whether it is another one by now. Where nothing could be noted, that isn't known.
pub(crate) fn asks_another(id: &str, ask: &str) -> bool {
    last(id).is_some_and(|last| last != ask)
}

/// A turn has ended without a question. Returns the one that the session asked last, and how many turns have ended since,
/// each counted once. `None` if the owner has written since, or the count is over.
pub(crate) fn ends(id: &str, turn: &str) -> Option<(String, usize)> {
    let ask = last(id)?;
    let turns = turns_since(id, &ask)?;
    add(turns.clone(), COUNTS, turn).ok()?;
    let noted = fs::read_to_string(turns).ok()?;
    let noted: HashSet<_> = noted.lines().collect();
    let ended = noted.iter().filter_map(|turn| turn.strip_prefix(COUNTS));
    let count = ended.filter(|turn| !noted.contains(turn)).count();
    Some((ask, count))
}

/// This turn isn't to be counted, whenever it ends.
pub(crate) fn leaves_out(id: &str, turn: &str) {
    let turns = last(id).and_then(|ask| turns_since(id, &ask));
    let _ = turns.map(|turns| add(turns, "", turn));
}

/// Nothing is counted any more until the next question.
pub(crate) fn count_is_over(id: &str, ask: &str) {
    let _ = turns_since(id, ask).map(fs::remove_file);
}

fn note(id: &str, ask: &str) -> io::Result<()> {
    if let Some(before) = last(id).filter(|before| before != ask) {
        count_is_over(id, &before);
    }
    let folder = folder().ok_or(io::ErrorKind::NotFound)?;
    make(&folder)?;
    fs::write(folder.join(asked_by(id)), ask)
}

fn last(id: &str) -> Option<String> {
    fs::read_to_string(folder()?.join(asked_by(id))).ok()
}

/// Only where a question has begun the file. In one write: two hooks can come at once.
fn add(turns: PathBuf, sign: &str, turn: &str) -> io::Result<()> {
    let turn = plain(turn);
    if turn.is_empty() {
        // One that has no name can't be told from the others.
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut turns = File::options().append(true).open(turns)?;
    turns.write_all(format!("{sign}{turn}\n").as_bytes())
}

fn asked_by(id: &str) -> String {
    format!("asks-{}", plain(id))
}

/// One for each question, so that a hook which comes late counts for no other.
fn turns_since(id: &str, ask: &str) -> Option<PathBuf> {
    let name = is_id(ask).then(|| format!("{}.{ask}.turns", plain(id)))?;
    Some(folder()?.join(name))
}
