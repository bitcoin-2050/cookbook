use std::path::PathBuf;

use super::cards::{Refusal, key_of_code};
#[cfg(unix)]
use super::test_folder::see_each_file_that_is_closed;
use super::test_folder::{
    TestFolder, leave_a_start_that_was_killed, lose_the_last_steps, see_each_damage,
};
use super::*;

/// A shop whose folder is opened again at each call, as by another till.
struct Shop(TestFolder);

impl Shop {
    fn new(test: &str) -> Self {
        Self(TestFolder::new(test))
    }

    fn folder(&self) -> &PathBuf {
        &self.0.0
    }

    fn cards(&self) -> Cards {
        Cards::open_or_make(self.folder()).unwrap()
    }
}

const CODE: &str = "F6R0-GFY7-PK6E-22A4";

#[test]
fn passing_a_card_is_used_in_several_times() {
    let shop = Shop::new("passing");
    assert_eq!(shop.cards().sell(CODE, 5_000), Ok(Receipt { number: 1, cents_left: 5_000 }));
    assert_eq!(shop.cards().pay(CODE, 3_000), Ok(Receipt { number: 2, cents_left: 2_000 }));
    assert_eq!(shop.cards().pay(CODE, 2_000), Ok(Receipt { number: 3, cents_left: 0 }));
}

/// The power went off at the till: was the last payment done? The card tells, and asking changes nothing.
#[test]
fn passing_a_card_tells_what_is_left_on_it() {
    let shop = Shop::new("balance");
    assert_eq!(shop.cards().balance(CODE), Err(Refusal::NoSuchCard));
    shop.cards().sell(CODE, 5_000).unwrap();
    shop.cards().pay(CODE, 3_000).unwrap();
    assert_eq!(shop.cards().balance(&CODE.to_lowercase()), Ok(2_000));
    assert_eq!(shop.cards().balance("F6R0"), Err(Refusal::NotACode));
    assert_eq!(shop.cards().things.last_step(), 2);
    shop.cards().pay(CODE, 2_000).unwrap();
    assert_eq!(shop.cards().balance(CODE), Err(Refusal::NoSuchCard));
}

/// Your own program calls `cards.rs`, and not what reads the command line.
#[test]
fn breaking_an_amount_that_nobody_means_makes_no_receipt() {
    let shop = Shop::new("amounts");
    let mut cards = shop.cards();
    for cents in [0, 100_001, u64::MAX] {
        assert_eq!(cards.sell(CODE, cents), Err(Refusal::NotAnAmount));
    }
    cards.sell(CODE, 100_000).unwrap();
    for cents in [0, 100_001] {
        assert_eq!(cards.pay(CODE, cents), Err(Refusal::NotAnAmount));
    }
    assert_eq!(Refusal::NotAnAmount.to_string(), "an amount goes from 1 to 100000 cents");
    assert_eq!((cards.things.last_step(), cards.owed()), (1, Ok((1, 100_000))));
}

#[test]
fn breaking_a_card_never_gives_more_than_it_holds() {
    let shop = Shop::new("breaking");
    let mut cards = shop.cards();
    cards.sell(CODE, 5_000).unwrap();
    cards.pay(CODE, 3_000).unwrap();
    assert_eq!(cards.pay(CODE, 2_001), Err(Refusal::OnlyLeft { cents: 2_000 }));
    assert_eq!(cards.sell(CODE, 5_000), Err(Refusal::SoldAlready));
    cards.pay(CODE, 2_000).unwrap();
    assert_eq!(cards.pay(CODE, 1), Err(Refusal::NoSuchCard));
    assert_eq!(cards.pay("0000-0000-0000-0000", 1), Err(Refusal::NoSuchCard));
}

#[test]
fn breaking_what_is_typed_wrong_is_refused() {
    for text in ["0", "-5", "50.00", "100001", ""] {
        let expected = format!("{text}: give a number of cents, from 1 to 100000");
        assert_eq!(cents_of(text), Err(expected));
    }
    let shop = Shop::new("typed");
    // Too short, too long, and letters that look like none of a code.
    for code in [
        "",
        "F6R0-GFY7-PK6E-22A",
        "F6R0-GFY7-PK6E-22A44",
        "F6R0-GFY7-PK6E-22A!",
        "F6R0-GFY7-PK6E-22A\u{d8}",
    ] {
        assert_eq!(shop.cards().sell(code, 100), Err(Refusal::NotACode), "{code}");
    }
    // One letter wrong is another card.
    shop.cards().sell(CODE, 100).unwrap();
    assert_eq!(shop.cards().balance("F6R0-GFY7-PK6E-22A5"), Err(Refusal::NoSuchCard));
}

/// O for 0, I or L for 1, U for V: no code has these four letters, and the till takes them for what is printed.
#[test]
fn inverse_letters_that_no_code_has_are_read_as_those_they_look_like() {
    let shop = Shop::new("read-wrong");
    shop.cards().sell("0A1B-0V11-VVC0-10V0", 100).unwrap();
    for typed in ["OAIB-OULI-UVCO-LOUO", "oalb ouil uuco iovo", "0A1B-0V11-VVC0-10V0"] {
        assert_eq!(shop.cards().balance(typed), Ok(100), "{typed}");
    }
}

/// Whatever is typed, two codes that a shop can print never lead to one card: each letter of a code, changed into each of the others.
#[test]
fn derived_two_codes_are_never_read_as_one_card() {
    const LETTERS: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let mut keys = std::collections::HashSet::from([key_of_code(CODE).unwrap()]);
    let mut codes = 1;
    for (position, printed) in CODE.char_indices().filter(|(_, letter)| *letter != '-') {
        for letter in LETTERS.chars().filter(|letter| *letter != printed) {
            let mut other = CODE.to_owned();
            other.replace_range(position..=position, &letter.to_string());
            keys.insert(key_of_code(&other).unwrap());
            codes += 1;
        }
    }
    assert_eq!(keys.len(), codes);
}

/// One payment with two cards is one step: both change, or neither.
#[test]
fn passing_two_cards_pay_together() {
    const OTHER: &str = "9XBA-52WE-3F0T-K7QM";
    let shop = Shop::new("together");
    let mut cards = shop.cards();
    cards.sell(CODE, 1_000).unwrap();
    cards.sell(OTHER, 700).unwrap();
    let too_much = cards.pay_with_several(&[CODE, OTHER], 1_701);
    assert_eq!(too_much, Err(Refusal::OnlyLeft { cents: 1_700 }));
    let twice = cards.pay_with_several(&[CODE, "f6r0 gfy7 pk6e 22a4"], 1_500);
    assert_eq!(twice, Err(Refusal::SameCardTwice));
    assert_eq!(cards.pay_with_several(&[CODE, OTHER], 0), Err(Refusal::NotAnAmount));
    assert_eq!((cards.balance(CODE), cards.balance(OTHER)), (Ok(1_000), Ok(700)));

    let paid = cards.pay_with_several(&[CODE, OTHER], 1_500);

    assert_eq!(paid, Ok(Receipt { number: 3, cents_left: 200 }));
    assert_eq!((cards.balance(CODE), cards.balance(OTHER)), (Err(Refusal::NoSuchCard), Ok(200)));
    assert_eq!(cards.pay_with_several(&[OTHER], 200), Ok(Receipt { number: 4, cents_left: 0 }));
}

/// `gift-cards "$FOLDER" sell 5000` in a script that forgot to say which folder.
#[test]
fn breaking_a_variable_without_a_value_is_no_folder() {
    let words = |words: [&str; 3]| words.map(str::to_owned);
    let refused = "a word is empty: does each variable of your script have a value?";
    assert_eq!(command::refuse_an_empty_one(&words(["", "sell", "5000"])), Err(refused));
    assert_eq!(command::refuse_an_empty_one(&words(["cards", "sell", ""])), Err(refused));
    assert_eq!(command::refuse_an_empty_one(&words(["cards", "sell", "5000"])), Ok(()));
}

/// Two hundred receipts, then the disk loses the end of the file that holds the last ones.
#[test]
fn breaking_a_damaged_folder_says_which_receipts_to_do_again() {
    let shop = Shop::new("damaged");
    let mut cards = shop.cards();
    for _ in 0..200 {
        cards.sell(&new_code().unwrap(), 100).unwrap();
    }
    drop(cards);
    lose_the_last_steps(shop.folder());

    let error = Cards::open(shop.folder()).err().unwrap();
    let NotOpened::Damaged { last_step, lost_steps } = error else { panic!("{error:?}") };
    assert_eq!(last_step + lost_steps, 200);
    let told = what_to_do("cards", &error);
    assert!(told.contains(&format!("receipts {} to 200 cannot be read", last_step + 1)), "{told}");
    let one = what_to_do("cards", &NotOpened::Damaged { last_step: 199, lost_steps: 1 });
    assert!(one.contains(", and receipt 200 cannot be read."), "{one}");

    let last = Things::open_before_the_damage(shop.folder(), KEPT).unwrap().last_step();
    assert_eq!(last, last_step);
    assert_eq!(shop.cards().owed(), Ok((last.try_into().unwrap(), last * 100)));
}

#[test]
fn breaking_each_file_that_is_damaged_is_told() {
    let shop = Shop::new("each-damage");
    for _ in 0..20 {
        shop.cards().sell(&new_code().unwrap(), 100).unwrap();
    }
    see_each_damage(shop.folder(), 2_000, &["Nothing was changed. Put back"], |copy| {
        let cards = Cards::open(copy).map_err(|error| what_to_do("cards", &error))?;
        Ok(cards.owed().unwrap().1)
    });
}

/// A copy made by another account, for example.
#[cfg(unix)]
#[test]
fn neutral_a_file_that_may_not_be_read_is_not_a_damage() {
    let shop = Shop::new("closed");
    shop.cards().sell(CODE, 100).unwrap();
    see_each_file_that_is_closed(shop.folder(), || {
        let cards = Cards::open(shop.folder()).map_err(|error| what_to_do("cards", &error))?;
        Ok(cards.owed().unwrap().1)
    });
}

/// The file that says which receipt is the last one is lost, and the journal is cut too: nothing shows that receipts are missing. The
/// folder opens, says once that it cannot be sure, and gives the last receipt that it has.
#[test]
fn breaking_an_end_that_nobody_can_check_is_told_once() {
    let shop = Shop::new("unsure");
    for _ in 0..200 {
        shop.cards().sell(&new_code().unwrap(), 100).unwrap();
    }
    assert!(!shop.cards().things.is_end_unsure);
    std::fs::remove_file(shop.folder().join("SYNCED")).unwrap();
    lose_the_last_steps(shop.folder());
    let cards = Cards::open(shop.folder()).unwrap();
    assert!(cards.things.is_end_unsure && cards.things.last_step() < 200);
    drop(cards);
    assert!(!shop.cards().things.is_end_unsure);
}

/// The first sale was killed in its first instants: the next one goes through.
#[test]
fn inverse_a_first_sale_that_was_killed_is_done_again() {
    let shop = Shop::new("killed");
    leave_a_start_that_was_killed(shop.folder());
    assert_eq!(shop.cards().sell(CODE, 700), Ok(Receipt { number: 1, cents_left: 700 }));
}

/// Files of somebody else are there: a sale makes nothing beside them, and says why.
#[test]
fn breaking_a_folder_with_other_files_is_left_alone() {
    let shop = Shop::new("others");
    std::fs::create_dir_all(shop.folder()).unwrap();
    std::fs::write(shop.folder().join("letter.txt"), "dear ana").unwrap();
    assert_eq!(Cards::open_or_make(shop.folder()).err(), Some(NotOpened::OtherFiles));
    assert_eq!(Cards::open(shop.folder()).err(), Some(NotOpened::NothingHere));
}

#[test]
fn neutral_a_refused_payment_takes_nothing() {
    let shop = Shop::new("neutral");
    let mut cards = shop.cards();
    cards.sell(CODE, 5_000).unwrap();
    cards.pay(CODE, 9_000).unwrap_err();
    assert_eq!(cards.owed(), Ok((1, 5_000)));
    assert_eq!(cards.things.last_step(), 1);
}

/// Only a sale makes a folder: a name typed wrong is seen at once.
#[test]
fn neutral_a_folder_typed_wrong_is_not_made() {
    let shop = Shop::new("typo");
    assert_eq!(Cards::open(shop.folder()).err(), Some(NotOpened::NothingHere));
    assert!(!shop.folder().exists());
}

#[test]
fn inverse_a_code_typed_without_its_dashes_is_the_same_card() {
    let shop = Shop::new("inverse");
    let mut cards = shop.cards();
    cards.sell(CODE, 700).unwrap();
    let typed = CODE.replace('-', " ").to_lowercase();
    assert_eq!(cards.pay(&typed, 200).unwrap().cents_left, 500);
}

/// Twenty tills open the folder at once: each waits for its turn, and the card gives what it held.
#[test]
fn derived_tills_that_come_together_take_turns() {
    let shop = Shop::new("tills");
    shop.cards().sell(CODE, 1_500).unwrap();
    let paid = std::thread::scope(|scope| {
        let tills: Vec<_> = (0..20).map(|_| scope.spawn(|| shop.cards().pay(CODE, 100))).collect();
        tills.into_iter().flat_map(|till| till.join().unwrap()).count()
    });
    assert_eq!(paid, 15);
    assert_eq!(shop.cards().owed(), Ok((0, 0)));
}

/// Each code is new, and the folder holds none of them.
#[test]
fn derived_the_folder_does_not_give_the_codes_away() {
    let shop = Shop::new("secret");
    let mut cards = shop.cards();
    let code = new_code().unwrap();
    assert_ne!(new_code().unwrap(), code);
    cards.sell(&code, 100).unwrap();
    let letters = code.replace('-', "");
    let moment = cards.things.now().unwrap();
    moment
        .each(|key, card| {
            assert!(!key.txid.windows(4).any(|bytes| letters.as_bytes().starts_with(bytes)));
            assert!(card.text.is_empty());
        })
        .unwrap();
}

/// The codes that the program drew had 80 bits, too few against a quantum computer that would have a copy of the folder. The cards that were sold with
/// them are still good.
#[test]
fn derived_a_new_code_has_160_random_bits_and_a_short_one_is_taken_too() {
    let code = new_code().unwrap();
    let groups: Vec<usize> = code.split('-').map(str::len).collect();
    assert_eq!(groups, [4; 8]);
    let shop = Shop::new("long-codes");
    let mut cards = shop.cards();
    cards.sell(&code, 700).unwrap();
    cards.sell(CODE, 500).unwrap();
    assert_eq!((cards.balance(&code), cards.balance(CODE)), (Ok(700), Ok(500)));
    // Half of a long code is not a short one that somebody sold.
    assert_eq!(cards.balance(&code[..19]), Err(Refusal::NoSuchCard));
    assert_eq!(cards.balance(&code[..29]), Err(Refusal::NotACode));
}

/// The printer of receipts was off: the card was sold, the program ended with 0, and its code was nowhere.
#[test]
fn breaking_a_code_that_nobody_read_is_said_again() {
    let line = "K7QP-2M4X holds 5000 cents, receipt 12";
    assert!(told_once(Ok(()), line).is_ok());
    let gone = std::io::Error::from(std::io::ErrorKind::BrokenPipe);
    let error = told_once(Err(gone.into()), line).unwrap_err();
    assert!(error.to_string().ends_with(line), "{error}");
    assert_ne!(command::end(Err(error)), ExitCode::SUCCESS);
}
