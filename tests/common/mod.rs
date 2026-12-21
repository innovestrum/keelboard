//! What more than one test file needs.

use std::fs;
use std::path::Path;

/// Fills `dir` with the board of `tests/fixtures/schema-2.sql`: what a build from before ADR-0008 left.
pub fn schema_2_board(dir: &Path) {
    fs::create_dir_all(dir.join("blobs")).unwrap();
    let conn = rusqlite::Connection::open(dir.join("board.db")).unwrap();
    conn.execute_batch(include_str!("../fixtures/schema-2.sql"))
        .unwrap();
    let mut blobs = conn.prepare("select id, size from blobs").unwrap();
    let mut rows = blobs.query([]).unwrap();
    while let Some(row) = rows.next().unwrap() {
        let (id, size): (String, u16) = (row.get(0).unwrap(), row.get(1).unwrap());
        fs::write(dir.join("blobs").join(id), vec![7; size.into()]).unwrap();
    }
}
