//! Stands between a client and the board, sees every request, and does to it what a test says.

#![allow(dead_code)] // compiled into each test file that names it, and none of them needs all of it

use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub enum Act {
    Pass,
    /// The request reaches the board under another path.
    Rename(&'static str, &'static str),
    /// The board does it, and this many bytes of its reply come through.
    Cut(usize),
    /// The board never sees it.
    Say(String),
}

pub struct Proxy {
    pub addr: SocketAddr,
    seen: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl Proxy {
    /// `act` gets the number of the request, from 0, and the request.
    pub fn new(board: SocketAddr, act: impl Fn(usize, &str) -> Act + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&seen);
        // Ends with the test's process.
        std::thread::spawn(move || {
            for (n, client) in listener.incoming().enumerate() {
                let mut client = client.unwrap();
                let request = whole_request(&mut client);
                kept.lock().unwrap().push(request.clone());
                let act = act(n, &String::from_utf8_lossy(&request));
                let _ = client.write_all(&reply(board, request, act));
                let _ = client.shutdown(Shutdown::Both);
            }
        });
        Proxy { addr, seen }
    }

    pub fn seen(&self) -> Vec<Vec<u8>> {
        self.seen.lock().unwrap().clone()
    }
}

/// A reply with a length, as the board's.
pub fn says(status: &str, body: &str) -> Act {
    let length = body.len();
    Act::Say(format!(
        "HTTP/1.1 {status}\r\nContent-Length: {length}\r\n\r\n{body}"
    ))
}

fn reply(board: SocketAddr, mut request: Vec<u8>, act: Act) -> Vec<u8> {
    let mut whole = usize::MAX;
    match act {
        Act::Say(reply) => return reply.into_bytes(),
        Act::Cut(at) => whole = at,
        Act::Rename(from, to) => {
            let text = String::from_utf8(request).unwrap();
            request = text.replacen(from, to, 1).into_bytes();
        }
        Act::Pass => {}
    }
    let mut reply = Vec::new();
    // While the board is down the client gets a connection that closes, as from Docker's own proxy.
    if let Ok(mut stream) = TcpStream::connect(board) {
        let _ = stream.write_all(&request);
        let _ = stream.read_to_end(&mut reply);
    }
    reply.truncate(whole);
    reply
}

fn whole_request(client: &mut TcpStream) -> Vec<u8> {
    client
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let (mut request, mut chunk) = (Vec::new(), [0; 64 * 1024]);
    loop {
        let n = client.read(&mut chunk).unwrap();
        request.extend_from_slice(&chunk[..n]);
        let Some(head) = request.windows(4).position(|w| w == b"\r\n\r\n") else {
            assert!(n > 0, "the client left");
            continue;
        };
        let text = String::from_utf8_lossy(&request[..head]).to_ascii_lowercase();
        let length = text.split("content-length: ").nth(1);
        let length = length.map_or(0, |l| l.lines().next().unwrap().parse().unwrap());
        if request.len() >= head + 4 + length || n == 0 {
            return request;
        }
    }
}
