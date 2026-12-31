//! For the tests: the next call, if it comes.

use std::net::TcpListener;
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use bitcoin2050_p2p::connection::{ConnectionSettings, PeerConnection};

const LONG_ENOUGH: Duration = Duration::from_secs(20);

/// Whoever was to call may have found no port left, or no file: the test fails then, and does not wait for them for ever.
pub fn next_call(listener: TcpListener, settings: ConnectionSettings) -> PeerConnection {
    let (sender, caller) = channel();
    thread::spawn(move || {
        sender.send(PeerConnection::accept(&listener, &settings)).ok(); // the test may have ended
    });
    caller.recv_timeout(LONG_ENOUGH).expect("nobody has called").unwrap()
}
