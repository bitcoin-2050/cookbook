//! A satellite, three operators, one pass of its radio each day, and somebody who has an antenna too.

use crate::clock::seconds_of;
use crate::device::{Device, NotObeyed, where_it_is};
use crate::key_folder::{KeyFolder, PUBLIC_KEY};
use crate::keys::read_public_key;
use crate::order::{Order, Signed, Team, seal};
use crate::stage::Stage;
use crate::{PATIENCE, on_the_air, structure};

pub const NAME: &str = "swallow-2";
pub const PASS: &str = "2031-06-03 04:10";

/// The ground: the folders of the operators, and what they know of the satellite.
pub struct Ground {
    pub stage: Stage,
}

impl Ground {
    pub fn open(operators: &[&str]) -> Result<Self, String> {
        let stage = Stage::new("satellite-orders")?;
        let ground = Self { stage };
        operators.iter().try_for_each(|operator| ground.new_operator(operator))?;
        Ok(ground)
    }

    pub fn new_operator(&self, name: &str) -> Result<(), String> {
        let structure = structure().map_err(|error| error.to_string())?;
        let made = KeyFolder::create(&self.stage.at(name), &self.stage.at("counts"), structure);
        made.map_err(|error| error.to_string())
    }

    pub fn public(&self, name: &str) -> Result<[u8; 48], String> {
        read_public_key(&self.stage.at(name).join(PUBLIC_KEY))
    }

    pub fn team(&self, names: [&str; 3]) -> Result<Team, String> {
        let [first, second, third] = names.map(|name| self.public(name));
        Ok([first?, second?, third?])
    }

    /// An order that these operators signed.
    pub fn signed(&self, order: Order, team: &Team, names: &[&str]) -> Result<Signed, String> {
        let mut signed = Signed::new(order)?;
        for name in names {
            let structure = structure().map_err(|error| error.to_string())?;
            let (folder, counts) = (self.stage.at(name), self.stage.at("counts"));
            let key = KeyFolder::open(&folder, &counts, structure, PATIENCE);
            signed.sign(team, &mut key.map_err(|error| error.to_string())?, &self.public(name)?)?;
        }
        Ok(signed)
    }

    pub fn radio_key(&self, device: &str) -> Result<[u8; 32], String> {
        crate::device::read_radio_key(&self.stage.at(device).join("radio.key"))
    }
}

pub fn order(number: u64, text: &str) -> Result<Order, String> {
    let until_seconds = seconds_of("2031-06-03 06:00")?;
    Ok(Order { device: NAME.to_owned(), number, until_seconds, text: text.to_owned() })
}

pub fn play() -> Result<Vec<String>, String> {
    let ground = Ground::open(&["ana", "ben", "chloe", "ben-2"])?;
    let team = ground.team(["ana", "ben", "chloe"])?;
    let mut satellite = Device::make(&ground.stage.at("satellite"), NAME, team)?;
    let radio_key = ground.radio_key("satellite")?;
    let pass = seconds_of(PASS)?;
    let mut said = Vec::new();
    let mut show = |what: &str, outcome: String| said.push(format!("{what:<51}{outcome}"));
    let told = |heard: Result<String, NotObeyed>| {
        heard.map_or_else(|why| why.to_string(), |text| format!("OBEYED: {text}"))
    };

    let first = ground.signed(order(17, "open the shutter for 40 s")?, &team, &["ana", "ben"])?;
    let signal = seal(&first.to_bytes(), &radio_key)?;
    show("order 17, signed by ana and ben:", told(satellite.hear(&signal, pass)));
    show("somebody recorded it, and sends it again:", told(satellite.hear(&signal, pass + 60)));
    let mut changed = seal(
        &ground.signed(order(18, "close the shutter")?, &team, &["ana", "ben"])?.to_bytes(),
        &radio_key,
    )?;
    let kept = changed.clone();
    changed[200] ^= 1;
    show("they change one bit of order 18:", told(satellite.hear(&changed, pass + 90)));
    show("they jam it, and let it go the next day:", told(satellite.hear(&kept, pass + 86_400)));
    let alone = ground.signed(order(18, "turn the panels away")?, &team, &["ben"])?;
    show(
        "ben alone signs an order:",
        told(satellite.hear(&seal(&alone.to_bytes(), &radio_key)?, pass)),
    );
    let twin = Order { device: "swallow-3".to_owned(), ..order(18, "fire the thruster for 2 s")? };
    let twin = ground.signed(twin, &team, &["ana", "ben"])?;
    show(
        "an order for its twin:",
        told(satellite.hear(&seal(&twin.to_bytes(), &radio_key)?, pass)),
    );

    let new_key = Order::new_key(1, &ground.public("ben-2")?);
    let change = ground.signed(order(18, &new_key)?, &team, &["ana", "chloe"])?;
    let heard = satellite.hear(&seal(&change.to_bytes(), &radio_key)?, pass);
    let is_changed = heard.is_ok_and(|text| text == new_key);
    let outcome = if is_changed { "OBEYED: a new key for operator 1" } else { "NOT OBEYED" };
    show("the key of ben is stolen, ana and chloe change it:", outcome.to_owned());
    let thief = ground.signed(order(19, "turn the panels away")?, &team, &["ana", "ben"])?;
    show(
        "the thief signs in the place of ben:",
        told(satellite.hear(&seal(&thief.to_bytes(), &radio_key)?, pass)),
    );
    let answer = satellite.say_where_it_is()?;
    let (name, number) = where_it_is(&answer, &radio_key).ok_or("the ground hears noise")?;
    show("what the satellite says at the next pass:", format!("{name} has done order {number}"));

    said.push(String::new());
    let text = first.order.signed_text().len();
    said.push(format!("order 17 on the air: {} bytes, {}", signal.len(), on_the_air(signal.len())));
    said.push(format!(
        "    {text} of text, {} of signatures, 40 for the seal",
        signal.len() - text - 40
    ));
    Ok(said)
}
