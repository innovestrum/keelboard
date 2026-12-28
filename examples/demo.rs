//! A board with sample asks, to try the owner's page:
//!
//! ```sh
//! cargo run --example demo
//! ```
//!
//! It needs no key, as every board on its own computer. The board lives in a temporary directory and goes away
//! at Ctrl-C. A few seconds after the start one more ask arrives, without a reload.

use std::error::Error;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use keelboard::http::{router, Board, HostPolicy};
use keelboard::server::serve;
use keelboard::{AnswerIn, Api, Config, Door, Limits, Relayed, Role, Store};
use serde_json::{json, Value};

#[path = "demo/looks.rs"]
mod looks;
#[path = "demo/sketch.rs"]
mod sketch;
use sketch::{Sketch, BUTTON, INK, LEAF, PALE, WHITE};

const LATE: Duration = Duration::from_secs(10);
/// Where a ref named `issue` leads, unless `KEELBOARD_REF_LINKS` says something else.
const ISSUES: &str = "https://example.org/garden-shop/issues/{}";
const CHART: &[u8] = include_bytes!("demo/checkout-errors.png");
const CLIP: &[u8] = include_bytes!("../tests/page/clip.mp4");
const PRICES: &[u8] =
    b"parcel,old price,new price\nup to 1.5 m,6.90,6.90\nover 1.5 m,14.90,29.90\n";

type Outcome<T> = Result<T, Box<dyn Error + Send + Sync>>;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("demo: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Outcome<()> {
    let env = Config::from_env()?;
    let config = Config {
        // Samples only, and only for this computer, whatever the environment says.
        home_bind: Ipv4Addr::LOCALHOST.into(),
        data_dir: std::env::temp_dir().join(format!("keelboard-demo-{}", std::process::id())),
        project_name: Some(env.project_name.clone().unwrap_or("Garden shop".into())),
        ref_links: match env.ref_links.is_empty() {
            true => [("issue".into(), ISSUES.into())].into(),
            false => env.ref_links.clone(),
        },
        ..env
    };
    // Before anything is written, so a taken port leaves nothing behind.
    let listener = listen(&config)?;
    std::fs::create_dir_all(&config.data_dir)?;
    let served = seed(&config.db_path()).and_then(|store| show(store, listener, &config));
    if let Err(e) = std::fs::remove_dir_all(&config.data_dir) {
        eprintln!("demo: {} is left behind: {e}", config.data_dir.display());
    }
    served
}

fn listen(config: &Config) -> Outcome<TcpListener> {
    let addr = SocketAddr::new(config.home_bind, config.port);
    let listener = TcpListener::bind(addr).map_err(|e| match e.kind() {
        ErrorKind::AddrInUse => format!(
            "port {} is taken by another program. Choose another one, for example:\n  \
             KEELBOARD_PORT=8099 cargo run --example demo",
            config.port
        ),
        _ => format!("can't listen on {addr}: {e}"),
    })?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

fn show(store: Store, listener: TcpListener, config: &Config) -> Outcome<()> {
    let board = Board::new(store);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        println!("Open http://{}", listener.local_addr()?);
        println!("One more ask arrives in {LATE:?}. Ctrl-C stops the demo.");
        let listener = tokio::net::TcpListener::from_std(listener)?;
        let app = router(
            board.clone(),
            HostPolicy::new(&[]),
            Api {
                door: Door::home(&config.data_dir, false),
                ..Api::from(config)
            },
        );
        let late = tokio::spawn(push_late(board.clone()));
        let stop = async {
            if let Err(e) = tokio::signal::ctrl_c().await {
                eprintln!("demo: can't wait for Ctrl-C: {e}");
            }
        };
        serve(vec![(listener, app)], &board, Limits::from(config), stop).await?;
        late.abort();
        Outcome::Ok(())
    })?;
    if let Some(store) = board.take() {
        store.shutdown()?;
    }
    println!("Stopped.");
    Ok(())
}

async fn push_late(board: Board) {
    tokio::time::sleep(LATE).await;
    let ask = json!({
        "title": "Pages to translate",
        "question": "Which pages do we translate first?",
        "role": "product",
        "why": "The shop opens in Poland in March, and the translator starts on Monday.",
        "template": "table",
        "data": {
            "head": ["Page", "Words", "Days", "Visitors a month"],
            "rows": [["Home page", "400", "1", "9,100"], ["Plant pages", "38,000", "14", "6,400"], ["Checkout", "900", "2", "1,200"], ["Care guides", "15,000", "6", "3,800"]]
        },
        "several": true,
        "options": [
            { "key": "a", "label": "Home page", "detail": "Everybody sees it first." },
            { "key": "b", "label": "Plant pages", "detail": "The rest waits for two weeks then." },
            { "key": "c", "label": "Checkout", "detail": "Buyers give up where they don't understand." },
            { "key": "d", "label": "Care guides", "detail": "Search engines bring readers to them." }
        ],
        "recommended": "c"
    });
    let pushed = board.call_once(|store| push(store, "translate-first", 0, ask));
    match pushed.await {
        Ok(Ok(())) => println!("One more ask is on the board."),
        Ok(Err(e)) => eprintln!("demo: the late ask: {e}"),
        Err(e) => eprintln!("demo: the late ask: {e}"),
    }
}

fn seed(db: &Path) -> Outcome<Store> {
    let mut store = Store::open(db)?;
    let chart = store.put_blob(CHART, "image/png")?.id.url();
    let prices = store.put_blob(PRICES, "text/csv")?.id.url();
    let guests = json!({
        "title": "Guest orders at checkout",
        "question": "Do we keep orders without an account?",
        "role": "engineering",
        "why": "Half of last month's checkout errors came from guest orders, and the spring sale starts in two weeks.",
        "blocks": "The new checkout page.",
        "refs": { "topic": "Checkout", "issue": "118", "resume": "agent-7" },
        "context": ["Repairing guest orders takes a week. Removing them takes an hour, but it changes what the shop offers."],
        "files": [{ "name": "Checkout errors by order type", "url": chart }],
        "options": [
            { "key": "a", "label": "Keep and repair them", "detail": "One week of work. Nothing changes for customers." },
            { "key": "b", "label": "Remove them", "detail": "One hour of work. Every customer must create an account." }
        ],
        "recommended": "a"
    });
    let delivery = json!({
        "title": "Delivery price for large plants",
        "question": "Who pays the extra delivery cost for plants over 1.5 m?",
        "role": "product",
        "refs": { "issue": "97" },
        "context": ["The carrier raised the price for large parcels. About one order in twenty is affected."],
        "files": [{ "name": "carrier-prices.csv", "url": prices }],
        "template": "table",
        "data": {
            "caption": "What each way brings in a year",
            "head": ["Who pays", "Large orders", "Delivery cost", "Left for us"],
            "rows": [["The shop pays", "110", "€1,650", "€8,250"], ["The customer pays", "96", "€0", "€8,640"], ["Stop selling them online", "30", "€0", "€2,700"]],
            "options": ["a", "b", "c"]
        },
        "options": [
            { "key": "a", "label": "The shop pays", "detail": "Prices stay simple. We earn less on large plants." },
            { "key": "b", "label": "The customer pays", "detail": "The exact cost is shown before payment." },
            { "key": "c", "label": "Stop selling them online", "detail": "Pickup in the shop only." }
        ],
        "recommended": "b"
    });
    let payment = json!({
        "title": "New payment provider",
        "question": "Can we add a second payment provider?",
        "role": "engineering",
        "refs": { "topic": "Checkout", "issue": "121", "offer": "https://example.com/payments/offers/2027?plan=backup" },
        "context": ["The current one was down twice this month. A second one means a new contract and a monthly fee."],
        "options": [
            { "key": "a", "label": "Add it as a backup", "detail": "It is used only when the first one fails." },
            { "key": "b", "label": "Stay with one", "detail": "No new cost. Checkout stops when the provider is down." }
        ],
        "recommended": "a"
    });
    push(&mut store, "guest-orders", 12, guests)?;
    push(&mut store, "large-plants", 60, delivery)?;
    push(&mut store, "second-provider", 26 * 60, payment)?;
    seed_pictures(&mut store)?;
    seed_texts(&mut store)?;
    looks::seed(&mut store)?;
    seed_archive(&mut store)?;
    Ok(store)
}

/// One ask for each of the two templates that show pictures.
fn seed_pictures(store: &mut Store) -> Outcome<()> {
    let mut sketch = |sketch: Sketch| -> Outcome<Value> {
        Ok(json!(store.put_blob(&sketch.png(), "image/png")?.id.url()))
    };
    let basket = json!({
        "title": "The basket on a phone",
        "question": "Does the new basket go live?",
        "role": "engineering",
        "refs": { "topic": "Checkout", "pr": "https://example.org/garden-shop/pull/124" },
        "why": "Four of ten buyers don't get as far as paying.",
        "context": ["The button to pay stands above the list now, not below it."],
        "template": "compare",
        "data": {
            "pairs": [{ "caption": "The basket", "before": sketch(basket(600))?, "after": sketch(basket(90))? }],
            "options": ["b", "a"]
        },
        "options": [
            { "key": "a", "label": "Put it live", "detail": "Today, for everybody." },
            { "key": "b", "label": "Keep the old one", "detail": "Nothing changes." }
        ],
        "recommended": "a"
    });
    let plant = json!({
        "title": "The page of a plant",
        "question": "Which layout do we build?",
        "role": "design",
        "refs": { "topic": "Spring page", "issue": "109" },
        "template": "gallery",
        "data": { "items": [
            { "file": sketch(plant_page([20, 70, 600, 210], [20, 300, 600, 10]))?, "caption": "One wide photo", "option": "a" },
            { "file": sketch(plant_page([20, 70, 290, 310], [330, 70, 290, 10]))?, "caption": "Photo on the left", "option": "b" },
            { "file": sketch(plant_page([330, 70, 290, 310], [20, 70, 290, 10]))?, "caption": "Photo on the right", "option": "c" }
        ] },
        "options": [
            { "key": "a", "label": "Wide photo", "detail": "The plant is seen first, the price below it." },
            { "key": "b", "label": "Photo left", "detail": "Photo and price at one glance." },
            { "key": "c", "label": "Photo right", "detail": "The text is read first." }
        ],
        "recommended": "b"
    });
    push(store, "basket", 5, basket)?;
    push(store, "plant-page", 34, plant)?;
    seed_set(store)
}

/// A set to go through, with a clip in it, of which the owner chooses several beside it.
fn seed_set(store: &mut Store) -> Outcome<()> {
    let clip = store.put_blob(CLIP, "video/mp4")?.id.url();
    let mut items = Vec::new();
    for (at, colour) in [LEAF, BUTTON, INK, WHITE].into_iter().enumerate() {
        let photo = Sketch::new(1600, 900)
            .draw([0, 0, 1600, 900], PALE)
            .draw([240 + at * 240, 110, 480, 680], colour);
        let photo = store.put_blob(&photo.png(), "image/png")?.id.url();
        items.push(json!({ "file": photo, "caption": format!("Photo {}", at + 1) }));
    }
    items.push(json!({ "file": clip, "caption": "Watering, a short clip" }));
    let photos = json!({
        "title": "Photos for the spring page",
        "question": "Which of them do we publish?",
        "role": "design",
        "refs": { "topic": "Spring page" },
        "template": "gallery",
        "data": { "items": items },
        "several": true,
        "options": [
            { "key": "a", "label": "Photo 1" },
            { "key": "b", "label": "Photo 2" },
            { "key": "c", "label": "Photo 3" },
            { "key": "d", "label": "Photo 4" },
            { "key": "e", "label": "The clip" }
        ]
    });
    push(store, "spring-photos", 41, photos)
}

/// Two long texts: one with pictures of several shapes, which stand beside it in a wide window, and one alone.
fn seed_texts(store: &mut Store) -> Outcome<()> {
    let screens = [
        (
            "Wide photo",
            Some("a"),
            plant_page([20, 70, 600, 210], [20, 300, 600, 10]),
        ),
        (
            "Photo on the left",
            Some("b"),
            plant_page([20, 70, 290, 310], [330, 70, 290, 10]),
        ),
        (
            "The same with the photo on the right",
            None,
            plant_page([330, 70, 290, 310], [20, 70, 290, 10]),
        ),
        (
            "On a tablet",
            None,
            plant_page([20, 70, 600, 250], [20, 340, 600, 6]),
        ),
        ("On a phone, the button below", None, basket(600)),
        ("On a phone, the button on top", None, basket(90)),
    ];
    let mut items = Vec::new();
    for (caption, option, sketch) in screens {
        let file = store.put_blob(&sketch.png(), "image/png")?.id.url();
        items.push(json!({ "file": file, "caption": caption, "option": option }));
    }
    let shop = json!({
        "title": "The new look of the shop",
        "question": "Do we take this look, and with which photo?",
        "role": "design",
        "why": "The spring sale brings most of the year's new customers, and four of ten leave the page of a plant without a look at the price.",
        "blocks": "The photographer, who needs to know the shape of the photos.",
        "refs": { "topic": "Spring page", "issue": "112" },
        "context": [
            "What is new:\n1. The photo comes first, then the name and the price in one line.\n2. The button to buy stands in one place on every page.\n3. What fits the plant, such as a pot or soil, stands below it and not in a window of its own.\n4. On a phone the button stays in sight while the page scrolls.\n5. The colours are the ones of the shop in town.",
            "What you agree to:\n1. The old pages go. A link to one leads to the new page of the same plant.\n2. Reviews move below the texts, and only the newest three show at first.\n3. The size of a plant stands in centimetres, also in the newsletter.\n4. We take new photos of the forty plants that sell best. The others keep theirs.",
            "Tried with twelve customers in the shop: ten found the price at once, before it was six. Nobody has tried it with a screen reader yet, and the search is as it was."
        ],
        "template": "gallery",
        "data": { "items": items },
        "options": [
            { "key": "a", "label": "Take it, with the wide photo", "detail": "The plant is seen first. The price is lower on the page, on a small phone below the first screen." },
            { "key": "b", "label": "Take it, with the photo on the left", "detail": "Photo and price at one glance. On a phone it looks the same as the other one." },
            { "key": "c", "label": "Change something first", "detail": "Write in the note what is wrong. We mend it and show it again." }
        ],
        "recommended": "a"
    });
    push(store, "new-look", 8, shop)?;
    push(store, "returns", 95, returns())
}

/// Text only.
fn returns() -> Value {
    json!({
        "title": "Plants that customers send back",
        "question": "Do we take back plants that have died?",
        "role": "product",
        "why": "Eleven customers have asked for their money back this autumn, and each time somebody decides anew.",
        "blocks": "The text on the page about returns.",
        "context": [
            "Today we take back a plant within two weeks if it came damaged. About one that died later the page says nothing. Seven of the eleven got their money, four a new plant, and two of them wrote that they had waited a week for an answer.",
            "What others do:\n1. The two large shops give a year on trees and shrubs, and nothing on house plants.\n2. The nursery in town gives thirty days on everything, for a photo.\n3. Most small shops say nothing, as we do.",
            "What it costs: one plant in thirty dies in its first month, mostly from too much water. At our prices that is about €140 a month if everybody asks, and so far one in five does.",
            "Whatever you choose goes on the page, into the mail that comes with the parcel, and into the answers that we have ready."
        ],
        "options": [
            { "key": "a", "label": "Thirty days, for a photo", "detail": "A new plant or the money. About €30 a month as things are." },
            { "key": "b", "label": "Only trees and shrubs, for a year", "detail": "As the large shops do. House plants stay without." },
            { "key": "c", "label": "Stay with damaged ones", "detail": "The page then says so clearly." }
        ],
        "recommended": "a"
    })
}

/// A phone's screen: three things in the basket, and the button to pay at `pay`.
fn basket(pay: usize) -> Sketch {
    let screen = Sketch::new(360, 660).draw([0, 0, 360, 60], LEAF);
    let list = if pay < 200 { 170 } else { 90 };
    (0..3)
        .map(|i| list + i * 150)
        .fold(screen, |screen, y| {
            screen
                .draw([20, y, 110, 120], PALE)
                .draw([45, y + 25, 60, 70], LEAF)
                .draw([150, y + 10, 170, 12], INK)
                .draw([150, y + 38, 120, 10], PALE)
                .draw([150, y + 90, 60, 12], INK)
        })
        .draw([20, pay, 320, 46], BUTTON)
}

/// A wide page: the photo in one box, and lines of text that start with another.
fn plant_page(photo: [usize; 4], [x, y, width, line]: [usize; 4]) -> Sketch {
    const SCALE: usize = 2;
    let [left, top, wide, high] = photo;
    let boxes = [
        ([0, 0, 640, 400], WHITE),
        ([0, 0, 640, 50], INK),
        (photo, PALE),
        (
            [left + wide / 4, top + high / 5, wide / 2, high * 3 / 5],
            LEAF,
        ),
        ([x, y, width / 2, line + 4], INK),
        ([x, y + 28, width, line], PALE),
        ([x, y + 48, width * 3 / 4, line], PALE),
        ([x, y + 66, 130, 24], BUTTON),
    ];
    let page = Sketch::new(640 * SCALE, 400 * SCALE);
    boxes.into_iter().fold(page, |page, (place, colour)| {
        page.draw(place.map(|n| n * SCALE), colour)
    })
}

/// One ask for each way to end.
fn seed_archive(store: &mut Store) -> Outcome<()> {
    let role = Role::new("engineering")?;
    for (id, title, question, options) in [
        (
            "order-numbers",
            "Order numbers",
            "Do order numbers start again each year?",
            ["Start again", "Go on counting"],
        ),
        (
            "photo-size",
            "Photos of plants",
            "How large may a photo on the page be?",
            ["Up to 1 MB", "Up to 3 MB"],
        ),
        (
            "newsletter",
            "Newsletter on Mondays",
            "Do we move the newsletter to Mondays?",
            ["Move it", "Leave it on Fridays"],
        ),
        (
            "gift-cards",
            "Gift cards for Christmas",
            "Do we sell gift cards this year?",
            ["Yes", "Not this year"],
        ),
        (
            "wrapping",
            "Wrapping for small plants",
            "What do we wrap small plants in?",
            ["Paper", "A box"],
        ),
    ] {
        let [a, b] = options.map(|label| json!(label));
        let options = json!([{ "key": "a", "label": a }, { "key": "b", "label": b }]);
        let ask = json!({ "title": title, "question": question, "role": "engineering", "options": options });
        push(store, id, 180, ask)?;
    }
    let link = "https://example.org/garden-shop/issues/41";
    settle(store, "order-numbers", Some("b"), "", link)?;
    let own_words = "As small as it goes without looking blurred on a phone.";
    settle(
        store,
        "photo-size",
        None,
        own_words,
        "docs/decisions/12-photos.md",
    )?;
    let reason = "The newsletter tool can't send on Mondays, so there is nothing to choose.";
    store.withdraw(&role, "newsletter", 1, reason)?;
    store.remove("gift-cards", None)?;
    let relayed = Relayed {
        id: "wrapping".into(),
        version: 1,
        choice: Some("a".into()),
        choices: None,
        quote: Some("Paper, but only until the frost comes.".into()),
        link: Some("https://chat.example.org/garden-shop/917".into()),
        record: Some("docs/decisions/14-wrapping.md".into()),
        later: false,
    };
    store.relay(&role, relayed)?;
    Ok(())
}

/// Answers as the owner would, and settles as the agent.
fn settle(
    store: &mut Store,
    id: &str,
    choice: Option<&str>,
    note: &str,
    record: &str,
) -> Outcome<()> {
    let ask = store.ask(id)?.ok_or("the demo's own ask")?;
    let answer = AnswerIn {
        ask_version: ask.version,
        choice: choice.map(Into::into),
        note: note.into(),
        for_created_at: ask.doc["createdAt"].as_str().unwrap_or_default().into(),
        ..AnswerIn::default()
    };
    let version = store.answer_ask(id, answer)?.version;
    store.settle(&Role::new("engineering")?, id, Some(version), Some(record))?;
    Ok(())
}

/// Puts up an open ask as if it had come `minutes` ago, under the role it names.
fn push(store: &mut Store, id: &str, minutes: u32, mut ask: Value) -> Outcome<()> {
    let role = Role::new(ask["role"].as_str().unwrap_or_default())?;
    ask["status"] = "open".into();
    ask["createdAt"] = time_ago(minutes)?.into();
    store.push(&role, id, ask, None)?;
    Ok(())
}

/// SQLite formats the time, so the demo needs no crate for it.
fn time_ago(minutes: u32) -> Outcome<String> {
    let sql = "select strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?1)";
    let conn = rusqlite::Connection::open_in_memory()?;
    Ok(conn.query_row(sql, [format!("-{minutes} minutes")], |r| r.get(0))?)
}
