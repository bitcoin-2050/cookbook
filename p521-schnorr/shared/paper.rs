//! A text that several people sign with one signature, and what the disk of this one keeps of it.
//!
//! Each gives their part, and whoever has the parts of all has the signature. The last parts travel at the same time, so if the line is cut
//! there, one may have the signature and the other not: no order of the messages avoids it. This is what is done about it. Before my part
//! leaves, my disk says so. Whoever has the signature gives it to the others as soon as they are back. And nobody is told that nothing
//! is signed when something may be.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_p521_schnorr::{PublicKey, SIGNATURE_BYTES};

use crate::files::{Readers, named, refuse_if_there, with_ending, write_new};
use crate::meeting::Meeting;
use crate::signing::{
    check, read_signature, refuse_an_unclear_text, text_to_sign, write_signature,
};

/// What is told at the moment from which there may be a signature.
pub const PART_GIVEN: &str = "you give your part: from now on, the others may have the signature";

pub struct Paper<'paper> {
    pub text: &'paper str,
    /// The key that checks the signature.
    key: PublicKey,
    /// Where the signature goes.
    file: &'paper Path,
    signature: Option<Vec<u8>>,
}

impl<'paper> Paper<'paper> {
    /// Finds what is there from the last time: the signature, or a part that was given.
    pub fn open(text: &'paper str, key: PublicKey, file: &'paper Path) -> Result<Self, String> {
        refuse_an_unclear_text(text)?;
        let mut paper = Self { text, key, file, signature: None };
        if let Err(refusal) = refuse_if_there(file) {
            // The signature of this text? Then somebody may still need it from us.
            check(&key, &text_to_sign(text), file).map_err(|_| refusal)?;
            paper.signature = Some(read_signature(file)?);
        }
        match fs::read(paper.part_given()) {
            Ok(given) if given != text.as_bytes() => {
                let given = String::from_utf8_lossy(&given);
                let advice = "the others may have its signature. Finish it first, or take another name for this one";
                Err(named(
                    &paper.part_given(),
                    &format!("you gave your part for {given:?}, and {advice}"),
                ))
            }
            Err(error) if error.kind() != ErrorKind::NotFound => {
                Err(named(&paper.part_given(), &error))
            }
            _ => Ok(paper),
        }
    }

    /// This file holds the text, from the moment when my part leaves until I have the signature.
    fn part_given(&self) -> PathBuf {
        with_ending(self.file, ".given")
    }

    /// To tell before the others are called: somebody who runs the program twice by mistake knows what it waits for.
    pub fn what_is_there(&self) -> Option<String> {
        let file = self.file.display();
        let is_there = format!("{file} is there already. We call the others, to give it to them");
        self.is_signed().then_some(is_there)
    }

    pub fn is_signed(&self) -> bool {
        self.signature.is_some()
    }

    /// Until all have the signature. `make` makes it when nobody has it yet, and calls `my_part_leaves` just before it does.
    pub fn sign_in(
        &mut self,
        meeting: Meeting<'_>,
        make: impl Fn(&mut Meeting<'_>, &Self) -> Result<[u8; SIGNATURE_BYTES], Box<dyn Error>>,
    ) -> Result<(), Box<dyn Error>> {
        meeting.until_done(|meeting| {
            // Nobody signs before all have read the same text.
            meeting.agree_on("text", self.text.as_bytes())?;
            let mine = self.signature.clone().unwrap_or_default();
            let heard = meeting.exchange("signature", |_| Ok(mine.clone()))?;
            let to_sign = text_to_sign(self.text);
            let is_good = |bytes: &Vec<u8>| self.key.verify(&to_sign, bytes).is_ok();
            let signature = match heard.into_iter().map(|one| one.bytes).find(is_good) {
                Some(signature) => signature,
                None => make(meeting, self)?.to_vec(),
            };
            self.keep(signature)?;
            meeting.tell(&format!("{}: signed. Waiting until all have it", self.file.display()));
            meeting.exchange("signed", |_| Ok(Vec::new()))?;
            Ok(())
        })
    }

    /// From here on, the others may have the signature without me. The disk knows it first: a power cut does not make me forget it.
    pub fn my_part_leaves(&self, meeting: &Meeting<'_>) -> Result<(), String> {
        let part_given = self.part_given();
        if !part_given.exists() {
            write_new(&part_given, Readers::OwnerOnly, |file| {
                file.write_all(self.text.as_bytes())
            })?;
        }
        meeting.tell(PART_GIVEN);
        Ok(())
    }

    fn keep(&mut self, signature: Vec<u8>) -> Result<(), String> {
        if self.signature.is_none() {
            write_signature(self.file, &signature)?;
            self.signature = Some(signature);
        }
        match fs::remove_file(self.part_given()) {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                Err(named(&self.part_given(), &error))
            }
            _ => Ok(()),
        }
    }

    /// What there is to say when the meeting is over: who has what, and what to do if somebody misses something. `others` are their names.
    pub fn outcome(
        &self,
        ended: Result<(), Box<dyn Error>>,
        others: &str,
    ) -> Result<String, Box<dyn Error>> {
        let file = self.file.display();
        match ended {
            Ok(()) => Ok(format!("{file}: signed, and {others} said that they have it too")),
            Err(why) if self.is_signed() => Ok(format!(
                "{file}: signed. {why}: send this file to {others}, who may not have it yet"
            )),
            Err(why) if self.part_given().exists() => Err(format!(
                "{why}. You gave your part: {others} may have the signature, and you do not. Count this text as signed, and run this again to get it"
            )
            .into()),
            Err(why) => Err(why),
        }
    }
}
