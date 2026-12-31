use std::fs;
use std::sync::PoisonError;

use demonstration::{Bank, play};
use ledger::{MOST_CENTS, Refusal, Total};
use stage::Stage;

use super::*;

/// Ana has 1000.00 in the north, Ben 1.00 in the north, Chloe 10.00 in the south.
fn ledger() -> (Stage, Ledger) {
    let stage = Stage::new("branch-ledger-test").unwrap();
    let mut ledger = Ledger::open(&stage.at("ledger")).unwrap();
    ledger.open_account("north", "ana", 100_000).unwrap();
    ledger.open_account("north", "ben", 100).unwrap();
    ledger.open_account("south", "chloe", 1_000).unwrap();
    (stage, ledger)
}

fn pay(ledger: &mut Ledger, branch: &str, text: &str) -> Result<u64, Refusal> {
    ledger.transfer(branch, &Transfer::read(text)?)
}

const WHOLE: Total = Total { accounts: 3, cents: 101_100 };

#[test]
fn passing_money_moves_between_branches() {
    let (_stage, mut ledger) = ledger();
    assert_eq!(pay(&mut ledger, "north", "1 ana chloe 25000"), Ok(75_000));
    assert_eq!(pay(&mut ledger, "south", "1 chloe ben 26000"), Ok(0));
    assert_eq!(ledger.balance("north", "ben"), Ok(26_100));
    assert_eq!(ledger.total(), Ok(WHOLE));
}

#[test]
fn passing_the_commands_of_the_page() {
    let stage = Stage::new("branch-ledger-commands").unwrap();
    let place = |name: &str| stage.at(name).display().to_string();
    let say = |words: &[&str]| {
        let words: Vec<OsString> = words.iter().map(OsString::from).collect();
        run(&words).map_err(|error| error.to_string())
    };
    let books = place("books");
    assert_eq!(
        say(&["open", &books, "north", "ana", "100000"]).unwrap(),
        "ana, client of north, has 1000.00"
    );
    assert_eq!(
        say(&["open", &books, "north", "ana", "5"]).unwrap_err(),
        "the account ana is there already"
    );
    say(&["open", &books, "south", "chloe", "5000"]).unwrap();
    assert_eq!(say(&["total", &books]).unwrap(), "2 accounts, 1050.00");

    let bank = Bank::open().unwrap();
    bank.office.friend("north").unwrap();
    let address = bank.office.address.to_string();
    let at = |name: &str| bank.office.stage.at(name).display().to_string();
    let (secret, public) = (at("north.secret"), at("office.public"));
    let paid = say(&["pay", &address, &secret, &public, "17", "ana", "chloe", "25000"]).unwrap();
    assert_eq!(paid, "17: 250.00 from ana to chloe; ana has 750.00");
    let refused = say(&["pay", &address, &secret, &public, "17", "ana", "chloe", "1"]).unwrap_err();
    assert_eq!(refused, "17 was used for another transfer");
    let no_port = say(&["pay", "office", &secret, &public, "18", "ana", "chloe", "1"]).unwrap_err();
    assert_eq!(no_port, "office: a name and its port are expected, 127.0.0.1:7300 for example");
}

/// After a breakdown, somebody compares the sum: "0 accounts, 0.00" would say that all the money is gone.
#[test]
fn breaking_a_ledger_whose_name_has_a_wrong_letter_is_not_an_empty_one() {
    let stage = Stage::new("branch-ledger-wrong-name").unwrap();
    let absent = stage.at("boosk");
    let folder = absent.display().to_string();
    for words in [vec!["total", &folder], vec!["serve", &folder, "127.0.0.1:0", "a", "b"]] {
        let words: Vec<OsString> = words.iter().map(OsString::from).collect();
        let said = run(&words).unwrap_err().to_string();
        assert_eq!(said, format!("{folder}: nothing is kept here: is this the right folder?"));
    }
    assert!(!absent.exists());
}

#[test]
fn breaking_what_a_branch_may_not_do() {
    let (_stage, mut ledger) = ledger();
    let mut refused = |branch, text| pay(&mut ledger, branch, text).unwrap_err();
    assert_eq!(refused("south", "1 ana chloe 100"), Refusal::OfAnotherBranch("ana".to_owned()));
    assert_eq!(refused("north", "1 ana zoe 100"), Refusal::NoSuchAccount("zoe".to_owned()));
    assert_eq!(refused("north", "1 zoe ana 100"), Refusal::NoSuchAccount("zoe".to_owned()));
    assert_eq!(refused("north", "1 ben ana 101"), Refusal::OnlyLeft { cents: 100 });
    assert_eq!(refused("north", "1 ana ana 100"), Refusal::SameAccount);
    assert_eq!(ledger.balance("south", "ana"), Err(Refusal::OfAnotherBranch("ana".to_owned())));
    assert_eq!(ledger.total(), Ok(WHOLE));
}

#[test]
fn breaking_what_is_no_transfer() {
    let too_much = format!("1 ana ben {}", MOST_CENTS + 1);
    for wrong in
        ["", "1 ana ben", "1 ana ben 0", "1 ana ben -5", "1 ana ben 5 6", "1  ana ben 5", &too_much]
    {
        assert_eq!(Transfer::read(wrong), Err(Refusal::NotATransfer), "{wrong}");
    }
}

/// `zoé` was told that a transfer is a number, two accounts and an amount.
#[test]
fn breaking_a_name_that_cannot_be_is_named() {
    let (_stage, mut ledger) = ledger();
    for name in ["zo\u{e9}", "a\u{200b}na", "zoe x", ""] {
        let refusal = Refusal::NotAName(name.to_owned());
        assert_eq!(ledger.open_account("north", name, 5), Err(refusal.clone()));
        assert_eq!(ledger.open_account(name, "zoe", 5), Err(refusal));
    }
    let refusal = Transfer::read("1 ana zo\u{e9} 100").unwrap_err();
    assert_eq!(refusal, Refusal::NotAName("zo\u{e9}".to_owned()));
    let words = "\"zo\u{e9}\": a name has letters from a to z, digits, - _ and .";
    assert!(refusal.to_string().starts_with(words), "{refusal}");
}

#[test]
fn breaking_a_number_that_was_used_for_something_else() {
    let (_stage, mut ledger) = ledger();
    pay(&mut ledger, "north", "7 ana chloe 100").unwrap();
    for other in ["7 ana chloe 101", "7 ana ben 100", "7 ben chloe 100"] {
        assert_eq!(pay(&mut ledger, "north", other), Err(Refusal::NumberIsUsed("7".to_owned())));
    }
    // The other branch counts for itself.
    assert_eq!(pay(&mut ledger, "south", "7 chloe ana 100"), Ok(1_000));
}

#[test]
fn breaking_a_credit_that_cannot_be_done_debits_nobody() {
    const MOST_IN_AN_ACCOUNT: u64 = 2_100_000_000_000_000;
    let (_stage, mut ledger) = ledger();
    ledger.open_account("south", "vault", MOST_IN_AN_ACCOUNT).unwrap();
    assert_eq!(pay(&mut ledger, "north", "1 ana vault 1"), Err(Refusal::TooMuchMoney));
    assert_eq!(ledger.balance("north", "ana"), Ok(100_000));
}

#[test]
fn breaking_somebody_on_the_way() {
    let bank = Bank::open().unwrap();
    let north = bank.office.friend("north").unwrap();
    let pay = |address| bank.pay(address, &north, "1 ana chloe 100");
    let (paid, _) = bank.office.attacked(attacker::Attack::Change, pay).unwrap();
    assert!(paid.is_err(), "{paid:?}");
    let (paid, _) = bank.office.attacked(bank.office.in_the_middle(), pay).unwrap();
    assert!(paid.unwrap_err().contains("another key answers"));
    assert_eq!(bank.balance(&north, "ana"), Ok(100_000));
}

#[test]
fn neutral_asked_again_after_a_start_the_answer_is_the_same() {
    let (stage, mut ledger) = ledger();
    assert_eq!(pay(&mut ledger, "north", "7 ana chloe 100"), Ok(99_900));
    assert_eq!(pay(&mut ledger, "north", "8 ana chloe 100"), Ok(99_800));
    drop(ledger);
    let mut ledger = Ledger::open(&stage.at("ledger")).unwrap();
    // What was left then, and not what is left now.
    assert_eq!(pay(&mut ledger, "north", "7 ana chloe 100"), Ok(99_900));
    assert_eq!(ledger.balance("north", "ana"), Ok(99_800));
    assert_eq!(ledger.total(), Ok(WHOLE));
}

#[test]
fn inverse_a_transfer_and_its_return_leave_everything_as_it_was() {
    let (_stage, mut ledger) = ledger();
    pay(&mut ledger, "north", "1 ana chloe 40000").unwrap();
    assert_eq!(pay(&mut ledger, "south", "1 chloe ana 40000"), Ok(1_000));
    assert_eq!(ledger.balance("north", "ana"), Ok(100_000));
    let transfer = Transfer::read("1 ana chloe 40000").unwrap();
    assert_eq!(transfer.text(), "1 ana chloe 40000");
}

#[test]
fn derived_two_branches_at_once_never_make_money() {
    let bank = Bank::open().unwrap();
    let (north, south) =
        (bank.office.friend("north").unwrap(), bank.office.friend("south").unwrap());
    let here = bank.office.address;
    std::thread::scope(|scope| {
        for (branch, from, to) in [(&north, "ana", "chloe"), (&south, "chloe", "ana")] {
            let bank = &bank;
            scope.spawn(move || {
                for number in 0..12 {
                    bank.pay(here, branch, &format!("{number} {from} {to} 90000")).ok();
                }
            });
        }
    });
    let mut ledger = bank.ledger.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(ledger.total(), Ok(Total { accounts: 3, cents: 300_000 }));
}

#[test]
fn derived_a_copy_of_the_folder_at_any_step_is_whole() {
    let (stage, mut ledger) = ledger();
    // What a power cut leaves: the files as they are after a step, without the program having closed them.
    for number in 0..8 {
        pay(&mut ledger, "north", &format!("{number} ana chloe 100")).unwrap();
        let copy = stage.at(&format!("copy-{number}"));
        fs::create_dir(&copy).unwrap();
        for file in fs::read_dir(stage.at("ledger")).unwrap() {
            let file = file.unwrap();
            fs::copy(file.path(), copy.join(file.file_name())).unwrap();
        }
        let mut copied = Ledger::open(&copy).unwrap();
        assert_eq!(copied.total(), Ok(WHOLE));
        assert_eq!(copied.balance("north", "ana"), Ok(100_000 - 100 * (number + 1)));
    }
}

#[test]
fn derived_the_demonstration_says_what_the_page_shows() {
    let said = play().unwrap().join("\n");
    let page = include_str!("../README.md").replace("\r\n", "\n");
    assert!(page.contains(&said), "{said}");
}
