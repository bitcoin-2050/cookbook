//! Who owns what in a game. Each purse and each item is a thing that exists once, and an exchange moves all of them in one step: a server
//! that falls in the middle leaves no sword in two bags. Each exchange is kept beside, in the same step, so that the last ones can be taken back.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Display};
use std::path::Path;

use crate::things::{KeptOpen, Key, NotDone, NotOpened, Thing, Things, key_of};

const MOST_NAME_BYTES: usize = 40;
const MOST_ITEMS_AT_ONCE: usize = 50;
/// The gold of a whole world stays far below what a purse can hold.
pub const MOST_GOLD: u64 = 1_000_000_000_000;
/// What the text of each thing begins with.
const PURSE: &str = "purse";
const ITEM: &str = "item";
const OFFER: &str = "offer";
const EXCHANGE: &str = "exchange";
const LAST_EXCHANGE: &str = "last exchange";
/// What the folder keeps, as it is written there.
const KEPT: &str = "the items of a world";

/// What one side of an exchange gives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Goods {
    pub items: Vec<u64>,
    pub gold: u64,
}

impl Goods {
    /// `7,12:500` is the items 7 and 12 and 500 gold. `:500` is gold alone, `7:0` one item. `0:500` is nothing: the items begin at 1, and whoever
    /// writes it means gold alone.
    pub fn read(text: &str) -> Option<Self> {
        let (items, gold) = text.split_once(':')?;
        let number = |item: &str| item.parse().ok().filter(|item| *item > 0);
        let items = items.split(',').filter(|_| !items.is_empty()).map(number);
        Some(Self { items: items.collect::<Option<_>>()?, gold: gold.parse().ok()? })
    }

    fn text(&self) -> String {
        let items: Vec<String> = self.items.iter().map(u64::to_string).collect();
        format!("{}:{}", items.join(","), self.gold)
    }
}

/// Ada gives a sword to Bela, and wants a shield and gold for it. Nothing moves before Bela accepts these very words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub from: String,
    /// Chosen by the game of Ada, never twice the same: an offer that is sent again is one offer.
    pub number: u64,
    pub to: String,
    pub gives: Goods,
    pub wants: Goods,
    /// Nobody accepts it later than this: an order that somebody held back for an hour does nothing.
    pub until_seconds: u64,
}

impl Offer {
    fn text(&self) -> String {
        let Self { from, number, to, gives, wants, until_seconds } = self;
        format!("{from} {number} {to} {} {} {until_seconds}", gives.text(), wants.text())
    }

    fn read(text: &str) -> Option<Self> {
        let words: Vec<&str> = text.split(' ').collect();
        let [from, number, to, gives, wants, until] = words[..] else { return None };
        Some(Self {
            from: from.to_owned(),
            number: number.parse().ok()?,
            to: to.to_owned(),
            gives: Goods::read(gives)?,
            wants: Goods::read(wants)?,
            until_seconds: until.parse().ok()?,
        })
    }

    fn check(&self) -> Result<(), Refusal> {
        if self.from == self.to {
            return Err(Refusal::WithOneself);
        }
        let items: Vec<&u64> = self.gives.items.iter().chain(&self.wants.items).collect();
        let once: BTreeSet<&&u64> = items.iter().collect();
        if once.len() != items.len() || items.len() > MOST_ITEMS_AT_ONCE {
            return Err(Refusal::ItemTwice);
        }
        if self.gives.gold > MOST_GOLD || self.wants.gold > MOST_GOLD {
            return Err(Refusal::NotEnoughGold(self.from.clone()));
        }
        Ok(())
    }

    /// Whether they are the same but for the hour: an offer that is sent again was written later.
    fn is_again(&self, before: &Self) -> bool {
        *self == Self { until_seconds: self.until_seconds, ..before.clone() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// The same request came again, after a cut: nothing moved this time.
    DoneBefore,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotAName(String),
    /// Item 0.
    NotAnItem,
    IsThere(String),
    NoSuchPlayer(String),
    NoSuchOffer,
    /// The number was used for another offer.
    NumberIsUsed(u64),
    ForSomebodyElse(String),
    Over,
    WithOneself,
    ItemTwice,
    NotTheirs {
        item: u64,
        player: String,
    },
    NotEnoughGold(String),
    /// The disk: nothing is sure, ask again.
    Failed(String),
}

impl Display for Refusal {
    fn fmt(&self, text: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAName(name) => write!(text, "{name:?}: a name has letters, digits, - and _"),
            Self::NotAnItem => write!(text, "the items begin at 1"),
            Self::IsThere(what) => write!(text, "{what} is there already"),
            Self::NoSuchPlayer(name) => write!(text, "nobody is called {name}"),
            Self::NoSuchOffer => write!(text, "there is no such offer"),
            Self::NumberIsUsed(number) => write!(text, "{number} was used for another offer"),
            Self::ForSomebodyElse(name) => write!(text, "this offer is for {name}"),
            Self::Over => write!(text, "this offer is over"),
            Self::WithOneself => write!(text, "an exchange takes two players"),
            Self::ItemTwice => write!(text, "one item is there twice, or there are too many"),
            Self::NotTheirs { item, player } => write!(text, "item {item} is not with {player}"),
            Self::NotEnoughGold(name) => write!(text, "{name} does not have this gold"),
            Self::Failed(why) => write!(text, "nothing is sure, ask again: {why}"),
        }
    }
}

impl From<NotDone> for Refusal {
    fn from(why: NotDone) -> Self {
        Self::Failed(why.to_string())
    }
}

/// The gold and the items of a player, with their kinds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bag {
    pub gold: u64,
    pub items: BTreeMap<u64, String>,
}

pub struct World {
    things: KeptOpen,
}

fn key(sort: &str, name: impl Display) -> Key {
    key_of(format!("{sort} {name}").as_bytes())
}

fn thing(sort: &str, text: impl Display, number: u64) -> Thing {
    Thing { number, text: format!("{sort} {text}").into_bytes() }
}

/// The words of a thing after its sort.
fn words_of(thing: &Thing, sort: &str) -> Option<String> {
    let text = str::from_utf8(&thing.text).ok()?;
    text.strip_prefix(sort)?.strip_prefix(' ').map(str::to_owned)
}

impl World {
    /// The first time makes the folder.
    pub fn open(folder: &Path) -> Result<Self, NotOpened> {
        Ok(Self { things: KeptOpen::new(Things::open_or_make(folder, KEPT)?) })
    }

    /// The world must be there: a name with a wrong letter would open an empty one, where nobody has anything.
    pub fn open_existing(folder: &Path) -> Result<Self, NotOpened> {
        Ok(Self { things: KeptOpen::new(Things::open(folder, KEPT)?) })
    }

    /// Does one piece of work on the things. A refusal is no failure of the disk: the folder stays open.
    fn with<Answer>(
        &mut self,
        work: impl FnOnce(&mut Things) -> Result<Answer, Refusal>,
    ) -> Result<Answer, Refusal> {
        self.things.with(|things| Ok(work(things)))?
    }

    pub fn new_player(&mut self, name: &str, gold: u64) -> Result<(), Refusal> {
        check_name(name)?;
        if gold > MOST_GOLD {
            return Err(Refusal::NotEnoughGold(name.to_owned()));
        }
        self.make(key(PURSE, name), thing(PURSE, name, gold), name)
    }

    pub fn new_item(&mut self, item: u64, kind: &str, player: &str) -> Result<(), Refusal> {
        if item == 0 {
            return Err(Refusal::NotAnItem);
        }
        check_name(kind)?;
        self.with(|things| purse_of(things, player).map(drop))?;
        self.make(
            key(ITEM, item),
            thing(ITEM, format!("{player} {kind}"), item),
            &format!("item {item}"),
        )
    }

    fn make(&mut self, key: Key, thing: Thing, what: &str) -> Result<(), Refusal> {
        self.with(|things| match things.change(&[], vec![(key, thing)]) {
            Err(NotDone::AlreadyThere(_)) => Err(Refusal::IsThere(what.to_owned())),
            made => Ok(made.map(drop)?),
        })
    }

    /// Keeps an offer. Nothing is promised: the items may leave before it is accepted, and then nothing moves. The same one again keeps its first hour:
    /// with the new one, whoever held an answer back would only have to say the offer again.
    pub fn offer(&mut self, offer: &Offer, now_seconds: u64) -> Result<Outcome, Refusal> {
        offer.check()?;
        let (key, new) = (offer_key(&offer.from, offer.number), thing(OFFER, offer.text(), 0));
        self.with(|things| {
            for player in [&offer.from, &offer.to] {
                purse_of(things, player)?;
            }
            let Some(kept) = things.get(&key)? else {
                return Ok(things.change(&[], vec![(key, new)]).map(|_| Outcome::Done)?);
            };
            let before = words_of(&kept, OFFER).and_then(|text| Offer::read(&text));
            let before = before.filter(|before| offer.is_again(before));
            let before = before.ok_or(Refusal::NumberIsUsed(offer.number))?;
            let was_accepted = kept.number != 0;
            if !was_accepted && now_seconds > before.until_seconds {
                return Err(Refusal::Over);
            }
            Ok(Outcome::DoneBefore)
        })
    }

    /// Bela says yes: everything changes hands in one step, on the disk before this comes back, or nothing does.
    pub fn accept(
        &mut self,
        player: &str,
        from: &str,
        number: u64,
        now_seconds: u64,
    ) -> Result<Outcome, Refusal> {
        self.with(|things| {
            let key = offer_key(from, number);
            let kept = things.get(&key)?.ok_or(Refusal::NoSuchOffer)?;
            let offer = words_of(&kept, OFFER).and_then(|text| Offer::read(&text));
            let offer = offer.ok_or(Refusal::NoSuchOffer)?;
            if offer.to != player {
                return Err(Refusal::ForSomebodyElse(offer.to));
            }
            // An offer that was accepted says so: accepted twice, it moves things once.
            if kept.number != 0 {
                return Ok(Outcome::DoneBefore);
            }
            if now_seconds > offer.until_seconds {
                return Err(Refusal::Over);
            }
            let place = things.get(&last_exchange())?.map_or(0, |last| last.number) + 1;
            let mut step = Step::default();
            step.swap(things, &offer)?;
            step.replace(things, key, thing(OFFER, offer.text(), place))?;
            step.replace(things, last_exchange(), thing(LAST_EXCHANGE, "", place))?;
            step.put.push((exchange_key(place), thing(EXCHANGE, offer.text(), now_seconds)));
            things.change(&step.taken, step.put)?;
            Ok(Outcome::Done)
        })
    }

    /// After a cheat: takes back every exchange made since then, the last one first, each in a step of its own. Gives how many.
    pub fn take_back_since(&mut self, seconds: u64) -> Result<u64, Refusal> {
        let mut count = 0;
        while self.with(|things| take_back_the_last(things, seconds))? {
            count += 1;
        }
        Ok(count)
    }

    /// Every bag of the world, by the name of its player.
    pub fn bags(&mut self) -> Result<BTreeMap<String, Bag>, Refusal> {
        let mut bags: BTreeMap<String, Bag> = BTreeMap::new();
        let see = |_: &Key, thing: Thing| {
            if let Some(player) = words_of(&thing, PURSE) {
                bags.entry(player).or_default().gold = thing.number;
            } else if let Some((player, kind)) =
                words_of(&thing, ITEM).and_then(|words| split_in_two(&words))
            {
                bags.entry(player).or_default().items.insert(thing.number, kind);
            }
        };
        self.things.with(|things| things.now()?.each(see))?;
        Ok(bags)
    }
}

fn split_in_two(words: &str) -> Option<(String, String)> {
    let (first, second) = words.split_once(' ')?;
    Some((first.to_owned(), second.to_owned()))
}

fn check_name(name: &str) -> Result<(), Refusal> {
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "-_".contains(letter);
    let is_a_name = (1..=MOST_NAME_BYTES).contains(&name.len()) && name.chars().all(is_plain);
    if is_a_name { Ok(()) } else { Err(Refusal::NotAName(name.to_owned())) }
}

fn offer_key(from: &str, number: u64) -> Key {
    key(OFFER, format!("{from} {number}"))
}

fn exchange_key(place: u64) -> Key {
    key(EXCHANGE, place)
}

fn last_exchange() -> Key {
    key(LAST_EXCHANGE, "")
}

fn purse_of(things: &Things, player: &str) -> Result<Thing, Refusal> {
    things.get(&key(PURSE, player))?.ok_or_else(|| Refusal::NoSuchPlayer(player.to_owned()))
}

/// What leaves the folder and what comes in, done together.
#[derive(Default)]
struct Step {
    taken: Vec<Key>,
    put: Vec<(Key, Thing)>,
}

impl Step {
    /// The items and the gold of both sides change hands.
    fn swap(&mut self, things: &Things, offer: &Offer) -> Result<(), Refusal> {
        let Offer { from, to, gives, wants, .. } = offer;
        self.hand_over(things, &gives.items, from, to)?;
        self.hand_over(things, &wants.items, to, from)?;
        for (player, paid, received) in
            [(from, gives.gold, wants.gold), (to, wants.gold, gives.gold)]
        {
            let purse = purse_of(things, player)?;
            let left = purse.number.checked_sub(paid);
            let left = left.ok_or_else(|| Refusal::NotEnoughGold(player.clone()))?;
            self.taken.push(key(PURSE, player));
            self.put.push((key(PURSE, player), Thing { number: left + received, ..purse }));
        }
        Ok(())
    }

    fn hand_over(
        &mut self,
        things: &Things,
        items: &[u64],
        from: &str,
        to: &str,
    ) -> Result<(), Refusal> {
        for item in items {
            let not_theirs = || Refusal::NotTheirs { item: *item, player: from.to_owned() };
            let kept = things.get(&key(ITEM, item))?.ok_or_else(not_theirs)?;
            let words = words_of(&kept, ITEM).and_then(|words| split_in_two(&words));
            let (_, kind) = words.filter(|(owner, _)| owner == from).ok_or_else(not_theirs)?;
            self.taken.push(key(ITEM, item));
            self.put.push((key(ITEM, item), thing(ITEM, format!("{to} {kind}"), *item)));
        }
        Ok(())
    }

    /// Puts a thing in the place of the one that has this key, if there is one.
    fn replace(&mut self, things: &Things, key: Key, new: Thing) -> Result<(), Refusal> {
        self.taken.extend(things.get(&key)?.map(|_| key));
        self.put.push((key, new));
        Ok(())
    }
}

/// Undoes the last exchange if it was made at this time or later, and says whether it did.
fn take_back_the_last(things: &mut Things, since_seconds: u64) -> Result<bool, Refusal> {
    let Some(last) = things.get(&last_exchange())?.filter(|last| last.number > 0) else {
        return Ok(false);
    };
    let place = exchange_key(last.number);
    let exchange = things.get(&place)?.ok_or(Refusal::NoSuchOffer)?;
    if exchange.number < since_seconds {
        return Ok(false);
    }
    let offer = words_of(&exchange, EXCHANGE).and_then(|text| Offer::read(&text));
    let offer = offer.ok_or(Refusal::NoSuchOffer)?;
    let back = Offer { gives: offer.wants.clone(), wants: offer.gives.clone(), ..offer };
    let mut step = Step::default();
    // The other way round: whatever Bela received from Ada returns to her.
    step.swap(things, &back)?;
    step.taken.push(place);
    step.replace(things, last_exchange(), thing(LAST_EXCHANGE, "", last.number - 1))?;
    things.change(&step.taken, step.put)?;
    Ok(true)
}
