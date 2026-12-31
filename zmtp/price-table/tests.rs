use std::fs;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use super::*;
use intruder::shares::own_share_of;
use intruder::{Intruder, Moment, Reports, Stage, at_each_moment, one_line_too_many};
use link::{Line, Report};
use table::{Numbered, Prices, read_prices, write_prices};
use whole_file::write_whole;

const PATIENCE: Duration = Duration::from_secs(20);
const SHORT_SILENCE: Duration = Duration::from_secs(1);

fn prices(lines: &str) -> Prices {
    read_prices(&lines.replace(';', "\n")).unwrap()
}

struct Office {
    stage: Stage,
    file: PathBuf,
    address: String,
    reports: Reports,
}

fn office(shops: &[&str], lines: &str) -> Office {
    let stage = Stage::with_keys_of(shops).unwrap();
    let file = stage.file("prices.csv");
    fs::write(&file, lines.replace(';', "\n")).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let (report, reports) = Reports::new();
    let (keys, own_file) = (stage.keys(), file.clone());
    thread::spawn(move || {
        office::serve(&quick(report), &listener, &keys, &own_file).map_err(|_| ())
    });
    Office { stage, file, address, reports }
}

fn quick(report: Report) -> Line {
    Line { longest_silence: SHORT_SILENCE, ..office::line(report) }
}

fn quiet() -> Line {
    quick(Arc::new(|_| {}))
}

impl Office {
    /// Each table that a shop shows. It calls again when the line ends.
    fn shop(&self, name: &str) -> Receiver<Copy> {
        self.shop_at(name, &self.address)
    }

    fn shop_at(&self, name: &str, address: &str) -> Receiver<Copy> {
        let (sender, shown) = channel();
        let (address, key) = (address.to_owned(), self.stage.key_of(name));
        thread::spawn(move || {
            let mut copy = Copy::default();
            while key.exists() {
                let see = |copy: &Copy| Ok(sender.send(copy.clone())?);
                let _the_line_ended = copy.follow(&quiet(), &address, &key, see);
                thread::sleep(Duration::from_millis(20));
            }
        });
        shown
    }

    fn save(&self, lines: &str) {
        write_whole(&self.file, lines.replace(';', "\n").as_bytes()).unwrap();
    }
}

fn next(shop: &Receiver<Copy>) -> Prices {
    shop.recv_timeout(PATIENCE).unwrap().prices
}

#[test]
fn passing_what_the_office_saves_is_in_every_shop() {
    let office = office(&["north", "south"], "lamp,12.50;chair,40");
    let shops = [office.shop("north"), office.shop("south")];
    for shop in &shops {
        assert_eq!(next(shop), prices("lamp,12.50;chair,40"));
    }
    office.save("lamp,11.90;\"table, round\",90");
    for shop in &shops {
        assert_eq!(next(shop), prices("lamp,11.90;\"table, round\",90"));
    }
    for _ in 0..2 {
        assert!(office.reports.next_with("has change 2").is_ok());
    }
}

/// A megabyte was the limit, one day: here are thirty thousand products and more.
#[test]
fn passing_a_table_of_a_large_shop_arrives_whole() {
    let lines: String =
        (0..60_000).map(|number| format!("product number {number},{number}.50\n")).collect();
    let office = office(&["north"], &lines);
    assert_eq!(next(&office.shop("north")).len(), 60_000);
}

/// Lines of every length, sold and no longer sold, and a last one that needs the whole room of a message.
#[test]
fn derived_no_message_is_too_long_and_no_line_is_lost() {
    let lines = |count: usize| {
        let long = |number: usize| if number.is_multiple_of(15) { 3_990 } else { number % 40 };
        let line = |number| format!("{number}{},{number}\n", "n".repeat(long(number)));
        (0..count).map(line).collect::<String>()
    };
    let office = office(&["north"], &lines(1_000));
    let shop = office.shop("north");
    assert_eq!(next(&shop), prices(&lines(1_000)));
    office.save(&lines(10));
    assert_eq!(next(&shop), prices(&lines(10)));
}

/// The whole demonstration, that the page shows.
#[test]
fn breaking_somebody_on_the_cable_reads_nothing_and_changes_nothing() {
    let changed = "a message was changed on the way, or is not from the other end";
    assert_eq!(
        demo::play().unwrap(),
        [
            "the shop has: garden chair 40, lamp 12.50",
            "somebody holds the cable, and looks for \"12.50\": nothing",
            &format!("they change a message: the line ends, {changed}"),
            "they send one twice: the line ends, a message came twice",
            "they take one away: the line ends, a message was taken on the way",
            &format!("they send one of their own: the line ends, {changed}"),
            "they call with a key of their own: not let in, this is not the key of north",
            "the shop called again each time, and has: garden chair 40, lamp 9.90",
        ]
    );
}

/// Somebody strikes at each moment: the shop never shows a table that the office did not have, and ends with the last one.
#[test]
fn breaking_no_moment_is_good_to_keep_an_old_price() {
    let [monday, tuesday] = ["bed,300;chair,40;lamp,12.50", "bed,300;lamp,11.90;table,90"];
    let story = |moment: Moment| {
        let office = office(&["north"], monday);
        let intruder = Intruder::who_waits_for(office.address.parse().unwrap(), moment).unwrap();
        let shop = office.shop_at("north", &intruder.address);
        assert_eq!(next(&shop), prices(monday), "{moment:?}");
        office.save(tuesday);
        let mut table = next(&shop);
        while table == prices(monday) {
            table = next(&shop); // the thanks of the shop were lost, and it saw the same table again
        }
        assert_eq!(table, prices(tuesday), "{moment:?}");
        assert!(office.reports.next_with("has change 2").is_ok(), "{moment:?}");
    };
    at_each_moment(16, story);
}

#[test]
fn breaking_a_file_that_is_no_table_changes_nothing_in_the_shops() {
    let office = office(&["north"], "lamp,12.50");
    let shop = office.shop("north");
    next(&shop);
    for (lines, reason) in [
        ("", "there is no price in it"),
        ("lamp,12.50;chair 40", "line 2: a name, a comma, a price"),
        ("lamp,12.50;lamp,13", "line 2: lamp is there twice"),
    ] {
        office.save(lines);
        assert!(office.reports.next_with("the shops keep").unwrap().ends_with(reason), "{reason}");
    }
    office.save("lamp,13");
    assert_eq!(next(&shop), prices("lamp,13"));
}

/// The rights of the file were wrong for a minute, and nobody writes in it again when they are good.
#[cfg(unix)]
#[test]
fn breaking_a_file_that_cannot_be_read_for_a_moment_is_taken_once_it_can() {
    use std::os::unix::fs::PermissionsExt;
    let office = office(&["north"], "lamp,12.50");
    let shop = office.shop("north");
    next(&shop);
    let new_one = office.stage.file("new.csv");
    fs::write(&new_one, "lamp,13").unwrap();
    fs::set_permissions(&new_one, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&new_one).is_ok() {
        return; // the administrator reads everything
    }
    fs::rename(&new_one, &office.file).unwrap();
    assert!(office.reports.next_with("the shops keep").unwrap().contains("ermission denied"));
    fs::set_permissions(&office.file, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(next(&shop), prices("lamp,13"));
}

/// What somebody types on a Friday evening. Each of these would have been in every shop on Saturday.
#[test]
fn breaking_a_line_with_a_mistake_is_named() {
    let comma = "3 fields: put quotes around the one that has a comma, as in lamp,\"12,50\"";
    for (line, reason) in [
        ("lamp,12,50", comma),
        (
            "lamp;12,50",
            "a semicolon: a comma goes between the name and the price, and a name with a semicolon in it goes between quotes",
        ),
        ("lamp,", "the price of lamp is missing"),
        (",7", "the name is missing before 7"),
        ("\"lamp,12.50", "a quote is not closed"),
        (&format!("{},1", "a".repeat(5_000)), "5001 bytes, and a line has 4000 at most"),
    ] {
        let read = read_prices(&format!("chair,40\n{line}\nbed,300\n"));
        assert_eq!(read, Err(format!("line 2: {reason}")));
    }
    // From a database, there is no line to name.
    let long = Prices::from([("a".repeat(5_000), "1".to_owned())]);
    let refused = Numbered::default().take(&long).unwrap_err();
    assert_eq!(refused, "5001 bytes, and a line has 4000 at most");
}

/// The disk of the shop is full: the office is told, and does not believe that the shop has the price.
#[test]
fn breaking_a_shop_that_cannot_keep_the_prices_says_so() {
    let office = office(&["north"], "lamp,12.50");
    let ended =
        Copy::default().follow(&quiet(), &office.address, &office.stage.key_of("north"), |_| {
            Err("north.csv: no space left".into())
        });
    assert_eq!(ended.unwrap_err().to_string(), "north.csv: no space left");
    let reported = office.reports.next_with("north").unwrap();
    assert_eq!(reported, "north is gone: the other end says no: north.csv: no space left");
}

/// Seventeen shops under one key: the last one takes the place of the first, and does not wait long for it.
#[test]
fn derived_a_shop_too_many_takes_the_place_of_the_oldest_one() {
    if own_share_of(1).is_none() {
        return;
    }
    let office = office(&["north"], "lamp,12.50");
    let ask_and_thank = |shop: &link::Link| {
        shop.say(&[b"", &[0; 8]])?;
        shop.say(&[b"thank you"])
    };
    let key = office.stage.key_of("north");
    let took = one_line_too_many(&quiet(), &office.address, &key, ask_and_thank);
    assert!(took.as_ref().is_ok_and(|took| *took < Duration::from_secs(3)), "{took:?}");
}

#[test]
fn breaking_a_file_that_is_something_else_is_not_written_over() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    let notes = stage.file("notes.txt");
    fs::write(&notes, "call the bank").unwrap();
    let refused = check_that_it_is_a_table(&notes).unwrap_err();
    assert!(refused.contains("notes.txt: it is no table of prices, and would be written over"));
    fs::write(&notes, "lamp,12.50\n").unwrap();
    assert_eq!(check_that_it_is_a_table(&notes), Ok(()));
    assert_eq!(check_that_it_is_a_table(&stage.file("new.csv")), Ok(()));
}

#[test]
fn neutral_saving_the_same_prices_sends_nothing() {
    let mut table = Numbered::default();
    assert_eq!(table.take(&prices("lamp,12.50;chair,40")), Ok(2));
    assert_eq!(table.take(&prices("chair,40;lamp,12.50")), Ok(0));
    assert_eq!((table.changes, table.since(1).len()), (1, 0));
}

/// A shop that was away hears of what changed, and of nothing else.
#[test]
fn inverse_a_shop_that_calls_again_gets_what_it_lacks() {
    let mut table = Numbered::default();
    for lines in
        ["lamp,12.50;chair,40;table,90", "lamp,11.90;chair,40;table,90", "lamp,11.90;chair,40"]
    {
        table.take(&prices(lines)).unwrap();
    }
    let lamp = ("lamp".to_owned(), Some("11.90".to_owned()));
    let no_table = ("table".to_owned(), None);
    assert_eq!(table.since(1), [lamp, no_table.clone()]);
    assert_eq!(table.since(2), [no_table]);
    assert_eq!(table.since(0).len(), 3);
}

/// The office was started again, and counts from 0: a shop that has four changes of before is not taken for one that has these.
#[test]
fn inverse_a_shop_that_knew_another_start_begins_again() {
    let first = office(&["north"], "old,1;lamp,12.50");
    let mut copy = Copy::default();
    let mut shown = Vec::new();
    for office in [&first, &office(&["north"], "lamp,13")] {
        let key = office.stage.key_of("north");
        let see = |copy: &Copy| {
            shown.push(copy.prices.clone());
            fs::remove_file(&key)?; // the office ends the line, and the shop keeps what it has
            Ok(())
        };
        let _the_line_ended = copy.follow(&quiet(), &office.address, &key, see);
    }
    assert_eq!(shown, [prices("old,1;lamp,12.50"), prices("lamp,13")]);
}

/// The file that a spreadsheet writes: a mark at its start, the ends of the lines of Windows, quotes.
#[test]
fn derived_the_file_of_the_shop_reads_as_the_one_of_the_office() {
    let file = "\u{feff}\"table, round\",90\r\nlamp , \"12,50\"\r\n\r\né,1\r\n\"screen, 19\"\"\",\"a;b\"\r\n19\" screen,200\r\n";
    let table = read_prices(file).unwrap();
    assert_eq!(table["lamp"], "12,50");
    assert_eq!(
        write_prices(&table),
        "\"19\"\" screen\",200\nlamp,\"12,50\"\n\"screen, 19\"\"\",\"a;b\"\n\"table, round\",90\né,1\n"
    );
    assert_eq!(read_prices(&write_prices(&table)), Ok(table));
}

/// The longest line that the office takes goes through the line to the shops.
#[test]
fn derived_the_longest_line_arrives() {
    let long = format!("{},{}", "n".repeat(3_000), "9".repeat(1_000));
    let office = office(&["north"], &format!("chair,40;{long}"));
    assert_eq!(next(&office.shop("north")).len(), 2);
}

/// Somebody who may write beside the table put a link under a name that a program could take. It leads to a file that is not ours.
#[test]
#[cfg(unix)]
fn breaking_a_link_beside_the_table_leads_to_no_other_file() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    let (table, precious) = (stage.file("prices.csv"), stage.file("precious"));
    std::fs::write(&precious, "the only copy").unwrap();
    let known = format!("prices.csv.{}.unfinished", std::process::id());
    std::os::unix::fs::symlink(&precious, stage.file(&known)).unwrap();
    write_whole(&table, b"lamp,12.50\n").unwrap();
    assert_eq!(std::fs::read_to_string(&precious).unwrap(), "the only copy");
    assert_eq!(std::fs::read_to_string(&table).unwrap(), "lamp,12.50\n");
}
