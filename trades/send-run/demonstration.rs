//! A sequencing centre, two hospitals, a line that falls, and those who would mix up two patients.

use std::fmt::Write as _;
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use bitcoin2050_private_line::Caller;
use bitcoin2050_shrincs::SecretKey;

use crate::attacker::Attack;
use crate::bad_line::line_that_is_cut_after;
use crate::call::{NotTaken, PURPOSE, Shelf, Taken, answer_a_hospital};
use crate::delivery::{Delivery, Digest, List};
use crate::keys::{make_keys, read_secret_key, structure_of_keys};
use crate::office::{Office, is_read};
use crate::stage::Stage;
use crate::{checked_in_words, taken_in_words};

pub const NORTH: &str = "north";
pub const SOUTH: &str = "south";
pub const RUN: &str = "run-17";
const READS: u32 = 20_000;
const BASES_IN_A_READ: usize = 100;
const BYTES_BEFORE_THE_CUT: u64 = 1_000_000;

/// The reads of a sample, drawn from its number: always the same, and like no other sample.
pub fn fastq(sample: u64, reads: u32) -> String {
    let mut text = String::new();
    let mut state = sample.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    for read in 1..=reads {
        let mut draw = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let bases: String = (0..BASES_IN_A_READ)
            .map(|_| char::from(b"ACGT"[(draw() >> 60) as usize % 4]))
            .collect();
        // Most of a read is good, and its end less.
        let quality: String = (0..BASES_IN_A_READ)
            .map(|place| if draw() >> 58 < place as u64 / 8 { '#' } else { 'F' })
            .collect();
        writeln!(text, "@S{sample}:{read}/1\n{bases}\n+\n{quality}").unwrap_or_default();
    }
    text
}

/// The centre, its key, and the office that answers for it.
pub struct Centre {
    pub office: Office,
    pub key: SecretKey,
}

impl Centre {
    pub fn open() -> Result<Self, String> {
        let stage = Stage::new("send-run")?;
        let secret = stage.at("signing.secret");
        make_keys(&secret, &stage.at("signing.public")).map_err(|error| error.to_string())?;
        let key =
            read_secret_key(&secret, structure_of_keys().map_err(|error| error.to_string())?)?;
        let deliveries = stage.at("deliveries");
        let office = Office::open(stage, PURPOSE, move |hospital| {
            // A call that is cut is over: the hospital calls again.
            hospital.and_then(|mut one| answer_a_hospital(&deliveries, &mut one)).ok();
        })?;
        Ok(Self { office, key })
    }

    pub fn at(&self, name: &str) -> PathBuf {
        self.office.stage.at(name)
    }

    /// Packs these samples for a hospital, each with this many reads.
    pub fn pack(&self, hospital: &str, run: &str, samples: &[(u64, u32)]) -> Result<List, String> {
        let file = |(sample, reads): &(u64, u32)| {
            self.office
                .stage
                .put(&format!("from-the-sequencer/S-{sample:03}.fastq"), fastq(*sample, *reads))
        };
        let samples: Vec<PathBuf> = samples.iter().map(file).collect::<Result<_, _>>()?;
        let folder = self.at(&format!("deliveries/{hospital}"));
        fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        Delivery::at(&folder, run)?.pack(run, hospital, &samples, &self.key)
    }

    /// One call of a hospital, that keeps its deliveries in this folder.
    pub fn take(
        &self,
        (address, caller): (SocketAddr, &Caller),
        (folder, hospital): (&str, &str),
        line: Option<&Digest>,
    ) -> Result<Taken, String> {
        let public_key = self.key.public_key().to_bytes();
        let shelf = Shelf::open(&self.at(folder), (RUN, hospital), &public_key)?;
        let call = caller.call(&address.to_string(), &self.office.person).map_err(NotTaken::from);
        let taken = call.and_then(|mut centre| {
            let taken = shelf.take_from(&mut centre, line)?;
            centre.hang_up().ok();
            Ok(taken)
        });
        taken.map_err(|why| why.to_string())
    }

    pub fn delivery(&self, folder: &str) -> Result<(Delivery, List), String> {
        let delivery = Delivery::at(&self.at(folder), RUN)?;
        let list = delivery.read_list(&self.key.public_key().to_bytes(), None)?;
        Ok((delivery, list))
    }

    pub fn check(&self, folder: &str) -> Result<String, String> {
        let (delivery, list) = self.delivery(folder)?;
        Ok(checked_in_words(&list, &delivery.damaged(&list)?))
    }
}

/// Changes one bit of a file, in the middle of the block with this number.
pub fn damage(path: &Path, list: &List, block: usize) -> Result<(), String> {
    let place = list.places().find(|(number, ..)| *number == block);
    let (_, start, entry) = place.ok_or("no such block")?;
    let mut bytes = fs::read(path).map_err(|error| error.to_string())?;
    let place =
        usize::try_from(start + entry.packed_bytes / 2).map_err(|error| error.to_string())?;
    bytes[place] ^= 1;
    fs::write(path, bytes).map_err(|error| error.to_string())
}

/// Puts a block of another patient, of the same length, in the place of the second one, and gives the file as it was.
fn mix_two_patients(blocks: &Path, list: &List, of_another: &Path) -> Result<Vec<u8>, String> {
    let read = |path| fs::read(path).map_err(|error: std::io::Error| error.to_string());
    let (good, other) = (read(blocks)?, read(of_another)?);
    let (_, start, entry) = list.places().nth(1).ok_or("no second block")?;
    let [start, length] = [start, entry.packed_bytes].map(|one| usize::try_from(one).unwrap_or(0));
    let mixed = [&good[..start], &other[..length], &good[start + length..]].concat();
    fs::write(blocks, mixed).map_err(|error| error.to_string())?;
    Ok(good)
}

pub fn play() -> Result<Vec<String>, String> {
    let mut said = Vec::new();
    let mut show = |what: &str, outcome: String| {
        said.push(format!("{what}\n    {}", outcome.replace('\n', "\n    ")));
    };
    let told =
        |taken: Result<Taken, String>| taken.map_or_else(|why| why, |taken| taken_in_words(&taken));
    let failed = |error: std::io::Error| error.to_string();
    let centre = Centre::open()?;
    let (north, south) = (centre.office.friend(NORTH)?, centre.office.friend(SOUTH)?);
    let here = centre.office.address;
    let of_the_north = centre.at("deliveries/north");
    centre.pack(NORTH, RUN, &[(39, READS)])?;
    fs::rename(&of_the_north, centre.at("last-month")).map_err(failed)?;
    let list = centre.pack(NORTH, RUN, &[(41, READS), (42, READS)])?;
    centre.pack(SOUTH, "run-18", &[(50, READS)])?;
    let blocks = list.blocks.len();
    show(
        "the centre packs two samples for the north:",
        format!("{blocks} blocks, under one signed line"),
    );

    let line = Some(&list.line);
    let bad_line = line_that_is_cut_after(BYTES_BEFORE_THE_CUT, here)?;
    let cut = centre.take((bad_line, &north), ("at-north", NORTH), line);
    let taken = centre.take((here, &north), ("at-north", NORTH), line)?;
    let is_kept = cut.is_err() && taken.here > 0 && taken.here + taken.blocks == blocks;
    let outcome =
        if is_kept { "the blocks that came are not sent again" } else { "ALL OF IT COMES AGAIN" };
    show("the line falls in the middle, and the north calls again:", outcome.to_owned());
    show("at the hospital:", centre.check("at-north")?);
    let (delivery, _) = centre.delivery("at-north")?;
    let mut reads = Vec::new();
    delivery.reads(&list, "S-042", &mut reads)?;
    let is_the_same = reads == fastq(42, READS).as_bytes();
    let outcome = if is_the_same { "as it left the sequencer" } else { "IT CHANGED" };
    show("one of the two samples, taken out alone:", outcome.to_owned());
    damage(&delivery.blocks, &list, 5)?;
    show("a disk changes one bit:", centre.check("at-north")?);
    show("the north calls again:", told(centre.take((here, &north), ("at-north", NORTH), line)));

    let file = of_the_north.join("run-17.zst");
    let good = mix_two_patients(&file, &list, &centre.at("deliveries/south/run-18.zst"))?;
    let taken = centre.take((here, &north), ("mixed", NORTH), line);
    show(
        "at the centre, a block of another patient is in the place of the second one:",
        told(taken),
    );
    fs::write(&file, good).map_err(failed)?;
    let taken = centre.take((here, &south), ("at-south", SOUTH), None);
    show("the south asks for the run of the north:", told(taken));
    for name in ["run-17.zst", "run-17.list"] {
        let of_the_south = centre.at("deliveries/south").join(name);
        fs::copy(of_the_north.join(name), of_the_south).map_err(failed)?;
    }
    let taken = centre.take((here, &south), ("at-south", SOUTH), None);
    show("somebody copies it in the folder of the south:", told(taken));
    let call = |address| centre.take((address, &north), ("listened", NORTH), line);
    let (_, loot) = centre.office.attacked(Attack::Listen, call)?;
    let is_open = is_read(&loot, "@S41:1/1") || is_read(&loot, "S-041");
    let read = if is_open { "THE NAMES OF THE SAMPLES" } else { "nothing" };
    show("somebody keeps every byte of a call:", format!("they read {read}"));
    fs::remove_dir_all(&of_the_north).map_err(failed)?;
    fs::rename(centre.at("last-month"), &of_the_north).map_err(failed)?;
    let taken = centre.take((here, &north), ("at-north", NORTH), line);
    show("the delivery of last month comes under the same name:", told(taken));
    Ok(said)
}
