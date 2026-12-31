use bitcoin2050_consensus::{BlockHeight, ChainParameters, SEQUENCE_FINAL, UnixTimeSeconds};

use super::*;
use crate::dates::{NO_WAIT, WAIT_IN_TIME};

/// The payment of the sample, which its wallet dated from block 112.
fn payment() -> Transaction {
    read_transaction(concat!(env!("CARGO_MANIFEST_DIR"), "/../sample/transaction.hex")).unwrap()
}

fn dated(lock_time: u32) -> Transaction {
    Transaction { lock_time, ..payment() }
}

fn clock(next_height: u32, median_time: i64) -> Clock {
    Clock {
        next_height: BlockHeight::new(next_height),
        median_time: UnixTimeSeconds::new(median_time),
    }
}

/// What the program says.
fn when(transaction: &Transaction, clock: Clock) -> String {
    sentence_of(&departure_of(transaction, clock), clock.next_height.value())
}

#[test]
fn passing_a_payment_whose_block_has_come_can_leave() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/headers.hex");
    let headers = read_headers(&sample).unwrap();
    let mut times: Vec<u32> = headers.iter().rev().take(11).map(|header| header.time).collect();
    let now = UnixTimeSeconds::new(1_900_000_000);
    let chain = CheckedChain::check_whole(headers, &ChainParameters::REGTEST, now).unwrap();
    let clock = Clock::of_chain(&chain).unwrap();
    assert_eq!(when(&payment(), clock), "it can leave now, in block 123");
    times.sort_unstable();
    assert_eq!(clock.median_time, UnixTimeSeconds::new(times[5].into()));
    assert_eq!(when(&payment(), self::clock(113, 0)), "it can leave now, in block 113");
}

#[test]
fn breaking_a_payment_that_is_too_early_says_how_long_to_wait() {
    let words = "it can leave in block 113: 1 block to wait";
    assert_eq!(when(&payment(), clock(112, 0)), words);
    let (now, in_30_days) = (1_800_000_000, 1_802_599_200);
    let words = "it can leave in 30 days and 2 hours";
    assert_eq!(when(&dated(in_30_days), clock(900_000, now)), words);
}

/// The network wants the clock of the blocks past the date, and not on it.
#[test]
fn breaking_the_second_of_the_date_is_still_too_early() {
    let date = 1_800_000_000;
    let on_the_date = departure_of(&dated(date), clock(900_000, date.into()));
    assert_eq!(on_the_date, Departure::InSeconds(1));
    let after = departure_of(&dated(date), clock(900_000, i64::from(date) + 1));
    assert_eq!(after, Departure::Now);
}

#[test]
fn neutral_without_a_date_it_can_leave_at_any_height() {
    assert_eq!(when(&dated(0), clock(1, 0)), "it can leave now, in block 1");
}

/// The mistake that loses the date: a wallet that writes the last sequence everywhere.
#[test]
fn inverse_a_date_that_no_input_asks_for_does_not_count() {
    let mut payment = dated(900_000);
    let words = "it can leave in block 900001: 899801 blocks to wait";
    assert_eq!(when(&payment, clock(200, 0)), words);
    for input in &mut payment.inputs {
        input.sequence = SEQUENCE_FINAL;
    }
    let words = "its date does not count: no input asks for it. It can leave now";
    assert_eq!(when(&payment, clock(200, 0)), words);
}

/// The page has a script that sends the payment once the program ends well.
#[test]
fn breaking_a_payment_that_lost_its_date_is_not_sent_by_a_script() {
    let clock = clock(123, 1_700_000_000);
    let mut without_its_date = dated(900_001);
    without_its_date.inputs.iter_mut().for_each(|input| input.sequence = SEQUENCE_FINAL);
    let lost = departure_of(&without_its_date, clock);
    assert_eq!(lost, Departure::NowWhateverItsDate);
    assert_eq!(may_be_sent(&lost, &[]), Err(DATE_IS_LOST));
    assert_eq!(may_be_sent(&departure_of(&payment(), clock), &[]), Ok(()));
    assert_eq!(may_be_sent(&Departure::InSeconds(HOUR), &[]), Err(TOO_EARLY));
    let waits = [(0, Departure::InSeconds(HOUR))];
    assert_eq!(may_be_sent(&Departure::Now, &waits), Err(TOO_EARLY));
}

fn sample_chain() -> CheckedChain {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/headers.hex");
    let now = UnixTimeSeconds::new(1_900_000_000);
    CheckedChain::check_whole(read_headers(&sample).unwrap(), &ChainParameters::REGTEST, now)
        .unwrap()
}

fn waiting_for(sequence: u32) -> Transaction {
    let mut payment = payment();
    payment.inputs[0].sequence = sequence;
    payment
}

/// A script sends what comes out of here without an error, and the network would refuse it.
#[test]
fn breaking_a_coin_that_is_too_young_keeps_the_payment_here() {
    let chain = sample_chain();
    let heights = |height: &str| [height, height, height].map(str::to_owned); // one for each input
    let ten_blocks = waiting_for(10);
    let wait = Departure::InBlock { height: 130, blocks_to_wait: 7 };
    assert_eq!(waits_of_the_coins(&ten_blocks, &heights("120"), &chain), Ok(vec![(0, wait)]));
    let unknown = "input 0 waits until its coin is 10 blocks old: give the heights of the blocks where the coins came, one \
                   for each input";
    assert_eq!(waits_of_the_coins(&ten_blocks, &[], &chain), Err(unknown.to_owned()));
    let not_there = "this chain has no block 123 where a coin came".to_owned();
    assert_eq!(waits_of_the_coins(&ten_blocks, &heights("123"), &chain), Err(not_there));
}

/// One height was forgotten, or typed twice: "it can leave now" was said of a payment that has seven blocks to wait.
#[test]
fn breaking_heights_that_are_not_one_for_each_input_are_refused() {
    let chain = sample_chain();
    let mut payment = waiting_for(0);
    payment.inputs.truncate(1);
    let mut second = payment.inputs[0].clone();
    second.sequence = 10;
    payment.inputs.push(second);
    let of = |heights: &[&str]| {
        let heights: Vec<String> = heights.iter().map(|height| (*height).to_owned()).collect();
        waits_of_the_coins(&payment, &heights, &chain)
    };
    let wait = Departure::InBlock { height: 130, blocks_to_wait: 7 };
    assert_eq!(of(&["100", "120"]), Ok(vec![(1, wait)]));
    let words =
        "for 2 inputs: give the height of the block of each coin, in the order of the inputs";
    assert_eq!(of(&["120"]), Err(format!("1 height {words}")));
    assert_eq!(of(&["100", "100", "120"]), Err(format!("3 heights {words}")));
}

/// Three blocks for the coin, and a month for the date: whoever reads the first one alone would come back for nothing.
#[test]
fn passing_a_payment_that_waits_for_two_things_says_both() {
    let clock = clock(123, 1_800_000_000);
    let coin = [(0, Departure::InBlock { height: 126, blocks_to_wait: 3 })];
    let coin_sentence =
        "input 0 waits for the age of its coin: it can leave in block 126: 3 blocks to wait";
    let date = departure_of(&dated(1_802_592_000), clock);
    let date_sentence = "it waits for its date too: it can leave in 30 days and 0 hours";
    assert_eq!(sentences_of(&date, &coin, clock), [coin_sentence, date_sentence]);
    assert_eq!(sentences_of(&date, &[], clock), ["it can leave in 30 days and 0 hours"]);
    assert_eq!(sentences_of(&Departure::Now, &coin, clock), [coin_sentence]);
    let now = ["it can leave now, in block 123"];
    assert_eq!(sentences_of(&Departure::Now, &[], clock), now);
}

#[test]
fn passing_a_coin_that_is_old_enough_lets_the_payment_leave() {
    let (chain, last) = (sample_chain(), 122);
    for (sequence, coin_height) in [(10, last - 9), (WAIT_IN_TIME | 1, 1)] {
        let payment = waiting_for(sequence);
        let heights = vec![coin_height.to_string(); payment.inputs.len()];
        assert_eq!(waits_of_the_coins(&payment, &heights, &chain), Ok(Vec::new()));
    }
}

/// Half an hour before, it does not say "in 0 days and 0 hours".
#[test]
fn derived_the_last_hour_is_told() {
    let words = |seconds| sentence_of(&Departure::InSeconds(seconds), 1);
    assert_eq!(words(1_800), "it can leave in less than an hour");
    assert_eq!(words(3_600), "it can leave in 0 days and 1 hour");
}

#[test]
fn derived_the_age_that_an_input_wants_is_read_in_its_sequence() {
    let mut payment = payment();
    for (sequence, expected) in [
        (144, Some(Age::Blocks(144))),
        (WAIT_IN_TIME | 169, Some(Age::Seconds(169 * 512))),
        (0, None),
        (NO_WAIT | 144, None),
        (0xffff_fffd, None),
    ] {
        payment.inputs[0].sequence = sequence;
        assert_eq!(age_wanted_by(&payment, &payment.inputs[0]), expected, "{sequence:x}");
    }
    // Before version 2, the same number meant nothing.
    payment.version = 1;
    payment.inputs[0].sequence = 144;
    assert_eq!(age_wanted_by(&payment, &payment.inputs[0]), None);
}
