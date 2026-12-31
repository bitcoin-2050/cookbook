//! A line that falls in the middle of a call, for the demonstrations and the tests.

use std::io::{self, Read};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::thread;

/// The address of a line to `target` that lets so many bytes come from it, and no more. One call.
pub fn line_that_is_cut_after(bytes: u64, target: SocketAddr) -> Result<SocketAddr, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|error| error.to_string())?;
    let address = listener.local_addr().map_err(|error| error.to_string())?;
    thread::spawn(move || -> io::Result<()> {
        let caller = listener.accept()?.0;
        let answers = TcpStream::connect(target)?;
        let (mut from_the_caller, mut to_the_target) = (caller.try_clone()?, answers.try_clone()?);
        thread::spawn(move || io::copy(&mut from_the_caller, &mut to_the_target));
        io::copy(&mut (&answers).take(bytes), &mut &caller)?;
        caller.shutdown(Shutdown::Both)?;
        answers.shutdown(Shutdown::Both)
    });
    Ok(address)
}
