//! A workshop that writes the calibration of a brake, a car, and somebody who has the computer of one engineer.

use bitcoin2050_shrincs::SecretKey;

use crate::calibration::{Team, prepare, sign};
use crate::controller::Controller;
use crate::keys::{make_keys, read_secret_key, structure_of_keys};
use crate::stage::Stage;

pub const UNIT: &str = "BRAKE-MK4";

pub struct Workshop {
    pub stage: Stage,
    pub engineers: Vec<SecretKey>,
}

impl Workshop {
    pub fn open() -> Result<Self, String> {
        let stage = Stage::new("calibration-gate")?;
        let structure = structure_of_keys().map_err(|error| error.to_string())?;
        let mut engineers = Vec::new();
        for name in ["ana", "ben", "chloe"] {
            let secret = stage.at(&format!("{name}.secret"));
            let made = make_keys(&secret, &stage.at(&format!("{name}.public")));
            made.map_err(|error| error.to_string())?;
            engineers.push(read_secret_key(&secret, structure)?);
        }
        Ok(Self { stage, engineers })
    }

    pub fn team(&self) -> Team {
        std::array::from_fn(|engineer| self.engineers[engineer].public_key().to_bytes())
    }

    /// A calibration that these engineers signed, by their numbers.
    pub fn release(&self, unit: &str, version: u32, signers: &[u8]) -> Result<Vec<u8>, String> {
        let content = format!("pressure at the wheel, table {version}\n").repeat(2_000);
        let mut image = prepare(unit, version, content.as_bytes())?;
        for signer in signers {
            let key = &self.engineers[usize::from(*signer)];
            sign(&mut image, &self.team(), *signer, key)?;
        }
        Ok(image)
    }

    pub fn car(&self, name: &str) -> Result<Controller, String> {
        Controller::new(&self.stage.at(name), UNIT, self.team())
    }
}

pub fn play() -> Result<Vec<String>, String> {
    let workshop = Workshop::open()?;
    let car = workshop.car("car")?;
    let mut said = Vec::new();
    let mut show = |what: &str, image: &[u8]| {
        let answer = car.install(image);
        let answer =
            answer.map_or_else(|why| why, |version| format!("version {version} is installed"));
        said.push(format!("{what:<44}{answer}"));
    };
    show("version 6, signed by ana and ben:", &workshop.release(UNIT, 6, &[0, 1])?);
    let seven = workshop.release(UNIT, 7, &[1, 2])?;
    show("version 7, signed by ben and chloe:", &seven);
    show("version 8, signed by ana alone:", &workshop.release(UNIT, 8, &[0])?);

    let mut twice = workshop.release(UNIT, 8, &[0])?;
    let signature = twice[twice.len() - 5_778..].to_vec();
    twice.extend_from_slice(&signature);
    show("the signature of ana, put there twice:", &twice);
    let mut as_ben = twice.clone();
    let place = as_ben.len() - 5_778;
    as_ben[place] = 1;
    show("the second one under the number of ben:", &as_ben);
    show("version 6 again, good and dangerous:", &workshop.release(UNIT, 6, &[0, 1])?);
    let mut renamed = workshop.release(UNIT, 6, &[0, 1])?;
    renamed[24] = 9;
    show("version 6, called version 9:", &renamed);
    show("half of version 7:", &seven[..seven.len() / 2]);
    show("version 9 of another brake:", &workshop.release("BRAKE-MK3", 9, &[0, 1])?);

    let started = car.start(|calibration| calibration.version)?;
    said.push(format!("{:<44}version {started}", "the car starts with:"));
    Ok(said)
}
