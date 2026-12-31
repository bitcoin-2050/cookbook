use std::fs;
use std::io::Write;
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

use super::*;
use intruder::{Intruder, Moment, Stage, at_each_moment};
use link::Line;
use stock::Way;

#[cfg(unix)]
#[path = "../../zstd/shared/one_piece.rs"]
mod one_piece;

fn quiet() -> Line {
    let longest_silence = Duration::from_secs(1);
    Line { longest_silence, ..service::line(Arc::new(|_| {})) }
}

struct Shop {
    stage: Stage,
    address: String,
}

/// Ten lamps and four chairs.
fn shop(names: &[&str]) -> Shop {
    let stage = Stage::with_keys_of(names).unwrap();
    let mut stock = Stock::open(&stage.file("stock.txt")).unwrap();
    stock.move_goods(Way::In, "desk", "first", &["lamp=10", "chair=4"]).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let keys = stage.keys();
    thread::spawn(move || service::serve(&quiet(), &listener, &keys, stock));
    Shop { stage, address }
}

impl Shop {
    fn ask(&self, name: &str, question: &[&str]) -> Result<String, String> {
        service::ask(&quiet(), &self.address, &self.stage.key_of(name), question).unwrap()
    }
}

fn no(reason: &str) -> Result<String, String> {
    Err(reason.to_owned())
}

#[test]
fn passing_a_whole_order_leaves_the_shelf() {
    let shop = shop(&["web"]);
    let answer = shop.ask("web", &["take", "order-1", "lamp=2", "chair=4"]);
    assert_eq!(answer.unwrap(), "done, chair: 0 left, lamp: 8 left");
    assert_eq!(shop.ask("web", &["count", "chair"]).unwrap(), "0 left");
    assert_eq!(shop.ask("web", &["add", "truck-7", "sofa=1"]).unwrap(), "done, sofa: 1 left");
}

/// The whole demonstration, that the page shows.
#[test]
fn breaking_somebody_on_the_cable_reads_nothing_and_changes_nothing() {
    let changed = "a message was changed on the way, or is not from the other end";
    assert_eq!(
        demo::play().unwrap(),
        [
            "the site asks for lamps: 10 left",
            "somebody holds the cable, and looks for \"lamp\": nothing",
            &format!("they change a message: the line ends, {changed}"),
            "they send one twice: the line ends, a message came twice",
            "they take one away: the line ends, a message was taken on the way",
            &format!("they send one of their own: the line ends, {changed}"),
            "they call with a key of their own: not let in, this is not the key of web",
            "four orders of one lamp, each asked twice: done, lamp: 6 left",
            "the number of the first one, for other goods: order-1 was already used, for something else",
        ]
    );
}

/// Somebody strikes at each moment, and the site asks again: two lamps leave, once.
#[test]
fn breaking_no_moment_is_good_to_sell_twice() {
    let story = |moment: Moment| {
        let shop = shop(&["web"]);
        let intruder = Intruder::who_waits_for(shop.address.parse().unwrap(), moment).unwrap();
        let key = shop.stage.key_of("web");
        let question = ["take", "order-1", "lamp=2"];
        let answer = service::ask(&quiet(), &intruder.address, &key, &question);
        assert_eq!(answer.unwrap().unwrap(), "done, lamp: 8 left", "{moment:?}");
        assert_eq!(shop.ask("web", &["count", "lamp"]).unwrap(), "8 left", "{moment:?}");
        let journal = fs::read_to_string(shop.stage.file("stock.txt")).unwrap();
        assert_eq!(journal.matches("order-1").count(), 1, "{moment:?}");
    };
    at_each_moment(9, story);
}

/// A key of 20 bytes, or an address where nobody is: the advice was to ask again, for ever.
#[test]
fn breaking_a_question_that_never_left_is_not_to_be_asked_again() {
    let shop = shop(&["web"]);
    let question = ["take", "order-1", "lamp=2"];
    let short_key = shop.stage.file("short.key");
    fs::write(&short_key, [7; 20]).unwrap();
    let nobody = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
    let web_key = shop.stage.key_of("web");
    for (address, key) in [(&shop.address, &short_key), (&nobody, &web_key)] {
        let failed = service::ask(&quiet(), address, key, &question).unwrap_err();
        assert!(!failed.may_be_done && failed.to_string().ends_with(": nothing was asked"));
    }
    assert_eq!(shop.ask("web", &["count", "lamp"]).unwrap(), "10 left");
}

/// The first call takes the order there and is cut, and the next one cannot leave: the lamps may be gone all the same.
#[test]
fn breaking_an_order_that_left_once_is_to_be_asked_again() {
    let stage = Stage::with_keys_of(&["web"]).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let (keys, sellers_key) = (stage.keys(), stage.key_of("web"));
    let key = stage.file("web.key");
    fs::copy(sellers_key, &key).unwrap();
    let taken_away = key.clone();
    thread::spawn(move || {
        quiet().serve(&listener, &keys, move |_, client| {
            client.hear()?;
            fs::remove_file(&taken_away)?;
            client.speaker().cut();
            Ok(())
        })
    });
    let failed = service::ask(&quiet(), &address, &key, &["take", "order-1", "lamp=2"]);
    let failed = failed.unwrap_err();
    assert!(failed.why.to_string().contains("web.key"), "{failed}");
    assert!(failed.to_string().ends_with(": ask again, with the same number"), "{failed}");
}

#[test]
fn breaking_an_order_that_cannot_be_served_whole_takes_nothing() {
    let shop = shop(&["web"]);
    let take = |goods: &[&str]| shop.ask("web", &[&["take", "order-1"], goods].concat());
    assert_eq!(take(&["lamp=2", "chair=5"]), no("only 4 chair left"));
    assert_eq!(take(&["lamp=2", "sofa=1"]), no("we do not sell sofa"));
    assert_eq!(take(&["lamp=0"]), no("lamp=0: one at least"));
    assert_eq!(take(&["lamp=-1"]), no("lamp=-1: this is not a count"));
    assert_eq!(take(&["lamp"]), no("lamp: say it as lamp=2"));
    assert_eq!(take(&["lamp=1", "lamp=1"]), no("lamp is there twice"));
    assert_eq!(take(&[]), no("of what? Say it as lamp=2"));
    assert_eq!(take(&["two lamps=1"]), no("\"two lamps\": one word, please, without ="));
    assert_eq!(shop.ask("web", &["steal", "lamp"]), no("a question is count, add or take"));
    assert_eq!(shop.ask("web", &["count", "lamp"]).unwrap(), "10 left");
}

/// An answer is longer than its question. The largest order that is taken has an answer that arrives.
#[test]
fn breaking_an_order_too_large_is_refused_before_it_is_done() {
    let shop = shop(&["web"]);
    let name = |number: usize| format!("{number:0>100}={}", u64::MAX);
    let largest: Vec<String> = (0..101).map(name).collect();
    let mut question = vec!["add", "delivery-9"];
    question.extend(largest.iter().map(String::as_str));
    assert_eq!(shop.ask("web", &question), no("100 products at most in one order"));
    question.pop();
    let answer = shop.ask("web", &question).unwrap();
    assert_eq!(answer.matches("18446744073709551615 left").count(), 100);
    let long = "\u{1b}".repeat(5_000);
    let refused = shop.ask("web", &["count", "lamp", &long]);
    assert_eq!(refused, no("a question is count, add or take"));
    let refused = shop.ask("web", &["take", &long, "lamp=1"]);
    assert_eq!(refused, no("a word of 5000 bytes: 100 at most"));
}

#[test]
fn breaking_a_second_program_on_the_same_file_is_refused() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    let file = stage.file("stock.txt");
    let _first = Stock::open(&file).unwrap();
    let refused = Stock::open(&file).err().unwrap();
    assert!(refused.ends_with("stock.txt: another program holds it"), "{refused}");
}

/// Whoever may write in the folder puts links there: we would make a file where they want one, or write in one of theirs.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_place_of_the_stock_or_of_its_lock_makes_no_file() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    let elsewhere = stage.file("elsewhere");
    for name in ["stock.txt.lock", "stock.txt"] {
        let link = stage.file(name);
        std::os::unix::fs::symlink(&elsewhere, &link).unwrap();
        let expected = format!("{}: a link is in the place of this file", link.display());
        assert_eq!(Stock::open(&stage.file("stock.txt")).err(), Some(expected));
        assert!(!elsewhere.exists());
        fs::remove_file(link).unwrap();
    }
}

#[test]
fn breaking_a_file_that_this_program_did_not_write_is_refused() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    let file = stage.file("notes.txt");
    fs::write(&file, "in desk/first lamp=10\ncall the bank\n").unwrap();
    let refused = Stock::open(&file).err().unwrap();
    let reason = "notes.txt, line 2: this program did not write it: call the bank";
    assert!(refused.ends_with(reason), "{refused}");
    assert_eq!(fs::read_to_string(&file).unwrap().lines().count(), 2);
}

#[test]
fn neutral_the_same_number_of_two_clients_is_two_orders() {
    let shop = shop(&["web", "desk"]);
    for (name, left) in [("web", 9), ("desk", 8), ("web", 9)] {
        let answer = shop.ask(name, &["take", "order-1", "lamp=1"]);
        assert_eq!(answer.unwrap(), format!("done, lamp: {left} left"));
    }
}

/// The one before is ending when the new one starts.
#[test]
fn neutral_a_service_that_starts_again_waits_for_the_one_before() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    let file = stage.file("stock.txt");
    let mut before = Stock::open(&file).unwrap();
    before.move_goods(Way::In, "desk", "first", &["lamp=10"]).unwrap();
    let ending = thread::spawn(move || {
        thread::sleep(Duration::from_millis(200));
        drop(before);
    });
    assert_eq!(Stock::open(&file).unwrap().count("lamp"), Ok(10));
    ending.join().unwrap();
}

/// The power goes in the middle of a line, that nobody was told about.
#[test]
fn inverse_the_stock_comes_back_as_it_was() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    let file = stage.file("stock.txt");
    let mut stock = Stock::open(&file).unwrap();
    stock.move_goods(Way::In, "desk", "first", &["lamp=10"]).unwrap();
    let answer = stock.move_goods(Way::Out, "web", "order-1", &["lamp=2"]).unwrap();
    drop(stock);
    fs::File::options().append(true).open(&file).unwrap().write_all(b"out web/order-2 la").unwrap();
    let mut stock = Stock::open(&file).unwrap();
    assert_eq!(stock.count("lamp"), Ok(8));
    assert_eq!(stock.move_goods(Way::Out, "web", "order-1", &["lamp=2"]), Ok(answer));
    stock.move_goods(Way::Out, "web", "order-2", &["lamp=1"]).unwrap();
    let text = "in desk/first lamp=10 =70b2f07e\n\
                out web/order-1 lamp=2 =785aca48\n\
                out web/order-2 lamp=1 =770c13a7\n";
    assert_eq!(fs::read_to_string(&file).unwrap(), text);
}

/// Three lines, in a file that was closed.
fn three_lines(file: &Path) -> Vec<u8> {
    let mut stock = Stock::open(file).unwrap();
    stock.move_goods(Way::In, "desk", "first", &["lamp=95"]).unwrap();
    stock.move_goods(Way::Out, "web", "order-1", &["lamp=2"]).unwrap();
    stock.move_goods(Way::Out, "web", "order-2", &["lamp=5"]).unwrap();
    drop(stock);
    fs::read(file).unwrap()
}

/// `lamp=2` became `lamp=6`: the site sold lamps that were not there, or none of those that were.
#[test]
fn breaking_a_bit_that_the_disk_has_changed_is_never_silent() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    let file = stage.file("stock.txt");
    let three_lines = three_lines(&file);
    let first_line = three_lines.split_inclusive(|byte| *byte == b'\n').next().unwrap();
    for written in [first_line, &three_lines] {
        // One bit in each byte at least, and not always the same.
        for place in (0..written.len() * 8).step_by(7) {
            let mut changed = written.to_vec();
            changed[place / 8] ^= 1 << (place % 8);
            fs::write(&file, &changed).unwrap();
            let opened = Stock::open(&file).map(|stock| stock.count("lamp"));
            assert!(opened.is_err(), "bit {place}: {opened:?}");
            assert_eq!(fs::read(&file).unwrap(), changed, "bit {place}");
        }
    }
}

/// The shop opens in the morning all the same: whoever reads the line knows what was sold.
#[test]
fn inverse_a_line_put_right_by_hand_is_taken_with_the_sum_that_was_said() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    let file = stage.file("stock.txt");
    let written = String::from_utf8(three_lines(&file)).unwrap();
    fs::write(&file, written.replace("order-1 lamp=2", "order-1 lamp=3")).unwrap();
    let refused = Stock::open(&file).err().unwrap();
    assert!(refused.contains("stock.txt, line 2: this line has changed since it was written"));
    let (_, sum) = refused.split_once("it would end with ").unwrap();
    let (sum, line) = sum.split_once(": ").unwrap();
    let put_right = format!("out web/order-1 lamp=3 {sum}");
    fs::write(&file, fs::read_to_string(&file).unwrap().replace(line, &put_right)).unwrap();
    assert_eq!(Stock::open(&file).unwrap().count("lamp"), Ok(95 - 3 - 5));
}

/// The lines had no sum, and those that are added have one. From there on, one without a sum is a line that has changed.
#[test]
fn neutral_a_stock_whose_lines_have_no_sum_goes_on() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    let file = stage.file("stock.txt");
    let before = "in desk/first lamp=10\nout web/#3 lamp=1\n";
    fs::write(&file, before).unwrap();
    let mut stock = Stock::open(&file).unwrap();
    stock.move_goods(Way::Out, "web", "order-2", &["lamp=4"]).unwrap();
    drop(stock);
    assert_eq!(Stock::open(&file).unwrap().count("lamp"), Ok(5));
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.starts_with(&format!("{before}out web/order-2 lamp=4 =")), "{text}");
    fs::write(&file, format!("{text}out web/order-3 lamp=1\n")).unwrap();
    let refused = Stock::open(&file).err().unwrap();
    assert!(refused.contains("line 4: this line has changed since it was written"), "{refused}");
}

/// After a cut of power, a disk may give back anything in the place of the last line.
#[test]
fn inverse_whatever_is_in_the_line_that_was_cut_the_stock_comes_back() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    let file = stage.file("stock.txt");
    let whole = "in desk/first lamp=10\n";
    for cut in [
        &b"\xff\xfe\x80"[..],
        &[0; 512],
        b"\0\0\0mp=1 =3f9a21b0\n",
        b"out web/order-2 lamp=1",
        "é".as_bytes(),
        b"",
    ] {
        fs::write(&file, [whole.as_bytes(), cut].concat()).unwrap();
        assert_eq!(Stock::open(&file).unwrap().count("lamp"), Ok(10), "{cut:?}");
        assert_eq!(fs::read_to_string(&file).unwrap(), whole);
    }
    for cut in ["i", "in desk/fir", "out"] {
        fs::write(&file, cut).unwrap();
        assert_eq!(Stock::open(&file).err(), None, "{cut}");
        assert_eq!(fs::read_to_string(&file).unwrap(), "");
    }
}

/// The wrong name on the command line: the letter that somebody wrote is still whole, its last line included.
#[test]
fn breaking_a_file_of_somebody_else_keeps_its_last_line() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    let file = stage.file("letter.txt");
    for (letter, place) in [("Dear Ana,\nsee you on Monday", ", line 1"), ("see you", "")] {
        fs::write(&file, letter).unwrap();
        let refused = Stock::open(&file).err().unwrap();
        let words = format!("letter.txt{place}: this program did not write it");
        assert!(refused.contains(&words), "{refused}");
        assert_eq!(fs::read_to_string(&file).unwrap(), letter);
    }
}

#[test]
fn derived_the_order_of_the_words_does_not_make_another_order() {
    let shop = shop(&["web"]);
    let first = shop.ask("web", &["take", "order-1", "lamp=2", "chair=1"]);
    assert_eq!(shop.ask("web", &["take", "order-1", "chair=1", "lamp=2"]), first);
    let refused = shop.ask("web", &["add", "order-1", "chair=1", "lamp=2"]);
    assert_eq!(refused, no("order-1 was already used, for something else"));
}

/// Two programs that write in one log: no line is in the middle of another.
#[cfg(unix)]
#[test]
fn derived_an_error_leaves_in_one_piece() {
    let first = one_piece::first_piece_of(|| command_line::warn("prices.csv: line 7 has no price"));
    assert_eq!(first, "prices.csv: line 7 has no price\n");
}
