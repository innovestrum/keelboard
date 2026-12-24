//! A board with sample asks, to try the owner's page:
//!
//! ```sh
//! cargo run --example demo
//! ```
//!
//! It prints the owner's key to sign in with. The board lives in a temporary directory and goes away
//! at Ctrl-C. A few seconds after the start one more ask arrives, without a reload.

use std::error::Error;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use keelboard::http::{router, Board, HostPolicy};
use keelboard::server::serve;
use keelboard::{Access, AnswerIn, Api, Config, Limits, Role, Store};
use serde_json::{json, Value};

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
        bind: Ipv4Addr::LOCALHOST.into(),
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
    let addr = SocketAddr::new(config.bind, config.port);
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
    let key = Access::open(&config.data_dir)?.new_owner_key()?;
    let board = Board::new(store);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        println!(
            "Open http://{} and sign in with this key:",
            listener.local_addr()?
        );
        println!("{}", key.reveal());
        println!("One more ask arrives in {LATE:?}. Ctrl-C stops the demo.");
        let listener = tokio::net::TcpListener::from_std(listener)?;
        let app = router(
            board.clone(),
            HostPolicy::new(&config.allowed_hosts),
            Api::from(config),
        );
        let late = tokio::spawn(push_late(board.clone()));
        let stop = async {
            if let Err(e) = tokio::signal::ctrl_c().await {
                eprintln!("demo: can't wait for Ctrl-C: {e}");
            }
        };
        serve(listener, app, &board, Limits::from(config), stop).await?;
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
        "title": "Winter opening hours",
        "question": "Do we close the shop on Mondays in January?",
        "role": "product",
        "context": ["Last January, Mondays brought 3% of the week's orders."],
        "options": [
            { "key": "a", "label": "Close on Mondays", "detail": "Saves one shift a week. Online orders go on." },
            { "key": "b", "label": "Stay open", "detail": "Nothing changes." }
        ],
        "recommended": "a"
    });
    let pushed = board.call_once(|store| push(store, "winter-hours", 0, ask));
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

/// A set to go through, with a clip in it, and options that stand beside it.
fn seed_set(store: &mut Store) -> Outcome<()> {
    let clip = store.put_blob(CLIP, "video/mp4")?.id.url();
    let mut items = vec![json!({ "file": clip, "caption": "Watering, a short clip" })];
    for (at, colour) in [LEAF, BUTTON, INK, WHITE].into_iter().enumerate() {
        let photo = Sketch::new(480, 320)
            .draw([0, 0, 480, 320], PALE)
            .draw([60 + at * 60, 40, 160, 240], colour);
        let photo = store.put_blob(&photo.png(), "image/png")?.id.url();
        items.push(json!({ "file": photo, "caption": format!("Photo {}", at + 1) }));
    }
    let photos = json!({
        "title": "Photos for the spring page",
        "question": "Is this set good enough to publish?",
        "role": "design",
        "refs": { "topic": "Spring page" },
        "template": "gallery",
        "data": { "items": items },
        "options": [
            { "key": "a", "label": "Publish all of them" },
            { "key": "b", "label": "Take new ones", "detail": "The photographer comes next week." }
        ]
    });
    push(store, "spring-photos", 41, photos)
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
    let [left, top, wide, high] = photo;
    Sketch::new(640, 400)
        .draw([0, 0, 640, 50], INK)
        .draw(photo, PALE)
        .draw(
            [left + wide / 4, top + high / 5, wide / 2, high * 3 / 5],
            LEAF,
        )
        .draw([x, y, width / 2, line + 4], INK)
        .draw([x, y + 28, width, line], PALE)
        .draw([x, y + 48, width * 3 / 4, line], PALE)
        .draw([x, y + 66, 130, 24], BUTTON)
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
