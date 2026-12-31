//! A truck with frozen fish, from six in the morning to four in the afternoon. At 11:41 somebody opens the door for a delivery on the way, and
//! forgets it.

use std::path::PathBuf;

use crate::clock::seconds_of;
use crate::cold::{Celsius, Logger, Measure, Rule, judge};
use crate::signed_pages::{Seal, last_number, read_page};
use crate::told;
use crate::workshop::Workshop;

pub const TRUCK: &str = "truck-12";
pub const START: &str = "2027-06-12 06:00";
pub const HOURS: u64 = 10;
pub const RULE: Rule = Rule { limit: Celsius(-1_500), minutes: 20 };
const PROBES: u64 = 4;
/// Minutes after the start.
const DOOR_OPEN: u64 = 341;
const DOOR_CLOSED: u64 = 383;

/// A measure a minute from each probe. The third one is beside the door.
pub fn journey(is_door_left_open: bool) -> Result<Vec<Measure>, String> {
    let start = seconds_of(START)?;
    let mut measures = Vec::new();
    for minute in 0..HOURS * 60 {
        for probe in 1..=PROBES {
            let mut hundredths =
                -1_900 + i32::try_from((minute * 7 + probe * 13) % 40).unwrap_or(0);
            if is_door_left_open && probe == 3 && (DOOR_OPEN..DOOR_CLOSED).contains(&minute) {
                hundredths = -1_490 + i32::try_from((minute - DOOR_OPEN) * 14).unwrap_or(0);
            }
            measures.push(Measure {
                time_seconds: start + minute * 60,
                probe: format!("probe-{probe}"),
                celsius: Celsius(hundredths),
            });
        }
    }
    Ok(measures)
}

/// Records a journey, and gives the seal that the client receives with the goods.
pub fn deliver(workshop: &Workshop, folder: &str, measures: &[Measure]) -> Result<Seal, String> {
    let place = workshop.stage.at(folder);
    let public = workshop.public_key();
    Logger::open(&place, TRUCK, &public)?.record(measures, &workshop.key)?;
    Ok(read_page(&place, last_number(&place)?, TRUCK, &public)?.seal)
}

pub fn play() -> Result<Vec<String>, String> {
    let workshop = Workshop::open("cold-chain")?;
    let public = workshop.public_key();
    let answer = |folder: &PathBuf, seal: &Seal| -> Result<String, String> {
        let verdict = judge(folder, TRUCK, &public, RULE, seal)?;
        Ok(told(&verdict, RULE).replace('\n', "\n    "))
    };
    let seal = deliver(&workshop, "journey", &journey(true)?)?;
    let folder = workshop.stage.at("journey");
    let mut said = vec![format!("the client refuses a pallet:\n    {}", answer(&folder, &seal)?)];
    let another = deliver(&workshop, "another", &journey(false)?)?;
    let kept = answer(&workshop.stage.at("another"), &another)?;
    said.push(format!("another journey, with the door closed:\n    {kept}"));
    said.push(String::new());

    let without =
        workshop.copy_pages("journey", "without", [1, 2, 3, 4, 5, 8, 9, 10].into_iter())?;
    said.push(format!("the driver takes the two hours away:\n    {}", answer(&without, &seal)?));
    let rewritten = workshop.stage.at("another");
    let answered = answer(&rewritten, &seal)?;
    said.push(format!("the carrier signs it all again, with a closed door:\n    {answered}"));

    let mut logger = Logger::open(&folder, TRUCK, &public)?;
    let later: Vec<Measure> = journey(false)?.into_iter().skip(341 * 4).collect();
    let refused = logger.record(&later, &workshop.key).err().unwrap_or("IT IS WRITTEN".to_owned());
    said.push(format!("the driver puts the clock back, and records again:\n    {refused}"));
    let cut_cable = Measure::read("2027-06-12 16:00,probe-3,-127.00").err();
    let empty = Measure::read("2027-06-12 16:01,probe-3,").err();
    let zeros = [cut_cable, empty].map(|why| why.unwrap_or("IT IS A MEASURE".to_owned()));
    said.push(format!("the cable of a probe is cut:\n    {}", zeros.join("\n    ")));
    Ok(said)
}
