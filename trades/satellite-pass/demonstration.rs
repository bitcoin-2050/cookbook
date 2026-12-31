//! Three passes over a ground station, with a radio that loses frames, and somebody in a field with the same antenna.

use std::fs;
use std::path::Path;

use crate::aboard::{Pass, Satellite};
use crate::counted::counted;
use crate::ground::{Ground, Heard};
use crate::key_files::{forget_key, new_key};
use crate::segments::FRAME_BYTES;
use crate::stage::Stage;

const ROOM: usize = 60;
const TILES: u32 = 12;
const TILE_BYTES: usize = 1_500;
/// The radio loses one frame out of that many.
const LOST_ONE_OUT_OF: u64 = 17;

/// Numbers that look random, and that are the same at each demonstration.
pub struct Noise(pub u64);

impl Noise {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// A satellite and its ground station, each with the key that was written in both before the launch.
pub struct Mission {
    pub stage: Stage,
}

impl Drop for Mission {
    fn drop(&mut self) {
        // This account counts what each line said, in a folder of its own: nothing of a demonstration stays there.
        for key in ["aboard.key", "ground.key"] {
            forget_key(&self.stage.at(key)).ok();
        }
    }
}

impl Mission {
    /// On board: the alarms, the measures of a night, and a photo of the coast in tiles, which are worth nothing without their index.
    pub fn new() -> Result<Self, String> {
        let stage = Stage::new("satellite-pass")?;
        new_key(&stage.at("aboard.key")).map_err(|error| error.to_string())?;
        fs::copy(stage.at("aboard.key"), stage.at("ground.key"))
            .map_err(|error| error.to_string())?;
        let mut noise = Noise(2027);
        stage
            .put("aboard/alarms.txt", "14:02 wheel 3 is hot, 61 C\n14:05 wheel 3 was stopped\n")?;
        let measures = (0..900).map(|minute| {
            let volts = 8_100 + noise.next() % 60;
            format!("{minute},{volts},{}\n", 18 + noise.next() % 4)
        });
        let measures = measures.collect::<String>();
        stage.put("aboard/power.csv", format!("minute,millivolts,celsius\n{measures}"))?;
        stage.put(
            "aboard/coast.index",
            format!("{TILES} tiles, exposure 900 us, 43.29 N 5.37 E\n"),
        )?;
        let mut list = vec![
            "file,worth,bytes,needs".to_owned(),
            "alarms.txt,1000,60,".to_owned(),
            "power.csv,300,14000,".to_owned(),
            "coast.index,1,60,".to_owned(),
        ];
        for tile in 1..=TILES {
            let bytes: Vec<u8> = (0..TILE_BYTES).map(|_| (noise.next() % 40) as u8 + 90).collect();
            stage.put(&format!("aboard/coast-{tile}.tile"), bytes)?;
            let from_the_middle = tile.abs_diff(TILES / 2);
            let worth = 90 - 10 * from_the_middle;
            list.push(format!("coast-{tile}.tile,{worth},{TILE_BYTES},coast.index"));
        }
        stage.put("aboard/list.csv", list.join("\n"))?;
        Ok(Self { stage })
    }

    /// As after a cut of power, each time: nothing is kept but what is in the files.
    pub fn satellite(&self) -> Result<Satellite, String> {
        let opened = Satellite::open(&self.stage.at("aboard.key"), &self.stage.at("aboard"));
        opened.map_err(|error| error.to_string())
    }

    pub fn ground(&self) -> Result<Ground, String> {
        let opened = Ground::open(&self.stage.at("ground.key"), &self.stage.at("ground"));
        opened.map_err(|error| error.to_string())
    }

    pub fn pass(&self, room: usize) -> Result<Pass, String> {
        self.satellite()?.pass(room).map_err(|error| error.to_string())
    }

    pub fn hear(&self, radio: &[Vec<u8>]) -> Result<Heard, String> {
        self.ground()?.hear(&radio.concat()).map_err(|error| error.to_string())
    }

    pub fn answer(&self, answer: &[u8]) -> Result<(), String> {
        self.satellite()?.hear(answer).map_err(|error| error.to_string())
    }

    pub fn is_the_same(&self, name: &str) -> bool {
        let read = |folder: &str| fs::read(self.stage.folder().join(Path::new(folder)).join(name));
        matches!((read("aboard"), read("ground/files")), (Ok(one), Ok(other)) if one == other)
    }
}

pub fn play() -> Result<String, String> {
    let mission = Mission::new()?;
    let mut noise = Noise(7);
    let mut told = Vec::new();
    let mut recorded: Vec<Vec<u8>> = Vec::new();
    let mut old_answers: Vec<Vec<u8>> = Vec::new();
    for number in 1.. {
        let pass = mission.pass(ROOM)?;
        if pass.frames.is_empty() {
            break;
        }
        let names: Vec<String> =
            pass.files.iter().map(|(name, frames)| format!("{name} {frames}")).collect();
        let sent = counted(pass.frames.len() as u64, "frame");
        told.push(format!("pass {number}, {sent}: {}", names.join(", ")));
        let sent = pass.frames.len();
        let mut radio = pass.frames;
        radio.retain(|_| !noise.next().is_multiple_of(LOST_ONE_OUT_OF));
        let lost = sent - radio.len();

        // The one in the field changes a bit of a frame, says one of their own, and gives again all that they recorded.
        let mut changed = radio[0].clone();
        changed[FRAME_BYTES / 2] ^= 1;
        let false_frames = [vec![changed, vec![0x5A; FRAME_BYTES]], recorded.clone()].concat();
        let made_up = false_frames.len();
        recorded.extend(radio.iter().cloned());
        let heard = mission.hear(&[false_frames, radio].concat())?;
        told.push(format!(
            "  the ground: {} lost, {} whole, {} to go on with, {} false frames out of {made_up} refused",
            counted(lost as u64, "frame"),
            counted(heard.files.len() as u64, "file"),
            heard.incomplete,
            heard.refused
        ));

        for old in &old_answers {
            let refusal = mission.answer(old).err().ok_or("an old answer was taken")?;
            told.push(format!("  the answer of the last pass, said again: {refusal}"));
        }
        for answer in &heard.answers {
            mission.answer(answer)?;
        }
        old_answers = heard.answers;
    }
    let files = ["alarms.txt", "power.csv", "coast.index"].map(str::to_owned);
    let tiles = (1..=TILES).map(|tile| format!("coast-{tile}.tile"));
    let same = files.into_iter().chain(tiles).filter(|name| mission.is_the_same(name)).count();
    let clear = b"wheel 3";
    let is_read = |frame: &Vec<u8>| frame.windows(clear.len()).any(|letters| letters == clear);
    let read = recorded.iter().filter(|frame| is_read(frame)).count();
    told.push(format!("{same} files on the ground as they were on board"));
    told.push(format!("whoever listened has {} frames, and reads {read}", recorded.len()));
    Ok(told.join("\n"))
}
