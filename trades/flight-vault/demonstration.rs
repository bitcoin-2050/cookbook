//! Three flights of a small airline, an inquiry twelve years later, and those who would rather that the vault said something else.

use std::fs;

use crate::clock::seconds_of;
use crate::recording::Recording;
use crate::signed_pages::page_file;
use crate::told;
use crate::vault::{Vault, open_extract};
use crate::workshop::Workshop;

pub const AIRLINE: &str = "heron-air";
pub const FLIGHTS: [(&str, &str); 3] = [
    ("aircraft-12_flight-1047", "2027-06-12 09:20"),
    ("aircraft-07_flight-2210", "2027-06-12 14:05"),
    ("aircraft-12_flight-1048", "2027-06-13 07:40"),
];

/// A climb, a cruise with some wind, a descent: a line each second.
pub fn recording(seconds: i64, cruise_ft: i64) -> Recording {
    let columns =
        ["altitude_ft", "speed_kt", "heading_deg", "pitch_tenths", "engine_1", "engine_2"];
    let second = |second: i64| {
        let to_the_end = seconds - 1 - second;
        let altitude = (second * 38).min(to_the_end * 30).min(cruise_ft) + second * 7 % 5;
        let speed = 140 + altitude / 100 + second * 13 % 7;
        let pitch = if second * 38 < cruise_ft { 75 } else { 21 } + second * 3 % 4;
        vec![
            altitude,
            speed,
            271 + second / 90 % 4,
            pitch,
            880 + second * 11 % 9,
            879 + second * 5 % 8,
        ]
    };
    Recording {
        columns: columns.map(str::to_owned).to_vec(),
        seconds: (0..seconds).map(second).collect(),
    }
}

pub fn three_flights(workshop: &Workshop, name: &str) -> Result<Vault, String> {
    let vault = Vault::at(&workshop.stage.at(name), AIRLINE);
    for ((flight, start), cruise_ft) in FLIGHTS.into_iter().zip([31_000, 33_000, 29_000]) {
        vault.add(flight, seconds_of(start)?, &recording(5_430, cruise_ft), &workshop.key)?;
    }
    Ok(vault)
}

pub fn play() -> Result<Vec<String>, String> {
    let workshop = Workshop::open("flight-vault")?;
    let vault = three_flights(&workshop, "vault")?;
    let public = workshop.public_key();
    let at = |name: &str| workshop.stage.at(name);
    let mut said = Vec::new();
    let mut show = |what: &str, outcome: String| {
        said.push(format!("{what}\n    {}", outcome.replace('\n', "\n    ")));
    };

    let csv_bytes = recording(5_430, 31_000).csv().len();
    let vault_bytes =
        fs::metadata(at("vault/000001.flight")).map_err(|error| error.to_string())?.len();
    show(
        "a flight of ninety minutes:",
        format!("{csv_bytes} bytes as a table, {vault_bytes} in the vault"),
    );
    let (flight, from) = (FLIGHTS[0].0, seconds_of("2027-06-12 09:41")?);
    let extract = vault.extract(flight, from, 10, &public)?;
    let answer = |extract: &str| {
        let opened = open_extract(extract, AIRLINE, &public);
        opened.map_or_else(|why| why, |minutes| told(&minutes, AIRLINE))
    };
    show("twelve years later, an inquiry asks for ten minutes:", answer(&extract));
    let other = vault.extract(FLIGHTS[2].0, seconds_of("2027-06-13 08:01")?, 10, &public)?;
    let (own_page, other_minutes) = (extract.split("\n\n").next(), other.split_once("\n\n"));
    let mixed = [own_page.unwrap_or(""), other_minutes.unwrap_or_default().1].join("\n\n");
    show("somebody puts the minutes of a quiet flight in their place:", answer(&mixed));

    let kept = vault.last_seal(&public)?;
    let inspected = |vault: &Vault| -> Result<String, String> {
        let (good, faults) = vault.inspect(&public, Some(&kept))?;
        Ok([vec![format!("{good} flights as recorded")], faults].concat().join("\n"))
    };
    show("the vault, with the last seal that the authority has:", inspected(&vault)?);
    let file = at("vault/000002.flight");
    let good = fs::read(&file).map_err(|error| error.to_string())?;
    let mut changed = good.clone();
    changed[good.len() / 2] ^= 1;
    fs::write(&file, changed).map_err(|error| error.to_string())?;
    show("one bit of the second flight changes:", inspected(&vault)?);
    fs::write(&file, good).map_err(|error| error.to_string())?;
    let last_month = Vault::at(&workshop.copy_pages("vault", "last-month", 1..=2)?, AIRLINE);
    for name in ["000001.flight", "000001.list", "000002.flight", "000002.list"] {
        let copied = fs::copy(at(&format!("vault/{name}")), at(&format!("last-month/{name}")));
        copied.map_err(|error| error.to_string())?;
    }
    show("the vault of the day before is put back:", inspected(&last_month)?);
    fs::remove_file(page_file(&at("vault"), 2)).map_err(|error| error.to_string())?;
    show("the second flight is taken away:", inspected(&vault)?);
    Ok(said)
}
