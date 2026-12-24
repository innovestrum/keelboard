//! An output that nobody reads any more.

use std::net::Shutdown;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;

/// Every write to it fails as to a pipe whose reader is gone. Not a pipe: on macOS a process that another
/// test starts at that moment can inherit the reading end, and writes succeed for as long as it runs.
pub fn unread() -> OwnedFd {
    // macOS shuts down only a socket whose other end is still there.
    let (output, _other_end) = UnixStream::pair().unwrap();
    output.shutdown(Shutdown::Write).unwrap();
    output.into()
}
