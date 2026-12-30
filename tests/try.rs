//! The file that `manage-templates try` writes, in a real browser: from the disk, with no board and no server.

#![allow(clippy::unwrap_used)] // test helpers panic by design; `allow-unwrap-in-tests` covers only `#[test]` fns

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "common/agents.rs"]
mod agents;
use agents::keelboard;
#[path = "common/serving.rs"]
mod serving;
#[path = "common/temp.rs"]
mod temp;

/// Writes the file for the template `name` in `tests/try/`, and gives its path.
fn tried(dir: &Path, name: &str, more: &[&str]) -> PathBuf {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/try");
    let template = from.join(name).with_extension("html");
    let out = dir.join(name).with_extension("html");
    let args = [
        &["manage-templates", "try", template.to_str().unwrap()],
        more,
    ];
    let args = [args.concat(), vec!["--out", out.to_str().unwrap()]].concat();
    let done = keelboard(&from, &args).output().unwrap();
    assert!(done.status.success(), "{done:?}");
    out
}

/// Needs Node 22 or newer and Chrome, as the page's test does (`tests/page.rs`), and a missing one fails it.
#[test]
#[ignore = "drives Chrome: cargo test --test try -- --ignored"]
fn the_file_of_try_in_a_real_browser() {
    let dir = temp::temp_dir();
    fs::create_dir_all(&dir).unwrap();
    let asks = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/try/asks.json");
    let files = [
        tried(&dir, "seats", &["--data", asks]),
        tried(&dir, "throws", &[]),
        tried(&dir, "refused", &[]),
    ];
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/try/check.mjs");
    let ran = Command::new("node").arg(script).args(files).status();
    assert!(ran.expect("node runs").success());
    fs::remove_dir_all(&dir).unwrap();
}
