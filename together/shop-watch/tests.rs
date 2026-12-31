use std::fs;
use std::time::SystemTime;

use bitcoin2050_p2p::message::ServiceFlags;
use bitcoin2050_p2p::network::Network;
use bitcoin2050_primitives::{Block, SerializedAmount};

use super::*;
use crate::shop::CONFIRMATIONS;
use crate::test_node::{Node, on_another_branch, sample};

/// Block 113 of the sample pays 1.25, then 0.5, to the first, and 0.99992870 to the second.
const PAID: &str = "order-17 bcrt1qjy4eldg62rj0sdh42sykakh0hw9u06wcdycesa 1.75";
const PAID_IN_PART: &str = "order-18 bcrt1qcaffqvzjv09lxg86nfgwa80h9k5zerm64hurqs 1";

/// A shop with its orders, and a node. The folder is removed at the end.
struct Street {
    shop: Shop,
    node: Node,
    watcher: Option<Watcher>,
}

impl Street {
    /// The shop opens when the chain has these blocks.
    fn new(test: &str, orders: &[&str], blocks: &[Block]) -> Self {
        let folder = std::env::temp_dir().join(format!("shop-watch-{}-{test}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("orders"), orders.join("\n")).unwrap();
        let shop = Shop { folder, network: Network::Regtest };
        let node = Node::with(blocks, ServiceFlags::NETWORK);
        let mut street = Self { shop, node, watcher: None };
        assert_eq!(street.news(blocks), Ok(Vec::new()));
        street
    }

    /// What the shop learns when the node has this chain.
    fn news(&mut self, chain: &[Block]) -> Result<Vec<String>, String> {
        self.node.has(chain);
        let shop = &self.shop;
        let watcher = self.watcher.get_or_insert_with(|| watcher_in(shop).unwrap());
        let mut lines = Vec::new();
        let caught_up = catch_up(&mut self.node.call(), watcher, PATIENCE, |news| {
            lines.extend(tell_the_shop(shop, news)?);
            Ok(())
        });
        caught_up.map(|()| lines).map_err(|error| error.to_string())
    }

    /// The program stops, and starts again later.
    fn restart(&mut self) {
        self.watcher = None;
    }

    fn orders(&self, text: &str) -> Result<Vec<String>, String> {
        fs::write(self.shop.folder.join("orders"), text).unwrap();
        self.shop.states().map_err(|error| error.to_string())
    }
}

impl Drop for Street {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.shop.folder);
    }
}

fn lines(expected: &[&str]) -> Vec<String> {
    expected.iter().map(|line| (*line).to_owned()).collect()
}

#[test]
fn passing_an_order_is_seen_then_paid_once_its_block_is_deep_enough() {
    let blocks = sample();
    let mut street = Street::new("passing", &[PAID, PAID_IN_PART], &blocks[..113]);
    let seen = [
        "order-17: 1.75000000 BTC came, sure at block 115",
        "order-18: 0.99992870 BTC came, 0.00007130 BTC to come",
    ];
    assert_eq!(street.news(&blocks[..114]).unwrap(), lines(&seen));
    assert_eq!(street.news(&blocks[..115]).unwrap(), lines(&[]));
    assert_eq!(street.news(&blocks[..116]).unwrap(), lines(&["order-17: paid, 1.75000000 BTC"]));
    assert_eq!(street.news(&blocks[..117]).unwrap(), lines(&[]));
    let states = ["order-17: paid, 1.75000000 BTC", seen[1]];
    assert_eq!(street.shop.states().unwrap(), states);
}

/// The program stopped a week ago, and nobody knows: the orders look as they did that day.
#[test]
fn breaking_a_program_that_stopped_shows_since_when() {
    let blocks = sample();
    let mut street = Street::new("stopped", &[PAID], &blocks[..113]);
    let never = "no block was read yet: is shop-watch watch running?";
    assert_eq!(street.shop.last_read().unwrap(), never);
    street.news(&blocks[..115]).unwrap();
    assert_eq!(street.shop.last_read().unwrap(), "block 114 was read last, 0 minutes ago");
    let payments = fs::File::options().append(true).open(street.shop.folder.join("payments"));
    let payments = payments.unwrap();
    for (seconds, words) in [(90, "1 minute"), (7_200, "2 hours"), (7 * 86_400, "7 days")] {
        payments.set_modified(SystemTime::now() - Duration::from_secs(seconds)).unwrap();
        let expected = format!("block 114 was read last, {words} ago");
        assert_eq!(street.shop.last_read().unwrap(), expected);
    }
}

/// A node that lies was called again every five seconds, for ever, without a word of what to do.
#[test]
fn breaking_a_node_that_gives_nothing_good_is_left_for_another() {
    let mut calls = EmptyCalls::default();
    for _ in 0..5 {
        assert_eq!(calls.advice(), "calling again");
    }
    let another = "calling again. This node gives nothing good: call another one";
    assert_eq!([calls.advice(), calls.advice()], [another; 2]);
    calls.forget();
    assert_eq!(calls.advice(), "calling again");
}

/// A customer pays twice, or types one zero too many: the shop hears that it has something to give back.
#[test]
fn derived_what_was_paid_too_much_is_told() {
    let blocks = sample();
    let less = PAID.replace("1.75", "1.25");
    let mut street = Street::new("more", &[&less], &blocks[..113]);
    let news = street.news(&blocks[..116]).unwrap();
    let paid = "order-17: paid, 1.75000000 BTC, 0.50000000 BTC too much";
    assert_eq!(news.last().unwrap(), paid);
}

/// The block that held the payment was replaced by another one, without it.
#[test]
fn breaking_a_payment_whose_block_lost_its_place_counts_no_more() {
    let blocks = sample();
    let mut street = Street::new("lost", &[PAID], &blocks[..113]);
    street.news(&blocks[..115]).unwrap();
    let mut branch = blocks[..113].to_vec();
    for empty in &blocks[115..119] {
        let parent = branch.last().unwrap().block_hash();
        branch.push(on_another_branch(empty, parent));
    }
    assert_eq!(
        street.news(&branch).unwrap(),
        lines(&["order-17: 0.00000000 BTC came, 1.75000000 BTC to come"])
    );
    let payments = fs::read_to_string(street.shop.folder.join("payments")).unwrap();
    assert!(payments.starts_with("read-up-to 116 sha256 "), "{payments}");
    assert_eq!(payments.lines().count(), 1);
}

const TAKEN: &str = "order-17: paid, 1.75000000 BTC";

/// One bit of `payments` was enough: an order was paid that was not, or the other way round, and nothing said so.
#[test]
fn breaking_payments_that_the_disk_has_changed_are_never_believed() {
    let blocks = sample();
    let mut street = Street::new("bits", &[PAID, PAID_IN_PART], &blocks[..113]);
    street.news(&blocks[..116]).unwrap();
    let path = street.shop.folder.join("payments");
    let written = fs::read(&path).unwrap();
    let refused = |payments: &[u8]| {
        fs::write(&path, payments).unwrap();
        let refusal = street.shop.states().unwrap_err().to_string();
        assert!(
            refusal.contains("payments: this file is damaged: put your last copy"),
            "{refusal}"
        );
    };
    // One bit in each byte at least, and not always the same.
    for place in (0..written.len() * 8).step_by(7) {
        let mut changed = written.clone();
        changed[place / 8] ^= 1 << (place % 8);
        refused(&changed);
    }
    for length in (0..written.len()).rev().step_by(7) {
        refused(&written[..length]);
    }
    fs::write(&path, &written).unwrap();
    assert_eq!(street.shop.states().unwrap()[0], TAKEN);
}

/// `headers.dat` was damaged, and the program says to delete it. It believed then that the shop was new, and what was paid while it was off stayed unpaid
/// for ever.
#[test]
fn breaking_headers_that_were_deleted_lose_no_payment() {
    let blocks = sample();
    // Closed after some blocks, or before the first one.
    for (test, read) in [("deleted", 113), ("deleted-at-once", 101)] {
        let mut street = Street::new(test, &[PAID], &blocks[..101]);
        let watcher = street.watcher.as_ref().unwrap();
        street.shop.begin_at(watcher.height()).unwrap();
        street.news(&blocks[..read]).unwrap();
        street.restart();
        fs::remove_file(street.shop.headers_path()).unwrap();
        assert_eq!(street.news(&blocks[..116]).unwrap().last().unwrap(), TAKEN);
    }
}

/// The two files are of two days.
#[test]
fn inverse_a_copy_of_yesterday_reads_the_blocks_since_then() {
    let blocks = sample();
    let mut street = Street::new("yesterday", &[PAID], &blocks[..101]);
    street.news(&blocks[..112]).unwrap();
    let files = [street.shop.folder.join("payments"), street.shop.headers_path()];
    let yesterday = files.each_ref().map(|path| fs::read(path).unwrap());
    street.news(&blocks[..116]).unwrap();
    for (path, copy) in files.iter().zip(&yesterday) {
        // Put back under a program that is at work, `payments` would have a hole.
        fs::write(path, copy).unwrap();
        if path.ends_with("payments") {
            let refusal = street.news(&blocks[..117]).unwrap_err();
            assert!(refusal.ends_with("payments: it stops at block 111: start shop-watch again"));
        }
        street.restart();
        street.news(&blocks[..117]).unwrap();
        assert_eq!(street.shop.states().unwrap(), [TAKEN]);
    }
}

/// `payments` is gone, and there is no copy: the shop says what to write in it, and finds the payment again.
#[test]
fn breaking_payments_that_are_gone_are_told_and_read_again() {
    let blocks = sample();
    let mut street = Street::new("gone", &[PAID], &blocks[..113]);
    street.news(&blocks[..116]).unwrap();
    street.restart();
    let path = street.shop.folder.join("payments");
    fs::remove_file(&path).unwrap();
    let refusals = [street.shop.states().map(|_| ()), watcher_in(&street.shop).map(|_| ())];
    for refusal in refusals {
        let refusal = refusal.unwrap_err().to_string();
        assert!(
            refusal.contains("payments: this file is missing: put your last copy"),
            "{refusal}"
        );
    }
    // As people write it: without its end, then as the Notepad of Windows saves it.
    fs::write(&path, "read-up-to 105").unwrap();
    let refusal = watcher_in(&street.shop).map(|_| ()).unwrap_err().to_string();
    assert!(refusal.contains("this line has no end. If you wrote it, press Enter"), "{refusal}");
    fs::write(&path, "\u{feff}read-up-to 105\r\n").unwrap();
    assert_eq!(street.news(&blocks[..116]).unwrap().last().unwrap(), TAKEN);
}

/// The site writes its list again each hour, and a block came while it was empty: the customer had paid, and the order never knew.
#[test]
fn breaking_a_block_that_comes_while_the_list_is_empty_waits_for_it() {
    let blocks = sample();
    let mut street = Street::new("empty", &[PAID], &blocks[..113]);
    street.orders("").unwrap();
    let refusal = street.news(&blocks[..115]).unwrap_err();
    let words = "orders: this file is empty, and block 113 waits for an order. All are served? Write `no order` in it";
    assert!(refusal.ends_with(words), "{refusal}");
    street.orders(PAID).unwrap();
    assert_eq!(street.news(&blocks[..116]).unwrap().last().unwrap(), TAKEN);
}

/// Every order was served, and the blocks waited for two days: a node that prunes had lost those that came first.
#[test]
fn neutral_a_shop_that_says_it_has_no_order_goes_on() {
    let blocks = sample();
    let mut street = Street::new("no-order", &[PAID], &blocks[..113]);
    street.orders("no order\n").unwrap();
    assert_eq!(street.news(&blocks[..115]).unwrap(), Vec::<String>::new());
    let read = street.shop.last_read().unwrap();
    assert!(read.starts_with("block 114 was read last"), "{read}");
}

/// "sure at block 115", and just below "block 115 was read last": the block came between two readings of the file.
#[cfg(unix)]
#[test]
fn derived_the_orders_and_the_last_block_are_of_one_moment() {
    use std::sync::atomic::{AtomicBool, Ordering};

    let blocks = sample();
    let mut street = Street::new("one-moment", &[PAID], &blocks[..113]);
    let path = street.shop.folder.join("payments");
    let ledgers = [114, 116].map(|count| {
        street.news(&blocks[..count]).unwrap();
        fs::read(&path).unwrap()
    });
    let (shop, is_over) = (&street.shop, AtomicBool::new(false));
    thread::scope(|scope| {
        scope.spawn(|| {
            let new = path.with_extension("new");
            for ledger in ledgers.iter().cycle() {
                fs::write(&new, ledger).unwrap();
                fs::rename(&new, &path).unwrap();
                if is_over.load(Ordering::Relaxed) {
                    break;
                }
            }
        });
        let reports: Vec<_> = (0..4_000).map(|_| shop.report()).collect();
        is_over.store(true, Ordering::Relaxed);
        for report in reports {
            let report = report.unwrap();
            let is_paid = report[0] == TAKEN;
            assert_eq!(is_paid, report[1].starts_with("block 115 was read last"), "{report:?}");
        }
    });
}

/// It had no sum. It gets one with the next block.
#[test]
fn neutral_the_payments_of_before_are_still_read() {
    let blocks = sample();
    let mut street = Street::new("before", &[PAID], &blocks[..113]);
    street.news(&blocks[..115]).unwrap();
    street.restart();
    let path = street.shop.folder.join("payments");
    let written = fs::read_to_string(&path).unwrap();
    let (first, payments) = written.split_once('\n').unwrap();
    let (first, _) = first.split_once(" sha256 ").unwrap();
    fs::write(&path, format!("{first}\n{payments}")).unwrap();
    assert_eq!(street.news(&blocks[..116]).unwrap(), lines(&[TAKEN]));
    assert!(fs::read_to_string(&path).unwrap().starts_with("read-up-to 115 sha256 "));
}

/// Somebody makes blocks alone, in a second, at the difficulty that they like, and pays themselves an order in them.
#[test]
fn breaking_a_payment_that_the_node_invents_is_not_believed() {
    let blocks = sample();
    let mut street = Street::new("invented", &[PAID], &blocks[..113]);
    let mut invented = blocks[..113].to_vec();
    for paying in &blocks[113..116] {
        let mut block = paying.clone();
        block.header.bits = 0x2010_0000; // not the one of this network, and easy to reach
        let parent = invented.last().unwrap().block_hash();
        invented.push(on_another_branch(&block, parent));
    }
    let refusal = street.news(&invented).unwrap_err();
    assert!(refusal.starts_with("block 113: "), "{refusal}");
    let nothing = ["order-17: 0.00000000 BTC came, 1.75000000 BTC to come"];
    assert_eq!(street.shop.states().unwrap(), nothing);
    // The next node tells the truth, and is believed.
    assert_eq!(
        street.news(&blocks[..116]).unwrap().last().unwrap(),
        "order-17: paid, 1.75000000 BTC"
    );
}

/// All of a chain made alone follows the rules. On the main network, it does not have the work.
#[test]
fn breaking_a_whole_chain_with_too_little_work_is_not_believed() {
    let main_network = bitcoin2050_p2p::header_chain::HeaderChain::new(Network::Mainnet);
    let refusal = check_difficulty(&main_network, 0).unwrap_err().to_string();
    let expected = "this node gives a chain with too little work: it is not that of the network";
    assert_eq!(refusal, expected);
}

#[test]
fn breaking_an_amount_that_cannot_be_pays_nothing() {
    let mut blocks = sample();
    let street = Street::new("amount", &[PAID], &blocks[..113]);
    for transaction in &mut blocks[113].transactions {
        for output in &mut transaction.outputs {
            output.value = SerializedAmount(i64::MAX);
        }
    }
    let news = street.shop.read_block(113, &blocks[113]);
    assert_eq!(news.unwrap(), Vec::<String>::new());
}

#[test]
fn breaking_a_mistake_in_the_orders_says_where() {
    let street = Street::new("mistakes", &[PAID], &sample()[..1]);
    let second = |line: &str| {
        let refusal = street.orders(&format!("{PAID}\n\n{line}\n")).unwrap_err();
        refusal.split_once("orders: ").unwrap().1.to_owned()
    };
    assert_eq!(second("order-18"), "line 3: an order is a name, an address and a price");
    let twin = "line 3: order-17 has this name or this address already";
    assert_eq!(second(&PAID.replace("order-17", "order-19")), twin);
    assert_eq!(second(&PAID_IN_PART.replace("order-18", "order-17")), twin);
    assert_eq!(second(&PAID_IN_PART.replace(" 1", " 0")), "line 3: a payment is above zero");
    assert_eq!(second(&PAID_IN_PART.replace(" 1", " -1")), "line 3: a payment is above zero");
    let elsewhere = "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4";
    let other_network = format!("line 3: {elsewhere} is an address of another network");
    assert_eq!(second(&format!("order-18 {elsewhere} 1")), other_network);
    let typed_wrong = second(&PAID_IN_PART.replace("bcrt1", "bcrt2"));
    assert!(typed_wrong.starts_with("line 3: ") && !typed_wrong.contains("network"));
    assert!(second(&PAID_IN_PART.replace("bcrt1", "bc1")).starts_with("line 3: "));
}

#[test]
fn neutral_blocks_that_pay_nobody_and_empty_lines_say_nothing() {
    let blocks = sample();
    let mut street = Street::new("neutral", &["", PAID_IN_PART, ""], &blocks[..100]);
    assert_eq!(street.news(&blocks[..113]).unwrap(), lines(&[]));
    let states = street.shop.states().unwrap();
    assert_eq!(states.len(), 1);
    // The same file, from the Notepad of Windows.
    let saved = format!("\u{feff}{PAID_IN_PART}\r\n\r\n");
    assert_eq!(street.orders(&saved).unwrap(), states);
}

/// The shop was off for four blocks, and its power failed just after it had read one of them.
#[test]
fn inverse_what_was_paid_while_the_shop_was_off_is_found_once() {
    let blocks = sample();
    let mut street = Street::new("off", &[PAID], &blocks[..112]);
    street.restart();
    let news = street.news(&blocks[..115]).unwrap();
    assert_eq!(news, lines(&["order-17: 1.75000000 BTC came, sure at block 115"]));
    // The ledger had the block, and the headers did not: it is told again.
    assert_eq!(street.shop.read_block(113, &blocks[113]).unwrap(), Vec::<String>::new());
    assert_eq!(street.shop.read_block(114, &blocks[114]).unwrap(), Vec::<String>::new());
    street.restart();
    assert_eq!(street.news(&blocks[..116]).unwrap(), lines(&["order-17: paid, 1.75000000 BTC"]));
}

#[test]
fn derived_an_order_written_while_the_shop_is_open_is_seen() {
    let blocks = sample();
    let mut street = Street::new("added", &[PAID_IN_PART], &blocks[..113]);
    street.orders(&format!("{PAID_IN_PART}\n{PAID}\n")).unwrap();
    assert_eq!(
        street.news(&blocks[..116]).unwrap().last().unwrap(),
        "order-17: paid, 1.75000000 BTC"
    );
    assert_eq!(CONFIRMATIONS, 3);
}

#[test]
fn derived_a_node_that_threw_old_blocks_away_is_not_enough_after_a_long_stop() {
    let street = Street::new("old", &[PAID], &sample()[..1]);
    let refusal = tell_the_shop(&street.shop, News::TooOld { up_to: 212 }).unwrap_err().to_string();
    let expected = "this node no longer has the blocks up to 212: call one that keeps them all";
    assert_eq!(refusal, expected);
}
