//! A board with sample asks, to try the owner's page before agents can put up asks (#15):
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
use keelboard::{Access, Api, Config, Limits, Role, Store};
use serde_json::{json, Value};

const LATE: Duration = Duration::from_secs(10);
const CHART: &[u8] = include_bytes!("demo/checkout-errors.png");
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
        "refs": { "topic": "checkout" },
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
        "context": ["The carrier raised the price for large parcels. About one order in twenty is affected."],
        "files": [{ "name": "carrier-prices.csv", "url": prices }],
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
    Ok(store)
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
