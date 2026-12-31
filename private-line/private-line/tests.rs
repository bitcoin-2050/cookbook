use std::net::{SocketAddr, TcpListener};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use bitcoin2050_private_line::CallError;

use super::*;

/// The warehouse shows nothing when the system has no file left for the call.
const LONG_ENOUGH: Duration = Duration::from_secs(20);

/// The warehouse, with its stock, and the keys of a till that it knows.
struct Shop(PathBuf);

impl Shop {
    fn new(test: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("private-line-{}-{test}", std::process::id()));
        std::fs::create_dir_all(folder.join("people")).unwrap();
        for name in ["warehouse", "people/till"] {
            new_key_files(folder.join(name)).unwrap();
        }
        std::fs::write(folder.join("stock"), "blue mug: 12\nred mug: 0\nno count\n").unwrap();
        Self(folder)
    }

    fn open(&self) -> SocketAddr {
        self.open_with_a_screen().0
    }

    /// The address, and what the warehouse has to show for each call.
    fn open_with_a_screen(&self) -> (SocketAddr, Receiver<Result<String, CallError>>) {
        let own_key = self.0.join("warehouse.secret");
        let people = PeopleInFolder::new(self.0.join("people")).unwrap();
        let door =
            Arc::new(Door::new(PURPOSE, OwnKey::from_file(&own_key).unwrap(), people).unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let stock = self.0.join("stock");
        let (sender, screen) = channel();
        thread::spawn(move || {
            serve(&listener, &door, move |_, till| {
                let _ = sender.send(till.and_then(|till| answer(till, &stock))); // the test may be over
            })
        });
        (address, screen)
    }

    fn asks(&self, address: SocketAddr, item: &str) -> Result<String, CallError> {
        let caller =
            Caller::new(PURPOSE, OwnKey::from_file(self.0.join("people/till.secret")).unwrap());
        let warehouse = read_person(self.0.join("warehouse.public")).unwrap();
        ask(&address.to_string(), &caller, &warehouse, item)
    }
}

impl Drop for Shop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn passing_the_till_learns_what_is_left() {
    let shop = Shop::new("passing");
    let address = shop.open();
    assert_eq!(shop.asks(address, "blue mug"), Ok("12".to_owned()));
    assert_eq!(shop.asks(address, "red mug"), Ok("0".to_owned()));
}

#[test]
fn breaking_an_item_that_is_not_there_is_an_answer_too() {
    let shop = Shop::new("breaking");
    let declined = CallError::Declined("there is no such thing here".to_owned());
    let (address, screen) = shop.open_with_a_screen();
    assert_eq!(shop.asks(address, "green mug"), Err(declined));
    // The line was good: the warehouse does not take it for a cut.
    let shown = "till asked for green mug: there is no such thing here";
    assert_eq!(screen.recv_timeout(LONG_ENOUGH).unwrap(), Ok(shown.to_owned()));
}

/// A program that tries every port of the internet takes no message away with it.
#[test]
fn neutral_who_leaves_without_a_word_is_told_as_such() {
    let shop = Shop::new("scan");
    let (address, screen) = shop.open_with_a_screen();
    drop(std::net::TcpStream::connect(address).unwrap());
    let error = screen.recv_timeout(LONG_ENOUGH).unwrap().unwrap_err();
    assert_eq!(error, CallError::GoneBeforeTheirName);
    assert!(error.to_string().starts_with("they left without saying who they are"));
}

#[test]
fn neutral_a_question_changes_nothing() {
    let shop = Shop::new("neutral");
    let before = std::fs::read(shop.0.join("stock")).unwrap();
    shop.asks(shop.open(), "blue mug").unwrap();
    assert_eq!(std::fs::read(shop.0.join("stock")).unwrap(), before);
}

/// The other end is known, and may have been broken into: what it says stays on its line, on both screens.
#[test]
fn breaking_what_one_says_does_not_change_the_screen_of_the_other() {
    let shop = Shop::new("screen");
    let item = "mug\u{1b}[2J\u{202e}der";
    std::fs::write(shop.0.join("stock"), format!("{item}: 3\u{1b}[2J\u{202e}21\n")).unwrap();
    let (address, screen) = shop.open_with_a_screen();
    assert_eq!(shop.asks(address, item), Ok("3 [2J 21".to_owned()));
    let shown = screen.recv_timeout(LONG_ENOUGH).unwrap().unwrap();
    assert_eq!(shown, "till asked for mug [2J der");
}

#[test]
fn inverse_a_stock_that_changes_is_read_again() {
    let shop = Shop::new("inverse");
    let address = shop.open();
    assert_eq!(shop.asks(address, "blue mug"), Ok("12".to_owned()));
    std::fs::write(shop.0.join("stock"), "blue mug: 11\n").unwrap();
    assert_eq!(shop.asks(address, "blue mug"), Ok("11".to_owned()));
}

#[test]
fn derived_the_demonstration_says_what_the_page_shows() {
    let readme = include_str!("../README.md");
    let shown = demonstration::run().unwrap().join("\n");
    assert!(readme.contains(&shown), "{shown}");
}
