//! An order for a medicine that two doctors must sign. Each signs alone, when they can: nobody waits for the other. The whole slip is a
//! short text, that fits in a printed code.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use bitcoin2050_p521_schnorr::{PublicKey, SIGNATURE_BYTES, SecretKey};
use bitcoin2050_primitives::hex;

use crate::clock::{seconds_of, written};
use crate::files::named;
use crate::keys::read_public_key;
use crate::signing::{refuse_an_unclear_text, sign};

/// The first line, signed with the others: a signature of an order is worth nothing on another paper. Write the name of your hospital.
const FIRST_LINE: &str = "ward order v1, my-hospital";
const SIGNED: &str = "signed";
const PUBLIC_KEY: &str = "public";
const FIELDS: [&str; 5] = ["number", "pharmacy", "patient", "until", "give"];
/// How many doctors must sign.
const NEEDED: usize = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    /// Never twice the same.
    pub number: String,
    /// The one pharmacy that may deliver it: two of them cannot, even without a network to ask each other.
    pub pharmacy: String,
    pub patient: String,
    /// It is refused from then on.
    pub until_seconds: u64,
    pub give: String,
}

impl Order {
    /// What each doctor signs, to the letter.
    fn text(&self) -> String {
        let until = written(self.until_seconds);
        let values = [&self.number, &self.pharmacy, &self.patient, &until, &self.give];
        let lines = FIELDS.iter().zip(values).map(|(field, value)| format!("{field}: {value}\n"));
        format!("{FIRST_LINE}\n{}", lines.collect::<String>())
    }

    fn check(&self) -> Result<(), String> {
        for value in [&self.number, &self.pharmacy, &self.patient, &self.give] {
            refuse_an_unclear_text(value).map_err(|why| format!("{value:?}: {why}"))?;
        }
        Ok(())
    }
}

/// An order, and the signatures that it has so far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slip {
    pub order: Order,
    signatures: Vec<(String, Vec<u8>)>,
}

impl Slip {
    pub fn new(order: Order) -> Result<Self, String> {
        order.check()?;
        Ok(Self { order, signatures: Vec::new() })
    }

    pub fn text(&self) -> String {
        let line = |(name, signature): &(String, Vec<u8>)| {
            format!("{SIGNED}: {name} {}\n", hex::encode(signature))
        };
        self.order.text() + &self.signatures.iter().map(line).collect::<String>()
    }

    /// Reads what `text` wrote, and nothing else: a slip has one way to be written. A mail or a scanner may change the ends of its lines, and
    /// take the last one away: they come back as they were.
    pub fn read(text: &str) -> Result<Self, String> {
        let text = &format!("{}\n", text.replace("\r\n", "\n").trim_end_matches('\n'));
        let mut lines = text.lines();
        if lines.next() != Some(FIRST_LINE) {
            return Err("this is no order of this hospital".to_owned());
        }
        let mut value = |field: &str| {
            let line = lines.next().and_then(|line| line.strip_prefix(field)?.strip_prefix(": "));
            line.map(str::to_owned).ok_or_else(|| format!("the line `{field}` is not in its place"))
        };
        let [number, pharmacy, patient, until, give] = FIELDS;
        let order = Order {
            number: value(number)?,
            pharmacy: value(pharmacy)?,
            patient: value(patient)?,
            until_seconds: seconds_of(&value(until)?)?,
            give: value(give)?,
        };
        let mut slip = Self::new(order)?;
        for line in lines {
            let words = line.strip_prefix(SIGNED).and_then(|rest| rest.strip_prefix(": "));
            let signature = words.and_then(|words| words.split_once(' '));
            let signature = signature
                .and_then(|(name, digits)| Some((name.to_owned(), hex::decode(digits).ok()?)));
            slip.signatures.push(signature.ok_or("a line after the order is no signature")?);
        }
        if slip.text() != *text {
            return Err("it is not written as this program writes it".to_owned());
        }
        Ok(slip)
    }

    /// What a slip is known by: its number, and each of its signatures.
    pub fn marks(&self) -> Vec<String> {
        let signatures = self.signatures.iter().map(|(_, signature)| hex::encode(signature));
        std::iter::once(self.order.number.clone()).chain(signatures).collect()
    }

    /// Whether enough signatures are there from their first byte to their last: a slip that was cut in one of them can still be read.
    pub fn has_whole_signatures(&self) -> bool {
        let whole = self.signatures.iter().filter(|(_, bytes)| bytes.len() == SIGNATURE_BYTES);
        whole.count() == self.signatures.len() && self.signatures.len() >= NEEDED
    }

    /// The doctor has read the order on their own screen: this is what they sign.
    pub fn sign(&mut self, doctor: &str, key: &SecretKey) -> Result<(), String> {
        if self.signatures.iter().any(|(name, _)| name == doctor) {
            return Err(format!("{doctor} has signed it already, and another doctor is needed"));
        }
        let signature =
            sign(key, self.order.text().as_bytes()).map_err(|error| error.to_string())?;
        self.signatures.push((doctor.to_owned(), signature.to_vec()));
        Ok(())
    }
}

/// The doctors who may sign, by the files of their public keys: `ana.public`.
pub struct Doctors(BTreeMap<String, PublicKey>);

impl Doctors {
    pub fn in_folder(folder: &Path) -> Result<Self, String> {
        let mut doctors: BTreeMap<String, PublicKey> = BTreeMap::new();
        for entry in fs::read_dir(folder).map_err(|error| named(folder, &error))? {
            let path = entry.map_err(|error| named(folder, &error))?.path();
            let name = path.file_stem().and_then(|name| name.to_str()).map(str::to_owned);
            let Some(name) = name.filter(|_| path.extension().is_some_and(|end| end == PUBLIC_KEY))
            else {
                continue;
            };
            let key = read_public_key(&path)?;
            if let Some((other, _)) = doctors.iter().find(|(_, known)| **known == key) {
                return Err(named(
                    &path,
                    &format!("this is the key of {other}: one doctor would be two"),
                ));
            }
            doctors.insert(name, key);
        }
        Ok(Self(doctors))
    }

    /// Who signed this order. An error unless two of these doctors did, each with their own key.
    pub fn approve(&self, slip: &Slip) -> Result<Vec<String>, String> {
        let signed = slip.order.text();
        let mut approved: Vec<String> = Vec::new();
        for (name, signature) in &slip.signatures {
            let key =
                self.0.get(name).ok_or_else(|| format!("{name} is no doctor of this list"))?;
            key.verify(signed.as_bytes(), signature)
                .map_err(|_| format!("{name} did not sign this order as it is written here"))?;
            if !approved.contains(name) {
                approved.push(name.clone());
            }
        }
        if approved.len() < NEEDED {
            return Err(format!("{NEEDED} doctors must sign it, and {} did", approved.len()));
        }
        Ok(approved)
    }
}
