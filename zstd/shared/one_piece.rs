//! For the tests: whether an error leaves in one piece. Several programs may write in one terminal, or in one log: a line that leaves in two pieces has
//! that of another program in its middle.

use std::env;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixDatagram;
use std::process::{Command, Stdio, exit};
use std::thread;
use std::time::Duration;

const AGAIN: &str = "COOKBOOK_SAYS_ITS_ERROR";
const PATIENCE: Duration = Duration::from_secs(20);

/// What `say` writes first on the error output. The test that calls this is started again, as a program of its own, and stops here.
pub fn first_piece_of<Said>(say: impl FnOnce() -> Said) -> String {
    if env::var_os(AGAIN).is_some() {
        say();
        exit(0);
    }
    let (log, written) = UnixDatagram::pair().unwrap(); // it keeps each piece apart
    let this_thread = thread::current();
    let mut again = Command::new(env::current_exe().unwrap());
    again.args(["--exact", this_thread.name().unwrap(), "--nocapture"]).env(AGAIN, "1");
    again.stdout(Stdio::null()).stderr(Stdio::from(OwnedFd::from(written)));
    assert!(again.status().unwrap().success());
    log.set_read_timeout(Some(PATIENCE)).unwrap();
    let mut piece = [0; 500];
    let length = log.recv(&mut piece).unwrap();
    String::from_utf8_lossy(&piece[..length]).into_owned()
}
