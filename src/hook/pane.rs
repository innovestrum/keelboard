//! What the plugin's pane has to know before it can ask the board itself (ADR-0030): where that is, and the words to
//! speak in. The plugin asks for it once for each Claude Code, and nothing waits for it.

use std::env;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::config::{
    is_attended, is_in_background, plugin_project, switch, ClientConfig, ClientConfigError,
    Settings, LANGUAGE, PANE, URL,
};
use crate::language::Language;
use crate::project::{self, Place};

/// The hook that starts the board, and writes down a new project, runs at the same moment.
const COMES_UP: Duration = Duration::from_secs(5);
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// `None` where there is no pane: the project is left out or is none, somebody has turned the pane off, or nobody is
/// there to see it.
pub fn pane() -> Option<Value> {
    let (folder, _) = plugin_project()?;
    if !is_attended() || is_in_background() {
        return None;
    }
    let until = Instant::now() + COMES_UP;
    loop {
        let here = project::place(&folder);
        if matches!(here, Place::LeftOut | Place::Nowhere) || !is_pane_on(&here) {
            return None;
        }
        let address = match ClientConfig::for_project(&folder) {
            Ok(config) => format!("http://{}", config.address.authority()),
            Err(ClientConfigError::NotRunning(_) | ClientConfigError::NotConnected(_))
                if Instant::now() < until =>
            {
                thread::sleep(LOOK_EVERY);
                continue;
            }
            // It is off, and may come yet.
            Err(ClientConfigError::NotRunning(_)) => board_of(&here).remove(URL)?,
            // Among them a board on another computer, or one that takes a key.
            Err(_) => return None,
        };
        return Some(json!({
            "board": address,
            "language": language(&here),
            "words": words(),
        }));
    }
}

/// What the session says goes before what the project says, and that before what is said for all of them.
pub(crate) fn is_pane_on(here: &Place) -> bool {
    let of_project = match here {
        Place::Own(project) => project.for_a_caller(),
        Place::Member(member) => member.for_a_caller(),
        _ => Settings::new(),
    };
    let of_all = project::the_board().map(|board| board.for_a_caller());
    let written = [Some(of_project), of_all].into_iter().flatten();
    let written = written.filter_map(|mut settings| settings.remove(PANE));
    let mut said = env::var(PANE).into_iter().chain(written);
    said.find_map(|said| switch(&said)).unwrap_or(true)
}

/// The settings of the board that the project is on, with its address.
fn board_of(here: &Place) -> Settings {
    match here {
        Place::Own(project) => project.for_a_caller(),
        _ => project::the_board().map_or_else(Settings::new, |board| board.for_a_caller()),
    }
}

/// As it is written down. A board that is started elsewhere says its own with each reply.
fn language(here: &Place) -> &'static str {
    let written = board_of(here).remove(LANGUAGE);
    let known = written.and_then(|code| Language::from_code(&code));
    known.unwrap_or_default().code()
}

fn words() -> Map<String, Value> {
    let words = Language::ALL.map(|l| (l.code().to_owned(), l.words_in_pane().into()));
    words.into_iter().collect()
}
