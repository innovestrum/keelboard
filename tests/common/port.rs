//! Ports for boards that a test stops and starts again, or whose port it has to know before they start.

use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::OnceLock;

/// Below those that the system gives out by itself: from 32768 on Linux, from 49152 on macOS.
const BLOCKS: std::ops::Range<u16> = 20..32;
/// The browser test takes the most, some 400.
const BLOCK: u16 = 1000;

/// Each one only once, and out of a block that this process has to itself: while a board is down nobody else gets
/// its port, neither from the system nor in another run of the tests beside this one.
/// It isn't bound to try it: a program that another test starts just then would hold a copy for a moment.
pub fn free_port() -> u16 {
    /// Its first port, held until the process ends, is what keeps the others out.
    static HELD: OnceLock<TcpListener> = OnceLock::new();
    static NEXT: AtomicU16 = AtomicU16::new(1);
    let held = HELD.get_or_init(|| {
        let mut firsts = BLOCKS.map(|block| block * BLOCK);
        let held = firsts.find_map(|port| TcpListener::bind(("127.0.0.1", port)).ok());
        held.expect("a block of ports that no other run of the tests has")
    });
    let first = held.local_addr().unwrap().port();
    loop {
        let next = NEXT.fetch_add(1, Ordering::SeqCst);
        assert!(next < BLOCK, "this process has used up its ports");
        if TcpStream::connect(("127.0.0.1", first + next)).is_err() {
            return first + next;
        }
    }
}
