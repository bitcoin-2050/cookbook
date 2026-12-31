//! What one member of the group asks for: to sign this text with these others.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeSet;
use std::error::Error;
use std::path::Path;

use crate::board::{Member, sign_for_all};
use crate::keys::read_secret_key;
use crate::meeting::{Meeting, Members, Patience};
use crate::paper::Paper;

/// Two programs with another purpose never talk to each other. Write your own.
pub const PURPOSE: &str = "two-of-three v3";

/// What one member asks for.
pub struct Order<'order> {
    pub secret: &'order Path,
    pub people: &'order Path,
    pub share: &'order Path,
    pub text: &'order str,
    pub signature: &'order Path,
    /// The others who sign.
    pub with: Vec<&'order str>,
}

impl Order<'_> {
    /// With those who are named, at the same time as they do. The answer is for you to read.
    pub fn sign(&self, patience: Patience, told: &dyn Fn(&str)) -> Result<String, Box<dyn Error>> {
        // What is wrong here is seen now, and not once the others are there.
        let member = Member::read(self.share)?;
        let mut paper = Paper::open(self.text, *member.public_key(), self.signature)?;
        let members = Members::read(self.people)?;
        let me = members.name_of(read_secret_key(self.secret)?.public_key())?;
        // A name written twice is one person.
        let others: BTreeSet<&str> = self.with.iter().copied().filter(|name| *name != me).collect();
        if others.len() + 1 < member.needed() {
            return Err(format!("{} of you must sign: name the others", member.needed()).into());
        }
        if let Some(line) = paper.what_is_there() {
            told(&line);
        }
        let gathered = Meeting::gather(PURPOSE, self.secret, &members, &self.with, patience, told);
        let ended = gathered.and_then(|meeting| {
            paper.sign_in(meeting, |meeting, paper| sign_for_all(meeting, &member, paper))
        });
        paper.outcome(ended, &Vec::from_iter(others).join(" and "))
    }
}
