//! Asks with pictures of screens: three that lie, three that stand, and a set of 25.

use keelboard::Store;
use serde_json::{json, Value};

use super::sketch::{Sketch, BUTTON, INK, LEAF, PALE};
use super::{push, Outcome};

type Ask = fn(&mut Store) -> Outcome<Value>;

/// Each with its id and how many minutes ago it came.
const ASKS: [(&str, u32, Ask); 3] = [
    ("board-language", 1, language),
    ("phone-list", 3, phones),
    ("photo-set", 7, set),
];

pub fn seed(store: &mut Store) -> Outcome<()> {
    for (id, minutes, ask) in ASKS {
        let ask = ask(store)?;
        push(store, id, minutes, ask)?;
    }
    Ok(())
}

/// The address of a picture as wide as a screen, or as high as a phone.
fn shot(store: &mut Store, shape: &str, at: usize) -> Outcome<String> {
    let screen = match shape {
        "tall" => screen(390, 844, at),
        _ => screen(1600, 900, at),
    };
    Ok(store.put_blob(&screen.png(), "image/png")?.id.url())
}

/// A dark page with a list, a text and a button, each `at` in another place.
fn screen(width: usize, height: usize, at: usize) -> Sketch {
    let (row, side) = (height / 14, width / 5);
    (1..12)
        .fold(
            Sketch::new(width, height).draw([0, 0, width, height], INK),
            |page, n| {
                page.draw([width / 40, n * row, side * 3 / 4, row / 3], PALE)
                    .draw(
                        [side + width / 20, n * row, side * (1 + (n + at) % 3), 6],
                        PALE,
                    )
            },
        )
        .draw([side + width / 20, row * (at + 1), side * 2, row * 3], LEAF)
        .draw([width * 4 / 5, row * 12, width / 6, row], BUTTON)
}

fn language(store: &mut Store) -> Outcome<Value> {
    Ok(json!({
        "title": "The language of your board",
        "question": "In which language does the board speak?",
        "role": "engineering",
        "why": "The page knows three languages, and a board has one of them.",
        "context": [
            "It changes only the page's own words: buttons, labels and errors. Agents write their asks as before.",
            "You can change it any day, it is one setting."
        ],
        "template": "gallery",
        "data": { "items": [
            { "file": shot(store, "wide", 1)?, "caption": "In English", "option": "a" },
            { "file": shot(store, "wide", 2)?, "caption": "In Ukrainian", "option": "b" },
            { "file": shot(store, "wide", 3)?, "caption": "In Russian", "option": "c" }
        ] },
        "options": [
            { "key": "a", "label": "English", "detail": "It stays as it is." },
            { "key": "b", "label": "Ukrainian", "detail": "All words are translated and checked." },
            { "key": "c", "label": "Russian", "detail": "The same." }
        ],
        "recommended": "a"
    }))
}

fn phones(store: &mut Store) -> Outcome<Value> {
    Ok(json!({
        "title": "The list on a phone",
        "question": "Which list do we take for phones?",
        "role": "design",
        "context": ["All three have the same asks in them."],
        "template": "gallery",
        "data": { "items": [
            { "file": shot(store, "tall", 1)?, "caption": "A strip above", "option": "a" },
            { "file": shot(store, "tall", 2)?, "caption": "A strip with a filter", "option": "b" },
            { "file": shot(store, "tall", 3)?, "caption": "One after the other", "option": "c" }
        ] },
        "options": [
            { "key": "a", "label": "A strip", "detail": "The question starts high on the screen." },
            { "key": "b", "label": "A strip and a filter", "detail": "One more row, for boards with several roles." },
            { "key": "c", "label": "A plain list", "detail": "The question comes after all the titles." }
        ]
    }))
}

fn set(store: &mut Store) -> Outcome<Value> {
    let mut items = Vec::new();
    for at in 0..25 {
        let file = shot(store, "wide", at % 6 + 1)?;
        items.push(json!({ "file": file, "caption": format!("Page {}", at + 1) }));
    }
    Ok(json!({
        "title": "All pages in the new look",
        "question": "Is any of these pages broken?",
        "role": "engineering",
        "context": ["Each page once, as it is after the change."],
        "template": "gallery",
        "data": { "items": items },
        "options": [
            { "key": "a", "label": "All of them are fine" },
            { "key": "b", "label": "Some are broken", "detail": "Write in the note which ones." }
        ]
    }))
}
