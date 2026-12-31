//! The keys of a fleet, that all come from one seed: you save one file, and can make the key of any sensor again.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeSet, HashMap};
use std::error::Error;
use std::fmt::Write;
use std::path::{Path, PathBuf};

use bitcoin2050_p521_schnorr::derivation::{ChildIndex, ExtendedSecretKey, SEED_MAX_BYTES};
use bitcoin2050_p521_schnorr::{PublicKey, wipe};
use bitcoin2050_primitives::hex;

use crate::files::{named, write_new_folder};
use crate::keys::{fresh_bytes, read_secret, read_secret_key, write_secret, write_secret_key};
use crate::list::{lock_for, read_list, write_list};

pub const SEED_FILE: &str = "fleet.seed";
pub const SENSORS_FILE: &str = "sensors";
/// The numbers of the sensors that were lost or stolen, one a line.
const FORGOTTEN_FILE: &str = "forgotten";

pub fn new_fleet(folder: &Path) -> Result<(), Box<dyn Error>> {
    write_new_folder(folder, |folder| {
        let mut seed: [u8; SEED_MAX_BYTES] = fresh_bytes()?;
        let written = write_secret(&folder.join(SEED_FILE), &seed);
        wipe(&mut seed);
        Ok(written.map(drop)?)
    })
}

/// The key of a sensor, the same each time.
///
/// Keep `hardened`: whoever opens a sensor and takes its key then learns nothing of the others.
fn sensor_key(fleet: &ExtendedSecretKey, sensor: u32) -> Result<ExtendedSecretKey, Box<dyn Error>> {
    let child = ChildIndex::hardened(sensor).ok_or("this number of a sensor is too large")?;
    Ok(fleet.derive(&[child])?)
}

/// Writes the key of a sensor, to put in it when you make it. One that is there already stays: it is the same.
pub fn write_sensor_key(folder: &Path, sensor: u32) -> Result<PathBuf, Box<dyn Error>> {
    if forgotten(folder)?.contains(&sensor) {
        return Err(
            format!("sensor {sensor} was forgotten: take a number that never served").into()
        );
    }
    let key = sensor_key(&read_fleet(folder)?, sensor)?;
    let path = folder.join(format!("sensor-{sensor}.secret"));
    if !path.exists() {
        write_secret_key(&path, key.secret_key())?;
    } else if read_secret_key(&path)?.public_key() != key.secret_key().public_key() {
        return Err(named(&path, &"this is not the key of this sensor").into());
    }
    Ok(path)
}

/// Writes the public keys of the sensors 1 to `count`, for the server, without those that were forgotten.
pub fn list_public_keys(folder: &Path, count: u32) -> Result<usize, Box<dyn Error>> {
    let _lock = lock_for(&folder.join(SENSORS_FILE))?;
    let (fleet, forgotten) = (read_fleet(folder)?, forgotten(folder)?);
    let mut list = String::new();
    let mut listed = 0;
    for sensor in (1..=count).filter(|sensor| !forgotten.contains(sensor)) {
        let key = sensor_key(&fleet, sensor)?;
        writeln!(list, "{sensor} {}", hex::encode(&key.secret_key().public_key().to_bytes()))?;
        listed += 1;
    }
    write_list(&folder.join(SENSORS_FILE), &list)?;
    Ok(listed)
}

/// A sensor that was lost or stolen: its key is out of the list, and never comes back in it.
pub fn forget(folder: &Path, sensor: u32) -> Result<(), Box<dyn Error>> {
    let _lock = lock_for(&folder.join(SENSORS_FILE))?;
    let mut forgotten = forgotten(folder)?;
    forgotten.insert(sensor);
    let lines: String = forgotten.iter().map(|sensor| format!("{sensor}\n")).collect();
    write_list(&folder.join(FORGOTTEN_FILE), &lines)?;

    let path = folder.join(SENSORS_FILE);
    if path.exists() {
        let list = read_list(&path)?;
        let start = format!("{sensor} ");
        let left = list.lines().filter(|line| !line.starts_with(&start));
        let left: String = left.map(|line| format!("{line}\n")).collect();
        write_list(&path, &left)?;
    }
    Ok(())
}

fn forgotten(folder: &Path) -> Result<BTreeSet<u32>, String> {
    let path = folder.join(FORGOTTEN_FILE);
    if !path.exists() {
        return Ok(BTreeSet::new());
    }
    let numbers: Option<BTreeSet<u32>> =
        read_list(&path)?.lines().map(|line| line.parse().ok()).collect();
    numbers.ok_or_else(|| named(&path, &"this is not a list of sensors"))
}

/// A seed that is not whole still makes keys, and they are not those of the fleet: `read_secret` refuses it.
pub fn read_fleet(folder: &Path) -> Result<ExtendedSecretKey, String> {
    let path = folder.join(SEED_FILE);
    let mut seed = read_secret(&path, "seed")?;
    let fleet = ExtendedSecretKey::from_seed(&seed);
    wipe(&mut seed);
    fleet.map_err(|error| named(&path, &error))
}

/// The list that the server holds. It has no secret.
pub fn read_public_keys(path: &Path) -> Result<HashMap<u32, PublicKey>, String> {
    let list = read_list(path)?;
    let keys: Option<HashMap<u32, PublicKey>> = list.lines().map(key_of_line).collect();
    let keys = keys.filter(|keys| !keys.is_empty());
    keys.ok_or_else(|| named(path, &"this is not a list of sensors"))
}

fn key_of_line(line: &str) -> Option<(u32, PublicKey)> {
    let (sensor, key) = line.split_once(' ')?;
    Some((sensor.parse().ok()?, PublicKey::from_bytes(&hex::decode(key).ok()?).ok()?))
}
