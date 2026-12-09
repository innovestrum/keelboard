fn main() {
    // The server, MCP and CLI land in step 2; this binary only proves the store opens.
    let path = std::env::args().nth(1).unwrap_or_else(|| "board.db".into());
    match keelboard::Store::open(&path) {
        Ok(_) => println!("keelboard {}: {path} ready", env!("CARGO_PKG_VERSION")),
        Err(e) => {
            eprintln!("keelboard: {e}");
            std::process::exit(1);
        }
    }
}
