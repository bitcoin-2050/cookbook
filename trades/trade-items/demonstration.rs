//! Ada has a sword, Bela a shield and gold. They exchange, the line is cut, and everybody would like two swords for one.

use crate::stage::Stage;
use crate::world::{Goods, Offer, Outcome, Refusal, World};
use crate::{bag_in_words, told};

/// Seconds of a clock that this demonstration sets.
const NOON: u64 = 43_200;

pub fn world(stage: &Stage) -> Result<World, String> {
    let mut world = World::open(&stage.at("world")).map_err(|error| error.to_string())?;
    let mut fill = || -> Result<(), Refusal> {
        for (player, gold) in [("ada", 120), ("bela", 800), ("chloe", 300)] {
            world.new_player(player, gold)?;
        }
        world.new_item(7, "sword", "ada")?;
        world.new_item(9, "shield", "bela")?;
        world.new_item(12, "potion", "chloe")
    };
    fill().map_err(|why| why.to_string())?;
    Ok(world)
}

/// `ada 1 bela`, what is given and what is wanted, good for two minutes.
pub fn offer(names: [&str; 2], number: u64, gives: &str, wants: &str, now: u64) -> Offer {
    let goods = |text: &str| Goods::read(text).unwrap_or_default();
    let [from, to] = names.map(str::to_owned);
    Offer { from, number, to, gives: goods(gives), wants: goods(wants), until_seconds: now + 120 }
}

fn everything(world: &mut World) -> Result<String, String> {
    let bags = world.bags().map_err(|why| why.to_string())?;
    let gold: u64 = bags.values().map(|bag| bag.gold).sum();
    let items: usize = bags.values().map(|bag| bag.items.len()).sum();
    let lines: Vec<String> = bags.iter().map(|(player, bag)| bag_in_words(player, bag)).collect();
    Ok(format!("{}\n    in the whole world: {gold} gold, {items} items", lines.join("\n    ")))
}

pub fn play() -> Result<Vec<String>, String> {
    let stage = Stage::new("trade-items")?;
    let mut world = world(&stage)?;
    let mut said = vec![format!("before\n    {}", everything(&mut world)?)];
    let mut answers = Vec::new();
    let mut show = |what: &str, outcome: Result<Outcome, Refusal>| {
        answers.push(format!("{what:<54}{}", outcome.map_or_else(|why| why.to_string(), told)));
    };
    let sword = offer(["ada", "bela"], 1, "7:0", "9:500", NOON);
    show("ada offers sword 7 for shield 9 and 500 gold:", world.offer(&sword, NOON));
    show("chloe accepts in the place of bela:", world.accept("chloe", "ada", 1, NOON));
    show("bela accepts:", world.accept("bela", "ada", 1, NOON + 5));
    drop(world);
    let mut world = World::open(&stage.at("world")).map_err(|error| error.to_string())?;
    show(
        "the server falls and starts, bela accepts again:",
        world.accept("bela", "ada", 1, NOON + 60),
    );
    let again = offer(["ada", "chloe"], 2, "7:0", "12:300", NOON);
    show("ada offers the same sword to chloe:", world.offer(&again, NOON));
    show("chloe accepts:", world.accept("chloe", "ada", 2, NOON + 60));
    let three = offer(["ada", "chloe"], 3, "9,9,9:0", "12:300", NOON);
    show("ada puts shield 9 three times in one offer:", world.offer(&three, NOON));
    let late = offer(["bela", "chloe"], 1, "7:0", ":300", NOON);
    show("bela offers the sword to chloe for 300 gold:", world.offer(&late, NOON));
    show(
        "her answer is held back, and comes an hour later:",
        world.accept("chloe", "bela", 1, NOON + 3_600),
    );
    said.extend(answers);
    said.push(format!("after\n    {}", everything(&mut world)?));

    let taken = world.take_back_since(NOON).map_err(|why| why.to_string())?;
    said.push(format!(
        "a cheat is found: {taken} exchange taken back\n    {}",
        everything(&mut world)?
    ));
    Ok(said)
}
