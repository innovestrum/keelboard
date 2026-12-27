//! What more than one test file needs.

use std::fs;
use std::path::Path;

/// Fills `dir` with the board of `tests/fixtures/schema-2.sql`: what a build from before ADR-0008 left.
pub fn schema_2_board(dir: &Path) {
    old_board(dir, include_str!("../fixtures/schema-2.sql"));
}

/// The same with `tests/fixtures/schema-3.sql`, from before ADR-0012.
pub fn schema_3_board(dir: &Path) {
    old_board(dir, include_str!("../fixtures/schema-3.sql"));
}

/// The same with `tests/fixtures/schema-5.sql`, from before ADR-0017.
pub fn schema_5_board(dir: &Path) {
    old_board(dir, include_str!("../fixtures/schema-5.sql"));
}

/// The same with `tests/fixtures/schema-6.sql`, from before agents could save templates.
pub fn schema_6_board(dir: &Path) {
    old_board(dir, include_str!("../fixtures/schema-6.sql"));
}

/// The same with `tests/fixtures/schema-7.sql`, from before an answer said how it came (ADR-0020).
#[allow(dead_code)] // nothing was migrated after it, so tests/contract.rs has no use for it
pub fn schema_7_board(dir: &Path) {
    old_board(dir, include_str!("../fixtures/schema-7.sql"));
}

/// The same with `tests/fixtures/schema-10.sql`, from before each project had its own set of templates.
#[allow(dead_code)]
pub fn schema_10_board(dir: &Path) {
    old_board(dir, include_str!("../fixtures/schema-10.sql"));
}

fn old_board(dir: &Path, dump: &str) {
    fs::create_dir_all(dir.join("blobs")).unwrap();
    let conn = rusqlite::Connection::open(dir.join("board.db")).unwrap();
    conn.execute_batch(dump).unwrap();
    let mut blobs = conn.prepare("select id, size from blobs").unwrap();
    let mut rows = blobs.query([]).unwrap();
    while let Some(row) = rows.next().unwrap() {
        let (id, size): (String, u16) = (row.get(0).unwrap(), row.get(1).unwrap());
        fs::write(dir.join("blobs").join(id), vec![7; size.into()]).unwrap();
    }
}
