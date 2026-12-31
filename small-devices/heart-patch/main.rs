//! Sends an electrocardiogram from a patch to a phone that comes and goes, without losing a measure, and without showing it to anybody.
//!
//! `heart-patch`: one hour of heart, and a stranger in the same room
//! `heart-patch board <port>`: the same, with the patch on a board at the end of a cable

extern crate alloc;

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::error::Error;
use std::process::ExitCode;
use std::time::Duration;

#[path = "../shared/board.rs"]
mod board;
#[path = "../shared/cable.rs"]
mod cable;
#[path = "../shared/command.rs"]
mod command;
mod device;
/// For a computer in the place of the phone: `KeptLine` is what `Phone` takes as `kept`.
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/key_files.rs"]
mod key_files;
#[path = "../shared/numbers.rs"]
mod numbers;
mod on_a_board;
mod phone;
#[path = "../shared/sealed.rs"]
mod sealed;
#[path = "../shared/simulated.rs"]
mod simulated;

use command::{Told, run};
use device::{Found, MESSAGES_PER_KEY, NotKept, Patch, Store};
use phone::{Heart, OtherPatch, Packet, Phone};
use sealed::{Archive, Direction, KEY_BYTES, PairingKey, Saved, Sealer};
use simulated::{Flash, Simulated, pairing_key};

const MEASURES_PER_PACKET: usize = 2_500; // 250 a second, ten seconds
const HEART_TO_WEIGH: usize = 60 * MEASURES_PER_PACKET;
const PACKETS_PER_HOUR: usize = 360;
/// While the phone is away.
const NEW_BATTERY: usize = 180;
/// This chip served in another patch before.
const WORN_SECTORS: [u32; 2] = [125, 126];
/// The system of the phone closes the application, and it starts again.
const NEW_APPLICATION: usize = 300;
/// The phone stays in another room from the twentieth minute to the fortieth.
const AWAY: std::ops::Range<usize> = 120..240;
/// For one minute, an electrode is off: what it measures is noise.
const LOOSE_ELECTRODE: std::ops::Range<usize> = 290..296;

fn main() -> ExitCode {
    run(|words| match words {
        [] => one_hour(),
        ["board", port] => on_a_board::one_hour(port),
        _ => Err("usage: heart-patch [board <port>]".into()),
    })
}

type Pair = (Patch<Chip, Flash>, Phone<Flash>);

/// The patch and the phone, that received the same key by cable.
fn paired(key: &PairingKey) -> Result<Pair, Box<dyn Error>> {
    let first = first_key(key)?;
    let patch = started(Chip::default(), &Flash::new(first.clone()))?;
    let mark = mark_of(key)?;
    Ok((patch, opened(mark, &Flash::new(first), Heart::of(mark))?))
}

fn mark_of(key: &PairingKey) -> Result<[u8; KEY_BYTES], &'static str> {
    key.mark().ok_or("no mark for this key")
}

fn first_key(key: &PairingKey) -> Result<Saved, &'static str> {
    key.start(Direction::FromDevice, MESSAGES_PER_KEY).ok_or("no first key")
}

/// The patch starts, for the first time or with a new battery: it knows what is in its chip and in its flash, and nothing else.
fn started(chip: Chip, flash: &Flash) -> Result<Patch<Chip, Flash>, Infallible> {
    Patch::new(chip, Sealer::new(flash.saved(), flash.clone()))
}

/// The application starts, for the first time or not: it has the mark of the patch, the key that it wrote, and the heart in its file.
fn opened(mark: [u8; KEY_BYTES], kept: &Flash, heart: Heart) -> Result<Phone<Flash>, OtherPatch> {
    Phone::new(mark, kept.saved(), kept.clone(), heart)
}

fn one_hour() -> Told {
    let mut heart = heart(1, PACKETS_PER_HOUR * MEASURES_PER_PACKET);
    let mut noise = Simulated::new(3);
    for measure in heart
        .chunks_mut(MEASURES_PER_PACKET)
        .take(LOOSE_ELECTRODE.end)
        .skip(LOOSE_ELECTRODE.start)
        .flatten()
    {
        *measure = noise.below(4_096) as i16;
    }
    let key = pairing_key()?;
    let (first, mark) = (first_key(&key)?, mark_of(&key)?);
    let (flash, kept) = (Flash::new(first.clone()), Flash::new(first));
    let mut patch = started(Chip { worn: &WORN_SECTORS, ..Chip::default() }, &flash)?;
    let mut phone = opened(mark, &kept, Heart::of(mark))?;
    let mut radio = Radio { chance: Simulated::new(5), sent: Vec::new(), damaged: 0 };
    let mut false_answers = 0;

    for (ten_seconds, measures) in heart.chunks(MEASURES_PER_PACKET).enumerate() {
        if ten_seconds == NEW_BATTERY {
            patch = started(patch.store, &flash)?; // these ten seconds were in its memory, and are lost
        } else {
            patch.add(measures).map_err(|reason| explained(&reason))?;
        }
        if ten_seconds == NEW_APPLICATION {
            phone = opened(mark, &kept, phone.heart().clone())?;
        }
        if AWAY.contains(&ten_seconds) {
            // The phone is far, and a stranger answers in its place, to make the patch throw its packets away.
            let (mut false_patch, mut false_phone) = paired(&pairing_key()?)?;
            false_patch.add(measures).map_err(|reason| explained(&reason))?;
            let false_receipt = false_phone.receive(&false_patch.to_send()?.unwrap_or_default())?;
            false_answers += 1;
            if patch.hear(&false_receipt).is_ok() {
                return Err("the patch took the answer of a stranger".into());
            }
            continue;
        }
        send_what_waits(&mut patch, &mut radio, &mut phone)?;
    }
    // The last packets, whose receipts were lost.
    for _ in 0..10 {
        send_what_waits(&mut patch, &mut radio, &mut phone)?;
    }

    let packets = &phone.heart().packets;
    // Each packet says when it began: it holds what the heart did then, whatever was lost or was noise before it.
    let is_true = |packet: &Packet| {
        let from_there = usize::try_from(packet.start).ok().and_then(|start| heart.get(start..));
        from_there.is_some_and(|heart| heart.starts_with(&packet.measures))
    };
    let received: usize = packets.values().map(|packet| packet.measures.len()).sum();
    if !packets.values().all(is_true) || received + MEASURES_PER_PACKET != heart.len() {
        return Err("the phone has another heart than the patch".into());
    }
    let is_noise =
        |packet: &&Packet| LOOSE_ELECTRODE.contains(&(packet.start as usize / MEASURES_PER_PACKET));
    let sent_bytes: usize = radio.sent.iter().map(Vec::len).sum();
    let mut told = vec![
        format!("{} measures of 2 bytes: {} KB", heart.len(), heart.len() * 2 / 1000),
        format!(
            "ten seconds, sealed: {} bytes for this calm heart, {} for one whose rhythm varies",
            sealed_bytes_of(&self::heart(1, HEART_TO_WEIGH))?,
            sealed_bytes_of(&ordinary_heart(1, HEART_TO_WEIGH))?
        ),
        format!("{} packets sent, {} KB, sealed", radio.sent.len(), sent_bytes / 1000),
        format!(
            "sent again: {}, of which {} damaged on the way",
            radio.sent.len() - packets.len(),
            radio.damaged
        ),
        format!("a new battery while {} packets waited", NEW_BATTERY - AWAY.start),
        format!("worn sectors in the chip, that the patch went past: {}", WORN_SECTORS.len()),
        "the application of the phone was closed, and started again".to_owned(),
        format!(
            "an electrode was off for a minute: its noise took {} packets, and each says when it began",
            packets.values().filter(is_noise).count()
        ),
    ];
    for hole in phone.holes() {
        let (start, end) = (clock(hole.start), clock(hole.end));
        told.push(format!(
            "missing on the phone: from {start} to {end}, when the battery was changed"
        ));
    }
    told.extend([
        String::new(),
        format!(
            "a stranger answered {false_answers} times in the place of the phone: the patch kept its packets"
        ),
    ]);
    let false_packets = [vec![0; 20], vec![0xFF; 1_600], altered(&radio.sent[0])];
    let answers = false_packets.iter().filter(|packet| phone.receive(packet).is_ok()).count();
    told.push(format!("a stranger made 3 packets of their own: the phone answers {answers}"));
    let (_, mut other_phone) = paired(&pairing_key()?)?;
    let opened = radio.sent.iter().filter(|packet| other_phone.receive(packet).is_ok()).count();
    told.push(format!("a stranger recorded the {} packets: they open {opened}", radio.sent.len()));
    let mut thief = Archive::new(patch.memory().clone());
    let opened = radio.sent.iter().filter(|packet| thief.open(packet).is_ok()).count();
    told.push(format!("a stranger steals the patch, and reads its memory: they open {opened}"));
    Ok(told)
}

/// `30:10` is thirty minutes and ten seconds after the patch was put on.
fn clock(time: Duration) -> String {
    format!("{:02}:{:02}", time.as_secs() / 60, time.as_secs() % 60)
}

/// What ten seconds of this heart take on the radio, on average.
fn sealed_bytes_of(heart: &[i16]) -> Result<usize, Box<dyn Error>> {
    let (mut patch, mut phone) = paired(&pairing_key()?)?;
    let (mut bytes, mut count) = (0, 0);
    for measures in heart.chunks(MEASURES_PER_PACKET) {
        patch.add(measures).map_err(|reason| explained(&reason))?;
        while let Some(packet) = patch.to_send()? {
            (bytes, count) = (bytes + packet.len(), count + 1);
            patch.hear(&phone.receive(&packet)?).map_err(|_| "no receipt")?;
        }
    }
    Ok(bytes / count)
}

/// The radio wakes up, sends what waits, and sleeps until the next packet.
fn send_what_waits(
    patch: &mut Patch<Chip, Flash>,
    radio: &mut Radio,
    phone: &mut Phone<Flash>,
) -> Result<(), Infallible> {
    while let Some(packet) = patch.to_send()? {
        let answer = radio.exchange(packet, phone);
        if answer.is_none_or(|answer| patch.hear(&answer).is_err()) {
            break; // no answer, or that of a stranger: the same packet leaves in ten seconds
        }
    }
    Ok(())
}

fn altered(packet: &[u8]) -> Vec<u8> {
    let mut altered = packet.to_vec();
    altered[packet.len() / 2] ^= 1;
    altered
}

fn explained(reason: &NotKept<Infallible, Infallible>) -> String {
    match reason {
        NotKept::NoRoom => "the phone is away for too long".to_owned(),
        NotKept::Store(never) => match *never {},
        NotKept::WornOut => "the chip is worn out: change the patch".to_owned(),
        NotKept::NotSealed(reason) => reason.to_string(),
    }
}

/// The flash chip of the patch: 16 MB.
#[derive(Default)]
struct Chip {
    sectors: BTreeMap<u32, (Found, Vec<u8>)>,
    /// What is written there comes back with a wrong bit.
    worn: &'static [u32],
}

impl Store for Chip {
    type Error = Infallible;

    fn packets(&self) -> u32 {
        4_096
    }

    fn packet_bytes(&self) -> usize {
        4_096 - 16
    }

    fn write(&mut self, place: u32, number: u32, packet: &[u8]) -> Result<(), Infallible> {
        let mut packet = packet.to_vec();
        if self.worn.contains(&place) {
            packet[1_000] ^= 1;
        }
        self.sectors.insert(place, (Found::Packet { number, is_received: false }, packet));
        Ok(())
    }

    fn read(&self, place: u32) -> Result<Vec<u8>, Infallible> {
        Ok(self.sectors.get(&place).map(|(_, packet)| packet.clone()).unwrap_or_default())
    }

    fn mark_received(&mut self, place: u32) -> Result<(), Infallible> {
        if let Some((Found::Packet { is_received, .. }, _)) = self.sectors.get_mut(&place) {
            *is_received = true;
        }
        Ok(())
    }

    fn mark_worn_out(&mut self, place: u32) -> Result<(), Infallible> {
        self.sectors.insert(place, (Found::WornOut, Vec::new()));
        Ok(())
    }

    fn find(&self, place: u32) -> Result<Found, Infallible> {
        Ok(self.sectors.get(&place).map_or(Found::Nothing, |(found, _)| *found))
    }
}

struct Radio {
    chance: Simulated,
    sent: Vec<Vec<u8>>,
    damaged: usize,
}

impl Radio {
    /// Three packets out of a hundred are damaged, and three answers out of a hundred never come.
    fn exchange(&mut self, packet: Vec<u8>, phone: &mut Phone<Flash>) -> Option<Vec<u8>> {
        let mut received = packet.clone();
        self.sent.push(packet);
        if self.chance.below(100) < 3 {
            let place = self.chance.below(received.len() as u32).unsigned_abs();
            received[place as usize] ^= 0x10;
            self.damaged += 1;
        }
        let answer = phone.receive(&received).ok()?;
        (self.chance.below(100) >= 3).then_some(answer)
    }
}

const MEASURES_PER_BEAT: i32 = 211;
const MIDDLE: i32 = 2_048;

/// What a sensor of 12 bits gives at this moment of a beat, from 0 to 1: five waves, over the middle.
fn height_at(time: f64) -> f64 {
    /// Where each wave is in the beat, how wide, how high.
    const WAVES: [(f64, f64, f64); 5] = [
        (0.18, 0.022, 60.0),
        (0.27, 0.008, -70.0),
        (0.30, 0.009, 700.0),
        (0.33, 0.009, -160.0),
        (0.55, 0.045, 130.0),
    ];
    let wave = |(center, width, height): (f64, f64, f64)| {
        height * (-((time - center) / width).powi(2) / 2.0).exp()
    };
    WAVES.into_iter().map(wave).sum()
}

/// A calm heart, at 71 beats a minute: each beat is as the one before.
fn heart(seed: u64, count: usize) -> Vec<i16> {
    let mut noise = Simulated::new(seed);
    let beat: Vec<i32> = (0..MEASURES_PER_BEAT)
        .map(|place| MIDDLE + height_at(f64::from(place) / f64::from(MEASURES_PER_BEAT)) as i32)
        .collect();
    beat.iter().cycle().take(count).map(|height| (height + noise.noise(2)) as i16).collect()
}

/// A heart as most are: no two beats last as long, the chest rises and falls under the patch, and the muscles make noise.
fn ordinary_heart(seed: u64, count: usize) -> Vec<i16> {
    const MEASURES_PER_BREATH: f64 = 1_000.0;
    const CHEST: f64 = 25.0;
    const MUSCLES: u32 = 8;
    /// In hundredths of a beat.
    const RHYTHM_VARIES: u32 = 8;
    let mut noise = Simulated::new(seed);
    let mut measures = Vec::with_capacity(count);
    while measures.len() < count {
        let length = MEASURES_PER_BEAT * (100 + noise.noise(RHYTHM_VARIES)) / 100;
        for place in 0..length {
            let breath =
                (measures.len() as f64 * std::f64::consts::TAU / MEASURES_PER_BREATH).sin();
            let height = height_at(f64::from(place) / f64::from(length)) * (1.0 + 0.05 * breath)
                + CHEST * breath;
            measures.push((MIDDLE + height as i32 + noise.noise(MUSCLES)) as i16);
        }
    }
    measures.truncate(count);
    measures
}

#[cfg(test)]
#[path = "../shared/board_in_a_thread.rs"]
mod board_in_a_thread;
#[cfg(test)]
#[path = "../shared/cut_flash.rs"]
mod cut_flash;
#[cfg(test)]
mod firmware;
#[cfg(test)]
#[path = "../shared/key_sectors.rs"]
mod key_sectors;
#[cfg(test)]
#[path = "../shared/on_board.rs"]
mod on_board;
#[cfg(test)]
mod tests;
