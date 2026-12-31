use super::invitations::Refusal;
use super::test_folder::{TestFolder, lose_the_last_steps, see_each_damage};
use super::things::{Thing, key_of};
use super::*;

const NOW: u64 = 1_800_000_000;
const TOMORROW: u64 = NOW + SECONDS_PER_DAY;

fn opened(folder: &TestFolder) -> Invitations {
    Invitations::open_or_make(&folder.0).unwrap()
}

#[test]
fn passing_an_invitation_works_once() {
    let folder = TestFolder::new("passing");
    let code = opened(&folder).invite("ana@example.org", TOMORROW).unwrap();
    assert_eq!(opened(&folder).accept(&code, NOW), Ok("ana@example.org".to_owned()));
    assert_eq!(opened(&folder).accept(&code, NOW), Err(Refusal::UsedOrUnknown));
}

#[test]
fn breaking_an_invitation_that_ended_is_refused() {
    let folder = TestFolder::new("ended");
    let mut invitations = opened(&folder);
    let code = invitations.invite("ana", TOMORROW).unwrap();
    assert_eq!(invitations.accept(&code, TOMORROW), Err(Refusal::Ended { seconds_ago: 0 }));
    assert_eq!(invitations.look(&code, TOMORROW + 60), Err(Refusal::Ended { seconds_ago: 60 }));
    assert_eq!(invitations.accept(&code, TOMORROW - 1), Ok("ana".to_owned()));
}

#[test]
fn breaking_what_the_folder_cannot_hold_is_refused() {
    let folder = TestFolder::new("large");
    let mut invitations = opened(&folder);
    assert_eq!(invitations.invite(&"a".repeat(10_000), NOW), Err(Refusal::TooLarge));
    assert_eq!(invitations.invite("ana", u64::MAX), Err(Refusal::TooLarge));
    assert_eq!(invitations.things.count(), 0);
    for days in ["-1", "0", "3651", "", "a week"] {
        let expected = format!("{days}: give a number of days, from 1 to 3650");
        assert_eq!(days_of(days), Err(expected));
    }
}

/// Nobody would know whose code it is.
#[test]
fn breaking_an_invitation_for_nobody_is_not_made() {
    let folder = TestFolder::new("nobody");
    let mut invitations = opened(&folder);
    for guest in ["", " ", "\t\n"] {
        assert_eq!(invitations.invite(guest, TOMORROW), Err(Refusal::NoName));
    }
    assert_eq!(invitations.things.count(), 0);
}

/// Half of a code is no code that somebody else has used.
#[test]
fn breaking_what_is_no_code_is_told_apart_from_a_code_that_was_used() {
    let folder = TestFolder::new("no-code");
    let mut invitations = opened(&folder);
    let code = invitations.invite("ana", TOMORROW).unwrap();
    for typed in ["", "hello", &code[1..], &code.replace(&code[..1], "g"), &format!("{code}00")] {
        assert_eq!(invitations.accept(typed, NOW), Err(Refusal::NotACode), "{typed}");
    }
    invitations.accept(&code, NOW).unwrap();
    assert_eq!(invitations.accept(&code, NOW), Err(Refusal::UsedOrUnknown));
}

/// As it comes out of a message: with spaces, on two lines, in capitals.
#[test]
fn inverse_a_code_copied_out_of_a_message_is_the_same() {
    let folder = TestFolder::new("copied");
    let mut invitations = opened(&folder);
    let code = invitations.invite("ana", TOMORROW).unwrap();
    let (start, end) = code.split_at(20);
    for copied in [format!(" {code}\r\n"), format!("{start}\n{end}"), code.to_uppercase()] {
        assert_eq!(invitations.look(&copied, NOW), Ok("ana".to_owned()), "{copied:?}");
    }
    assert_eq!(invitations.accept(&format!("{code} "), NOW), Ok("ana".to_owned()));
}

#[test]
fn breaking_a_damaged_folder_says_what_to_do() {
    let folder = TestFolder::new("damaged");
    let mut invitations = opened(&folder);
    for _ in 0..100 {
        invitations.invite("ana", TOMORROW).unwrap();
    }
    drop(invitations);
    lose_the_last_steps(&folder.0);
    let error = Invitations::open_or_make(&folder.0).err().unwrap();
    assert!(what_to_do("guests", &error).contains("`invitations guests go-back`"), "{error:?}");
    let left = Things::open_before_the_damage(&folder.0, KEPT).unwrap().count();
    assert_eq!(opened(&folder).things.count(), left);
}

#[test]
fn breaking_each_file_that_is_damaged_is_told() {
    let folder = TestFolder::new("each-damage");
    let mut invitations = opened(&folder);
    for _ in 0..3 {
        invitations.invite("ana", TOMORROW).unwrap();
    }
    drop(invitations);
    see_each_damage(&folder.0, 3, &["Nothing was changed. Put back"], |copy| {
        let invitations = Invitations::open(copy).map_err(|error| what_to_do("guests", &error))?;
        Ok(invitations.things.count().try_into().unwrap())
    });
}

#[test]
fn neutral_a_look_leaves_it_as_it_is() {
    let folder = TestFolder::new("look");
    let mut invitations = opened(&folder);
    let code = invitations.invite("ana", TOMORROW).unwrap();
    for _ in 0..3 {
        assert_eq!(invitations.look(&code, NOW), Ok("ana".to_owned()));
    }
    assert_eq!(invitations.accept(&code, NOW), Ok("ana".to_owned()));
}

#[test]
fn inverse_the_ended_go_and_the_others_stay() {
    let folder = TestFolder::new("clean");
    let mut invitations = opened(&folder);
    let kept = invitations.invite("jean", TOMORROW).unwrap();
    for _ in 0..25 {
        invitations.invite("ana", NOW).unwrap();
    }
    assert_eq!(invitations.throw_ended_away(NOW - 1), Ok(0));
    assert_eq!(invitations.throw_ended_away(NOW), Ok(25));
    assert_eq!(invitations.things.count(), 1);
    assert_eq!(invitations.accept(&kept, NOW), Ok("jean".to_owned()));
}

/// The name is in the folder, the code is not.
#[test]
fn derived_who_copies_the_folder_has_no_code() {
    let folder = TestFolder::new("secret");
    let mut invitations = opened(&folder);
    let code = invitations.invite("ana", TOMORROW).unwrap();
    assert_ne!(invitations.invite("ana", TOMORROW).unwrap(), code);
    let bytes = bitcoin2050_primitives::hex::decode(&code).unwrap();
    let moment = invitations.things.now().unwrap();
    moment.each(|key, _| assert!(!key.txid.starts_with(&bytes))).unwrap();
}

/// It is what the guest reads: after a week, it was "this code ended 604800 seconds ago".
#[test]
fn derived_a_guest_reads_since_when_in_words() {
    for (seconds_ago, words) in [
        (0, "0 seconds"),
        (1, "1 second"),
        (59, "59 seconds"),
        (60, "1 minute"),
        (3_599, "59 minutes"),
        (7_200, "2 hours"),
        (86_399, "23 hours"),
        (86_400, "1 day"),
        (604_800, "7 days"),
    ] {
        let said = Refusal::Ended { seconds_ago }.to_string();
        assert_eq!(said, format!("this code ended {words} ago"));
    }
}

const CARDS: &str = "gift cards";

/// Twenty cards of a shop, in the folder of `gift-cards`, one step each.
fn cards_of_a_shop(folder: &TestFolder) -> Things {
    let mut cards = Things::open_or_make(&folder.0, CARDS).unwrap();
    for number in 0..20 {
        let card = Thing { number: 5_000, text: Vec::new() };
        cards.change(&[], vec![(key_of(&[number]), card)]).unwrap();
    }
    cards
}

fn refused_as_cards() -> NotOpened {
    NotOpened::OtherThings { found: CARDS.to_owned(), wanted: KEPT }
}

/// One wrong word in the line of `cron`, and `clean` read the 5,000 cents of each card as an end in January 1970: all of them were thrown away.
#[test]
fn breaking_the_folder_of_another_program_is_refused_and_keeps_all() {
    let folder = TestFolder::new("cards");
    drop(cards_of_a_shop(&folder));
    assert_eq!(Invitations::open(&folder.0).err(), Some(refused_as_cards()));
    assert_eq!(Invitations::open_or_make(&folder.0).err(), Some(refused_as_cards()));
    assert_eq!(
        what_to_do("cards", &refused_as_cards()),
        "cards: this folder keeps gift cards, and not invitations. Nothing was changed: give the right one"
    );
    assert_eq!(Things::open(&folder.0, CARDS).unwrap().count(), 20);
}

/// To go back throws the steps away that cannot be read. The program of the cards may still have a better way out: a copy.
#[test]
fn breaking_the_damaged_folder_of_another_program_does_not_go_back() {
    let folder = TestFolder::new("damaged-cards");
    drop(cards_of_a_shop(&folder));
    lose_the_last_steps(&folder.0);
    let damage = Things::open(&folder.0, CARDS).err().unwrap();
    assert!(matches!(damage, NotOpened::Damaged { .. }), "{damage:?}");
    let refused = Things::open_before_the_damage(&folder.0, KEPT).err();
    assert_eq!(refused, Some(refused_as_cards()));
    assert_eq!(Things::open(&folder.0, CARDS).err(), Some(damage));
}

/// A folder that the crate made for something else has the hash of a block there, or nothing.
#[test]
fn derived_a_folder_that_does_not_say_what_it_keeps_is_refused() {
    let folder = TestFolder::new("unnamed");
    drop(Things::open_or_make(&folder.0, "").unwrap());
    let refused = Invitations::open(&folder.0).err().unwrap().to_string();
    let words = "this folder keeps something else, and not invitations. Nothing was changed: give the right one";
    assert_eq!(refused, words);
}
