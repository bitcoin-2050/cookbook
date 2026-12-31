//! Programs whose work is not what they print: it goes on when the one who read them has left.

use std::fs;
use std::io::Write;
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

#[path = "../../zstd/shared/test_folder.rs"]
mod test_folder;
use test_folder::{TestFolder, nobody_reads};

const LARGEST_MESSAGE_BYTES: usize = 64 * 1024;

/// What it says after the first message told nobody, and the others did not leave. The last one is too long: the code tells it, so it was read.
#[test]
fn passing_each_message_leaves_when_nobody_reads_how_many_heard_the_first() {
    let mut publish = Command::new(env!("CARGO_BIN_EXE_publish"));
    publish.args(["send", "127.0.0.1:0", "orders"]).stdin(Stdio::piped());
    let mut publish = publish.stdout(nobody_reads()).stderr(Stdio::piped()).spawn().unwrap();
    let mut lines = b"order 1\norder 2\n".to_vec();
    lines.resize(lines.len() + LARGEST_MESSAGE_BYTES + 1, b'3');
    publish.stdin.take().unwrap().write_all(&lines).unwrap();
    let ended = publish.wait_with_output().unwrap();
    let said = String::from_utf8(ended.stderr).unwrap();
    assert!(said.ends_with("one message was not sent\n"), "{said}");
    assert_eq!(ended.status.code(), Some(1));
}

/// Stopped at the end of a test, even when it fails.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn a_free_address() -> String {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string()
}

fn wait_for(path: &Path, wanted: &str) {
    let start = Instant::now();
    while fs::read_to_string(path).ok().as_deref() != Some(wanted) {
        assert!(start.elapsed() < Duration::from_secs(60), "{} is not {wanted:?}", path.display());
        sleep(Duration::from_millis(50));
    }
}

/// The desk sells at the prices of that file: with an end after the first change, it would keep the old ones.
#[test]
fn neutral_a_shop_has_each_new_price_when_nobody_reads_what_it_says() {
    let folder = TestFolder::new("price-table-unread");
    let (office_file, shop_file) = (folder.join("prices.csv"), folder.join("north.csv"));
    fs::write(&office_file, "lamp,12.50\n").unwrap();
    let address = a_free_address();
    let start = |words: &[&str], output: Stdio| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_price-table"));
        command.args(words).current_dir(&*folder).stdout(output).stderr(Stdio::null());
        Running(command.spawn().unwrap())
    };
    assert!(start(&["new-key", "shops", "north"], Stdio::null()).0.wait().unwrap().success());
    let _office = start(&["serve", &address, "shops", "prices.csv"], Stdio::null());
    let mut shop = start(&["follow", &address, "shops/north.key", "north.csv"], nobody_reads());
    wait_for(&shop_file, "lamp,12.50\n");
    for price in ["9.90", "11.00"] {
        let prices = format!("lamp,{price}\n");
        fs::write(&office_file, &prices).unwrap();
        wait_for(&shop_file, &prices);
    }
    assert_eq!(shop.0.try_wait().unwrap(), None);
}
