use bitcoin2050_primitives::{BlockHash, Hash256};

use super::hidden_draw::{Announcement, HiddenDraw, Secret};
use super::stage::Stage;

const PLAN: &str = "what is done with the numbers\n";

fn block(byte: u8) -> BlockHash {
    BlockHash::from_hash(Hash256::from_bytes([byte; 32]))
}

/// A secret that is always the same: the draws of these tests are too.
fn secret(byte: &str) -> Secret {
    let stage = Stage::new("hidden-draw").unwrap();
    Secret::read(&stage.put_secret("secret", byte.repeat(32)).unwrap()).unwrap()
}

fn draw() -> HiddenDraw {
    let secret = secret("07");
    HiddenDraw::open(&Announcement::new("regtest", 110, PLAN, &secret), &secret, &block(1))
}

fn first_numbers(draw: &HiddenDraw, purpose: &str) -> Vec<u32> {
    let mut numbers = draw.numbers(purpose);
    (0..20).map(|_| numbers.below(1_000)).collect()
}

#[test]
fn passing_whoever_has_the_secret_and_the_block_finds_the_same_numbers() {
    assert_eq!(first_numbers(&draw(), "north"), first_numbers(&draw(), "north"));
    let secret = secret("07");
    let announcement = Announcement::new("regtest", 110, PLAN, &secret);
    assert_eq!(announcement.check(&announcement.fingerprint()), Ok(()));
}

/// The network counts too: anybody makes blocks of a network for tests, as many as they want.
#[test]
fn breaking_whatever_changes_after_the_announcement_is_refused() {
    let (own, other) = (secret("07"), secret("08"));
    let announced = Announcement::new("mainnet", 110, PLAN, &own).fingerprint();
    for changed in [
        Announcement::new("regtest", 110, PLAN, &own),
        Announcement::new("mainnet", 111, PLAN, &own),
        Announcement::new("mainnet", 110, "something else\n", &own),
        Announcement::new("mainnet", 110, PLAN, &other),
    ] {
        let expected = format!(
            "this is not what was announced. Now it is `{changed}`, whose fingerprint is {}",
            changed.fingerprint()
        );
        assert_eq!(changed.check(&announced), Err(expected));
    }
}

#[test]
fn breaking_a_file_that_is_no_secret_is_named() {
    let stage = Stage::new("hidden-draw").unwrap();
    for text in ["", "07", "not a secret", &"07".repeat(33)] {
        let file = stage.put("secret", text).unwrap();
        let expected = format!("{}: this is not a secret", file.display());
        assert_eq!(Secret::read(&file).err(), Some(expected), "{text}");
    }
}

#[test]
fn breaking_a_secret_is_never_written_over_another_one() {
    let stage = Stage::new("hidden-draw").unwrap();
    let file = stage.at("secret");
    Secret::make(&file).unwrap();
    let before = std::fs::read(&file).unwrap();
    let expected = format!("{}: there is something of this name already", file.display());
    assert_eq!(Secret::make(&file).err(), Some(expected));
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

#[test]
fn neutral_a_fingerprint_may_be_typed_in_capitals() {
    let announcement = Announcement::new("regtest", 110, PLAN, &secret("07"));
    assert_eq!(announcement.check(&announcement.fingerprint().to_uppercase()), Ok(()));
}

#[test]
fn inverse_a_secret_is_read_as_it_was_made() {
    let stage = Stage::new("hidden-draw").unwrap();
    let made = Secret::make(&stage.at("secret")).unwrap();
    let read = Secret::read(&stage.at("secret")).unwrap();
    let [made, read] = [made, read].map(|one| Announcement::new("regtest", 110, PLAN, &one));
    assert_eq!(made, read);
}

/// Each of them alone changes everything: whoever lacks one of them has nothing.
#[test]
fn derived_the_numbers_need_the_secret_the_block_and_the_use() {
    let (own, other) = (secret("07"), secret("08"));
    let of = |secret: &Secret, block_byte| {
        let announcement = Announcement::new("regtest", 110, PLAN, secret);
        HiddenDraw::open(&announcement, secret, &block(block_byte))
    };
    let numbers = first_numbers(&of(&own, 1), "north");
    assert_ne!(numbers, first_numbers(&of(&other, 1), "north"));
    assert_ne!(numbers, first_numbers(&of(&own, 2), "north"));
    assert_ne!(numbers, first_numbers(&of(&own, 1), "south"));
}

/// A way of drawing that changes would make all the draws of before false.
#[test]
fn derived_the_numbers_are_the_same_on_every_computer() {
    assert_eq!(first_numbers(&draw(), "north")[..6], [428, 903, 936, 257, 963, 480]);
}

#[test]
fn derived_each_number_and_each_order_come_as_often_as_the_others() {
    const TRIES: usize = 60_000;
    let mut numbers = draw().numbers("fair");
    let mut orders = std::collections::BTreeMap::new();
    for _ in 0..TRIES {
        let mut things = [1, 2, 3];
        numbers.shuffle(&mut things);
        *orders.entry(things).or_insert(0_usize) += 1;
    }
    assert_eq!(orders.len(), 6);
    let expected = TRIES / 6;
    assert!(orders.values().all(|count| count.abs_diff(expected) < expected / 20), "{orders:?}");
}

/// Two thirds of the numbers of 32 bits: without a second draw, the small half would come twice as often as the other.
#[test]
fn derived_a_large_limit_favours_no_number() {
    const LIMIT: u32 = u32::MAX / 3 * 2;
    let mut numbers = draw().numbers("large");
    let small = (0..30_000).filter(|_| numbers.below(LIMIT) < LIMIT / 2).count();
    assert!(small.abs_diff(15_000) < 600, "{small}");
    assert_eq!(numbers.below(1), 0);
}
