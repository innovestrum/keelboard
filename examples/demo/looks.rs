//! Asks to judge how the page shows pictures: one, a few, many, lying and standing ones, and small ones.

use std::path::Path;

use keelboard::Store;
use serde_json::{json, Value};

use super::sketch::{Sketch, BUTTON, INK, LEAF, PALE};
use super::{push, Outcome, CLIP};

/// A directory with `wide-1.png`, `tall-1.png` and so on to show in place of the drawn ones, for whoever builds the
/// demo: only a real screenshot says whether its small text can be read.
const PICTURES: Option<&str> = option_env!("DEMO_PICTURES");

type Ask = fn(&mut Store) -> Outcome<Value>;

/// Each with its id and how many minutes ago it came.
const ASKS: [(&str, u32, Ask); 8] = [
    ("board-language", 1, language),
    ("start-page", 2, start_page),
    ("phone-list", 3, phones),
    ("six-looks", 4, six),
    ("mixed-shapes", 6, mixed),
    ("photo-set", 7, set),
    ("small-marks", 9, small),
    ("long-story", 10, long),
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
    let file = PICTURES.map(|dir| Path::new(dir).join(format!("{shape}-{at}.png")));
    let bytes = match file {
        Some(file) => std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?,
        None if shape == "tall" => screen(390, 844, at).png(),
        None => screen(1600, 900, at).png(),
    };
    Ok(store.put_blob(&bytes, "image/png")?.id.url())
}

/// A short clip: `clip.mp4` of that directory, or a tiny one.
pub fn clip(store: &mut Store) -> Outcome<String> {
    let file = PICTURES.map(|dir| Path::new(dir).join("clip.mp4"));
    let bytes = match file {
        Some(file) => std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?,
        None => CLIP.to_vec(),
    };
    Ok(store.put_blob(&bytes, "video/mp4")?.id.url())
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
        "title": "Язык твоей борды",
        "question": "На каком языке показывать борду?",
        "role": "engineering",
        "why": "Страница уже умеет три языка, а включить можно только один.",
        "context": [
            "Язык меняет только слова самой страницы: кнопки, подписи и ошибки. Вопросы агенты пишут так, как писали.",
            "Поменять можно в любой день, это одна настройка."
        ],
        "template": "gallery",
        "data": { "items": [
            { "file": shot(store, "wide", 1)?, "caption": "Борда на русском", "option": "a" },
            { "file": shot(store, "wide", 2)?, "caption": "Борда на украинском", "option": "b" },
            { "file": shot(store, "wide", 3)?, "caption": "Борда на английском", "option": "c" }
        ] },
        "options": [
            { "key": "a", "label": "Русский", "detail": "Как ты пишешь в чате." },
            { "key": "b", "label": "Украинский", "detail": "Все слова уже переведены и проверены." },
            { "key": "c", "label": "Английский", "detail": "Остаётся как сейчас." }
        ],
        "recommended": "a"
    }))
}

fn start_page(store: &mut Store) -> Outcome<Value> {
    Ok(json!({
        "title": "The new start page",
        "question": "Does this start page go live?",
        "role": "design",
        "context": ["The list on the left is new. Everything else has only moved."],
        "files": [{ "name": "Start page", "url": shot(store, "wide", 4)? }],
        "options": [
            { "key": "a", "label": "Put it live" },
            { "key": "b", "label": "Change something first", "detail": "Write in the note what is wrong." }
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

/// Four of them with an option, two without, and one option without a picture.
fn six(store: &mut Store) -> Outcome<Value> {
    let mut items = Vec::new();
    for (at, option) in ["a", "b", "c", "d", "", ""].into_iter().enumerate() {
        let file = shot(store, "wide", at + 1)?;
        let caption = format!("Look {}", at + 1);
        items.push(match option {
            "" => json!({ "file": file, "caption": format!("{caption}, on the archive") }),
            _ => json!({ "file": file, "caption": caption, "option": option }),
        });
    }
    Ok(json!({
        "title": "Four looks for the table",
        "question": "Which look do we build?",
        "role": "design",
        "context": ["The last two pictures show the archive, which looks the same with each of them."],
        "template": "gallery",
        "data": { "items": items },
        "options": [
            { "key": "a", "label": "Lines", "detail": "A thin line between two rows." },
            { "key": "b", "label": "Stripes", "detail": "Every second row is darker. Best for wide tables." },
            { "key": "c", "label": "Cards", "detail": "Each row is a box of its own." },
            { "key": "d", "label": "Bare", "detail": "Only room between the rows." },
            { "key": "e", "label": "Change something first", "detail": "Write in the note what is wrong." }
        ],
        "recommended": "b"
    }))
}

fn mixed(store: &mut Store) -> Outcome<Value> {
    let clip = clip(store)?;
    let tone = store.put_blob(&tone(), "audio/wav")?.id.url();
    Ok(json!({
        "title": "The page on every screen",
        "question": "Is the page good on all of them?",
        "role": "engineering",
        "template": "gallery",
        "data": { "items": [
            { "file": shot(store, "wide", 1)?, "caption": "On a large screen" },
            { "file": shot(store, "tall", 1)?, "caption": "On a phone" },
            { "file": shot(store, "wide", 5)?, "caption": "With a table" },
            { "file": clip, "caption": "How it opens, a short clip" },
            { "file": tone, "caption": "The sound of a new ask" }
        ] },
        "options": [
            { "key": "a", "label": "Good on all of them" },
            { "key": "b", "label": "One of them needs work", "detail": "Write in the note which one." }
        ]
    }))
}

/// A second of an even tone: WAV, one byte a sample.
fn tone() -> Vec<u8> {
    const RATE: u32 = 8_000;
    let samples = (0..RATE).map(|at| if at / 9 % 2 == 0 { 118 } else { 138 });
    let rate = RATE.to_le_bytes();
    let head: [&[u8]; 9] = [
        b"RIFF",
        &(36 + RATE).to_le_bytes(),
        b"WAVEfmt ",
        &[16, 0, 0, 0, 1, 0, 1, 0],
        &rate,
        &rate,
        &[1, 0, 8, 0],
        b"data",
        &rate,
    ];
    head.concat().into_iter().chain(samples).collect()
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

/// Pictures that have no more to show in a larger place.
fn small(store: &mut Store) -> Outcome<Value> {
    let mut items = Vec::new();
    for (key, colour) in [("a", LEAF), ("b", BUTTON), ("c", PALE)] {
        let mark = Sketch::new(240, 160)
            .draw([0, 0, 240, 160], INK)
            .draw([80, 40, 80, 80], colour);
        let file = store.put_blob(&mark.png(), "image/png")?.id.url();
        items.push(json!({ "file": file, "option": key }));
    }
    Ok(json!({
        "title": "The colour of the mark",
        "question": "Which colour has the mark?",
        "role": "design",
        "template": "gallery",
        "data": { "items": items },
        "options": [
            { "key": "a", "label": "Green" }, { "key": "b", "label": "Orange" }, { "key": "c", "label": "Grey" }
        ]
    }))
}

fn long(store: &mut Store) -> Outcome<Value> {
    let story = "The list of asks grew with every role that joined, and the owner looks for the one that matters among thirty titles. We tried it with a week of real asks, and each time counted how long it takes to find a given one. ";
    let detail = "Every ask keeps its place until it is answered, so nothing jumps while you read. A new one comes in at the end, and the group of its topic moves along with it. On a phone it is the same list in a strip, and the filter by role stands above it. ";
    Ok(json!({
        "title": "How the list is sorted",
        "question": "Which order do we take?",
        "role": "product",
        "why": story.repeat(2).trim(),
        "context": [story.repeat(3).trim(), story.repeat(4).trim(), story.repeat(3).trim(), story.repeat(5).trim()],
        "template": "gallery",
        "data": { "items": [
            { "file": shot(store, "wide", 4)?, "caption": "By age, the oldest ask first, and the ones about one topic stand together in a group with a heading", "option": "a" },
            { "file": shot(store, "wide", 5)?, "caption": "By role", "option": "b" },
            { "file": shot(store, "wide", 6)?, "caption": "By what waits longest", "option": "c" }
        ] },
        "options": [
            { "key": "a", "label": "By age, in groups of one topic", "detail": detail.repeat(2).trim() },
            { "key": "b", "label": "By role", "detail": detail.trim() },
            { "key": "c", "label": "By what waits longest", "detail": "The ask that holds up the most work is first." },
            { "key": "d", "label": "Change something first", "detail": "Write in the note what is wrong. We mend it and show it again." }
        ],
        "recommended": "a"
    }))
}
