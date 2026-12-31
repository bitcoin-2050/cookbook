use demonstration::{offer, play, world};
use stage::Stage;
use world::{MOST_GOLD, Refusal};

use super::*;

const NOW: u64 = 1_000;

fn a_world() -> (Stage, World) {
    let stage = Stage::new("trade-items-test").unwrap();
    let world = world(&stage).unwrap();
    (stage, world)
}

/// The gold and the items of a player, as `620 gold, shield 9`.
fn bag(world: &mut World, player: &str) -> String {
    bag_in_words(player, &world.bags().unwrap()[player]).split_once(": ").unwrap().1.to_owned()
}

fn everything(world: &mut World) -> (u64, usize) {
    let bags = world.bags().unwrap();
    (bags.values().map(|bag| bag.gold).sum(), bags.values().map(|bag| bag.items.len()).sum())
}

#[test]
fn passing_a_sword_for_a_shield_and_gold() {
    let (_stage, mut world) = a_world();
    let sword = offer(["ada", "bela"], 1, "7:0", "9:500", NOW);
    assert_eq!(world.offer(&sword, NOW), Ok(Outcome::Done));
    assert_eq!(world.accept("bela", "ada", 1, NOW), Ok(Outcome::Done));
    assert_eq!(bag(&mut world, "ada"), "620 gold, shield 9");
    assert_eq!(bag(&mut world, "bela"), "300 gold, sword 7");
}

#[test]
fn passing_the_commands_of_the_page() {
    let stage = Stage::new("trade-items-commands").unwrap();
    let folder = stage.at("world").display().to_string();
    let say = |words: &[&str]| {
        let words = [&words[..1], &[folder.as_str()], &words[1..]].concat();
        let words: Vec<OsString> = words.iter().map(OsString::from).collect();
        run(&words).map_err(|error| error.to_string())
    };
    say(&["new-player", "ada", "120"]).unwrap();
    say(&["new-player", "bela", "800"]).unwrap();
    assert_eq!(say(&["new-item", "7", "sword", "ada"]).unwrap(), "ada has sword 7");
    assert_eq!(say(&["new-item", "7", "sword", "bela"]).unwrap_err(), "item 7 is there already");
    assert_eq!(say(&["new-item", "8", "sword", "zoe"]).unwrap_err(), "nobody is called zoe");
    assert_eq!(
        say(&["offer", "ada", "1", "bela", "7:0", ":500"]).unwrap(),
        "offer 1 waits for bela"
    );
    assert_eq!(say(&["accept", "bela", "ada", "1"]).unwrap(), "done");
    assert_eq!(say(&["accept", "bela", "ada", "1"]).unwrap(), "done already, nothing moved again");
    assert_eq!(say(&["bags"]).unwrap(), "ada: 620 gold\nbela: 300 gold, sword 7");
    assert_eq!(say(&["take-back", "15"]).unwrap(), "1 exchange taken back, the last one first");
    assert_eq!(say(&["bags"]).unwrap(), "ada: 120 gold, sword 7\nbela: 800 gold");
    assert!(
        say(&["offer", "ada", "2", "bela", "7", ":500"])
            .unwrap_err()
            .starts_with("7: goods are written")
    );
    assert_eq!(say(&["steal", "ada"]).unwrap_err(), USAGE);
}

#[test]
fn breaking_a_world_whose_name_has_a_wrong_letter_is_not_an_empty_one() {
    let stage = Stage::new("trade-items-wrong-name").unwrap();
    let absent = stage.at("wrold");
    let folder = absent.display().to_string();
    let offer = ["offer", &folder, "ada", "1", "bela", "7:0", ":500"];
    let others: [&[&str]; 4] = [
        &["bags", &folder],
        &["accept", &folder, "bela", "ada", "1"],
        &["take-back", &folder, "15"],
        &["new-item", &folder, "7", "sword", "ada"],
    ];
    for words in others.into_iter().chain([&offer[..]]) {
        let words: Vec<OsString> = words.iter().map(OsString::from).collect();
        let said = run(&words).unwrap_err().to_string();
        assert_eq!(said, format!("{folder}: nothing is kept here: is this the right folder?"));
    }
    assert!(!absent.exists());
}

#[test]
fn breaking_what_nobody_has() {
    let (_stage, mut world) = a_world();
    let mut refused = |gives, wants| {
        let number = 100 + everything(&mut world).0 + rand_number();
        world.offer(&offer(["ada", "bela"], number, gives, wants, NOW), NOW)?;
        world.accept("bela", "ada", number, NOW)
    };
    let theirs = |item, player: &str| Err(Refusal::NotTheirs { item, player: player.to_owned() });
    assert_eq!(refused("9:0", ":1"), theirs(9, "ada"));
    assert_eq!(refused("7:0", "12:0"), theirs(12, "bela"));
    assert_eq!(refused("99:0", ":1"), theirs(99, "ada"));
    assert_eq!(refused(":121", "9:0"), Err(Refusal::NotEnoughGold("ada".to_owned())));
    assert_eq!(refused("7:0", ":801"), Err(Refusal::NotEnoughGold("bela".to_owned())));
    assert_eq!(refused("7,7:0", ":1"), Err(Refusal::ItemTwice));
    assert_eq!(refused("7:0", "7:0"), Err(Refusal::ItemTwice));
    assert_eq!(
        refused(&format!(":{}", MOST_GOLD + 1), ""),
        Err(Refusal::NotEnoughGold("ada".to_owned()))
    );
    assert_eq!(everything(&mut world), (1_220, 3));
}

/// Another number for each offer.
fn rand_number() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[test]
fn breaking_the_same_sword_for_two_players() {
    let (_stage, mut world) = a_world();
    world.offer(&offer(["ada", "bela"], 1, "7:0", ":500", NOW), NOW).unwrap();
    world.offer(&offer(["ada", "chloe"], 2, "7:0", ":300", NOW), NOW).unwrap();
    assert_eq!(world.accept("chloe", "ada", 2, NOW), Ok(Outcome::Done));
    let gone = Refusal::NotTheirs { item: 7, player: "ada".to_owned() };
    assert_eq!(world.accept("bela", "ada", 1, NOW), Err(gone));
    assert_eq!(bag(&mut world, "bela"), "800 gold, shield 9");
    assert_eq!(everything(&mut world), (1_220, 3));
}

#[test]
fn breaking_an_answer_that_is_not_the_one_expected() {
    let (_stage, mut world) = a_world();
    world.offer(&offer(["ada", "bela"], 1, "7:0", ":500", NOW), NOW).unwrap();
    assert_eq!(
        world.accept("chloe", "ada", 1, NOW),
        Err(Refusal::ForSomebodyElse("bela".to_owned()))
    );
    assert_eq!(world.accept("bela", "ada", 2, NOW), Err(Refusal::NoSuchOffer));
    assert_eq!(world.accept("bela", "ada", 1, NOW + 121), Err(Refusal::Over));
    let cheaper = offer(["ada", "bela"], 1, "7:0", ":5", NOW);
    assert_eq!(world.offer(&cheaper, NOW), Err(Refusal::NumberIsUsed(1)));
    assert_eq!(
        world.offer(&offer(["ada", "ada"], 3, "7:0", ":5", NOW), NOW),
        Err(Refusal::WithOneself)
    );
    assert_eq!(world.accept("bela", "ada", 1, NOW + 120), Ok(Outcome::Done));
}

#[test]
fn breaking_a_name_that_would_be_two_words() {
    let (_stage, mut world) = a_world();
    for name in ["", "ada bela", "ad\u{430}", "a:b", &"x".repeat(41)] {
        assert_eq!(world.new_player(name, 5), Err(Refusal::NotAName(name.to_owned())));
    }
    assert_eq!(world.new_player("ada", 5), Err(Refusal::IsThere("ada".to_owned())));
}

#[test]
fn neutral_the_same_request_again_moves_nothing() {
    let (stage, mut world) = a_world();
    let sword = offer(["ada", "bela"], 1, "7:0", "9:500", NOW);
    world.offer(&sword, NOW).unwrap();
    assert_eq!(world.offer(&sword, NOW), Ok(Outcome::DoneBefore));
    world.accept("bela", "ada", 1, NOW).unwrap();
    let after = world.bags().unwrap();
    drop(world);
    let mut world = World::open(&stage.at("world")).unwrap();
    // Even an hour later: the answer was lost, and Bela asks whether it was done.
    assert_eq!(world.accept("bela", "ada", 1, NOW + 3_600), Ok(Outcome::DoneBefore));
    assert_eq!(world.offer(&sword, NOW), Ok(Outcome::DoneBefore));
    assert_eq!(world.bags().unwrap(), after);
}

/// The answer was lost, and the game says the offer again some seconds later: it was refused, `1 was used for another offer`.
#[test]
fn breaking_an_offer_that_is_said_again_later_is_the_same_one() {
    let (_stage, mut world) = a_world();
    let at = |now| offer(["ada", "bela"], 1, "7:0", ":500", now);
    assert_eq!(world.offer(&at(NOW), NOW), Ok(Outcome::Done));
    assert_eq!(world.offer(&at(NOW + 60), NOW + 60), Ok(Outcome::DoneBefore));
    // The first hour counts: said again, an offer does not live for ever.
    assert_eq!(world.accept("bela", "ada", 1, NOW + 121), Err(Refusal::Over));
    assert_eq!(world.offer(&at(NOW + 121), NOW + 121), Err(Refusal::Over));
    let cheaper = offer(["ada", "bela"], 1, "7:0", ":5", NOW + 60);
    assert_eq!(world.offer(&cheaper, NOW + 60), Err(Refusal::NumberIsUsed(1)));
    world.accept("bela", "ada", 1, NOW + 100).unwrap();
    assert_eq!(world.offer(&at(NOW + 500), NOW + 500), Ok(Outcome::DoneBefore));
}

/// `0:500` was taken for item 0 and gold, and the buyer was told that item 0 is not with bela.
#[test]
fn breaking_item_zero_is_told_to_whoever_wrote_it() {
    let (_stage, mut world) = a_world();
    assert_eq!(Goods::read("0:500"), None);
    assert_eq!(Goods::read("7,0:500"), None);
    assert_eq!(Goods::read(":500"), Some(Goods { items: vec![], gold: 500 }));
    assert_eq!(world.new_item(0, "sword", "ada"), Err(Refusal::NotAnItem));
}

#[test]
fn inverse_what_is_taken_back_leaves_the_world_as_it_was() {
    let (_stage, mut world) = a_world();
    let mut worlds = vec![world.bags().unwrap()];
    let exchanges = [
        (["ada", "bela"], "7:20", "9:500"),
        (["bela", "chloe"], "7:0", "12:300"),
        (["chloe", "ada"], "7:0", "9:600"),
        (["ada", "bela"], "7:0", ":600"),
    ];
    for (number, (names, gives, wants)) in (0..).zip(exchanges) {
        world.offer(&offer(names, number, gives, wants, NOW + number), NOW).unwrap();
        assert_eq!(world.accept(names[1], names[0], number, NOW + number), Ok(Outcome::Done));
        worlds.push(world.bags().unwrap());
    }
    // The last two, then all of them.
    assert_eq!(world.take_back_since(NOW + 2), Ok(2));
    assert_eq!(world.bags().unwrap(), worlds[2]);
    assert_eq!(world.take_back_since(NOW + 2), Ok(0));
    assert_eq!(world.take_back_since(0), Ok(2));
    assert_eq!(world.bags().unwrap(), worlds[0]);
}

#[test]
fn inverse_goods_are_read_as_they_are_written() {
    let read = |text| Goods::read(text);
    assert_eq!(read("7,12:500"), Some(Goods { items: vec![7, 12], gold: 500 }));
    assert_eq!(read(":0"), Some(Goods::default()));
    for wrong in ["", "7", "7:", "7;5", ",:5", "7,:5", "7:-5", "x:5", "7:5:5"] {
        assert_eq!(read(wrong), None, "{wrong}");
    }
}

#[test]
fn derived_no_exchange_makes_or_loses_anything() {
    let (_stage, mut world) = a_world();
    let names = ["ada", "bela", "chloe"];
    let mut done = 0;
    for number in 0..200_u64 {
        let (from, to) =
            (names[number as usize % 3], names[(number as usize + 1 + number as usize % 2) % 3]);
        let item = [7, 9, 12][(number / 3) as usize % 3];
        let price = format!(":{}", number * 37 % 400);
        world.offer(&offer([from, to], number, &format!("{item}:0"), &price, NOW), NOW).unwrap();
        done += u64::from(world.accept(to, from, number, NOW).is_ok());
        assert_eq!(everything(&mut world), (1_220, 3));
    }
    assert!(done > 20, "{done}");
    assert_eq!(world.take_back_since(0), Ok(done));
    assert_eq!(bag(&mut world, "ada"), "120 gold, sword 7");
}

#[test]
fn derived_the_demonstration_says_what_the_page_shows() {
    let said = play().unwrap().join("\n");
    let page = include_str!("../README.md").replace("\r\n", "\n");
    assert!(page.contains(&said), "{said}");
}
