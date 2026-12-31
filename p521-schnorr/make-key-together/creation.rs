//! A key that several people make together: each has a share of it, and nobody ever has it whole, not even for a moment.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fmt::{self, Display};
use std::fs;
use std::path::Path;

use bitcoin2050_p521_schnorr::frost::{
    Contribution, Creation, CreationTerms, SECRET_SHARE_BYTES, deal_share,
};
use bitcoin2050_p521_schnorr::{PUBLIC_KEY_BYTES, PublicKey, SIGNATURE_BYTES, SecretKey, wipe};
use bitcoin2050_primitives::{Sha256, hex};

use crate::board::{Member, PUBLIC_KEY, number_of, refuse_a_bad_number, write_member};
use crate::files::{named, refuse_if_there, with_ending};
use crate::keys::{fresh_bytes, random_key, write_public_key};
use crate::meeting::{Heard, Meeting, Members, Patience};

/// Two programs with another purpose never talk to each other. Write your own.
pub const PURPOSE: &str = "make-key-together v3";
/// What is told at the moment from which the others may use the key.
pub const SHARE_KEPT: &str = "your share is on your disk: from now on, the others may use the key";

/// Makes a key with all the people of the folder, each at their own computer, `needed` of whom will sign. My share is in `folder` at the end. The answer is
/// for you to read.
pub fn make(
    secret: &Path,
    people: &Path,
    needed: usize,
    folder: &Path,
    patience: Patience,
    told: &dyn Fn(&str),
) -> Result<String, Box<dyn Error>> {
    // What is wrong here is seen now, and not once the others are there. A share of the last time, when the line was cut, is not wrong.
    if let Err(refusal) = refuse_if_there(folder) {
        Member::read(folder).ok().filter(|member| member.needed() == needed).ok_or(refusal)?;
    }
    if folder.join(PUBLIC_KEY).exists() {
        told(&format!("{}: this key is good. We call the others, to tell them", folder.display()));
    }
    let members = Members::read(people)?;
    refuse_a_bad_number(needed, members.people.len())?;
    let gathered = Meeting::gather(PURPOSE, secret, &members, &members.names(), patience, told);
    let ended = gathered.and_then(|meeting| make_key_together(meeting, &members, needed, folder));
    let told = outcome(ended, folder)?;
    Ok(format!("{told}. {needed} of {} sign", members.names().join(", ")))
}

/// Everybody of the folder must be at the meeting. My share is in `folder` at the end, with `key.public` once all have theirs.
pub fn make_key_together(
    meeting: Meeting<'_>,
    members: &Members,
    needed: usize,
    folder: &Path,
) -> Result<(), Box<dyn Error>> {
    refuse_a_bad_number(needed, members.people.len())?;
    let number = format!("{needed} of {}", members.people.len());
    meeting.until_done(|meeting| {
        meeting.agree_on("number", number.as_bytes())?;
        if !have_all_a_share(meeting, folder)? {
            create(meeting, members, needed, folder)?;
        }
        // The key is good once all have their share on their disk: its public side comes last.
        meeting.tell(SHARE_KEPT);
        meeting.exchange("finished", |_| Ok(Vec::new()))?;
        let public_key = folder.join(PUBLIC_KEY);
        if !public_key.exists() {
            write_public_key(&public_key, Member::read(folder)?.public_key())?;
        }
        // Nobody leaves before all know that it is good.
        meeting.exchange("good", |_| Ok(Vec::new()))?;
        Ok(())
    })
}

/// The folders do not go together: nothing was done.
#[derive(Debug)]
struct AnotherKey(String);

impl Display for AnotherKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Error for AnotherKey {}

/// What there is to say when the meeting is over: whether the key is good, and what to do if we do not know.
pub fn outcome(ended: Result<(), Box<dyn Error>>, folder: &Path) -> Result<String, Box<dyn Error>> {
    let share = format!("{}: your share", folder.display());
    match ended {
        Ok(()) => Ok(format!("{share}, and all have theirs")),
        Err(why) if why.is::<AnotherKey>() => Err(why),
        Err(why) if folder.join(PUBLIC_KEY).exists() => Ok(format!(
            "{share}, and the key is good. {why}: the others may not know it yet. If they ask, run this again, all of you"
        )),
        Err(why) if folder.exists() => Err(format!(
            "{why}. Do not use this key yet: somebody may miss a share. Keep yours: somebody may use the key. Run this again, all of you"
        )
        .into()),
        Err(why) => Err(why),
    }
}

/// The line may have been cut the last time, when some had their share and others not.
fn have_all_a_share(meeting: &mut Meeting<'_>, folder: &Path) -> Result<bool, Box<dyn Error>> {
    // Nothing, or whether I know that the key is good, then what stands for it.
    let mut mine = Vec::new();
    if folder.exists() {
        mine.push(u8::from(folder.join(PUBLIC_KEY).exists()));
        mine.extend(Member::read(folder)?.group_hash()?);
    }
    let heard = meeting.exchange("have", |_| Ok(mine.clone()))?;
    let (without, with): (Vec<&Heard>, Vec<&Heard>) =
        heard.iter().partition(|one| one.bytes.is_empty());
    let Some(first) = with.first() else { return Ok(false) };
    if let Some(other) = with.iter().find(|one| one.bytes[1..] != first.bytes[1..]) {
        let (first, other) = (&first.name, &other.name);
        let words = format!("{first} and {other} have shares of two keys: take new folders");
        return Err(AnotherKey(words).into());
    }
    let Some(missing) = without.first() else { return Ok(true) };
    if let Some(one) = with.iter().find(|one| one.bytes[0] == 1) {
        let (one, missing) = (&one.name, &missing.name);
        let words = format!("{one} has a key that is good, and {missing} has no share of it there");
        return Err(AnotherKey(format!("{words}. For another key, take new folders")).into());
    }
    // Nobody can have used this key. All make another one, and a share is never erased by a program.
    if let Some(hash) = mine.get(1..5) {
        let aside = with_ending(folder, &format!(".unused-{}", hex::encode(hash)));
        fs::rename(folder, &aside).map_err(|error| named(folder, &error))?;
        meeting.tell(&format!("{}: a share of a key that was never finished", aside.display()));
    }
    Ok(false)
}

/// Each draws keys of their own, and gives a part of them to each of the others: my share is in `folder` at the end.
fn create(
    meeting: &mut Meeting<'_>,
    members: &Members,
    needed: usize,
    folder: &Path,
) -> Result<(), Box<dyn Error>> {
    let me = number_of(members, meeting.me())?;

    // 1. A number that no other creation has: each brings a part of it.
    let my_part: [u8; 32] = fresh_bytes()?;
    let mut context = Sha256::new();
    for part in meeting.exchange("part", |_| Ok(my_part.to_vec()))? {
        context.update(&part.exactly::<32>()?);
    }
    let terms = CreationTerms {
        context: context.finalize(),
        threshold: needed,
        member_count: members.people.len(),
    };

    // 2. Each draws keys of their own, says the public ones, and proves to have the first.
    let my_keys: Vec<SecretKey> = (0..needed).map(|_| random_key()).collect::<Result<_, _>>()?;
    let mut contribution = Vec::new();
    for key in &my_keys {
        contribution.extend(key.public_key().to_bytes());
    }
    contribution.extend(terms.prove_possession(me, &my_keys, &fresh_bytes()?)?);
    let heard = meeting.exchange("keys", |_| Ok(contribution.clone()))?;
    let received: Vec<Received> =
        heard.iter().map(|one| Received::read(one, needed)).collect::<Result<_, _>>()?;
    let contributions: Vec<Contribution<'_>> = received
        .iter()
        .map(|one| Contribution { commitment: &one.commitment, possession_proof: one.proof })
        .collect();

    // 3. Each checks what the others proved, and all compare what they heard: nobody told two of us two different things.
    let mut commitment = vec![*my_keys[0].public_key(); needed];
    let creation = Creation::start(&terms, &contributions, &mut commitment)?;
    let transcript = creation.transcript();
    let mut transcripts = Vec::new();
    for heard in meeting.exchange("transcript", |_| Ok(transcript.to_vec()))? {
        transcripts.push(heard.exactly()?);
        if transcripts.last() != Some(&transcript) {
            return Err(format!("{} heard something else: start again", heard.name).into());
        }
    }

    // 4. Each deals a part of their own keys to each of the others, over the call that only these two read.
    let dealt = meeting.exchange("secret", |name| {
        let mut part = [0; SECRET_SHARE_BYTES];
        deal_share(&mut part, &my_keys, number_of(members, name)?)?;
        let bytes = part.to_vec();
        wipe(&mut part);
        Ok(bytes)
    })?;
    drop(my_keys);
    let mut parts = Vec::new();
    for mut one in dealt {
        parts.push(one.exactly::<SECRET_SHARE_BYTES>()?);
        wipe(&mut one.bytes);
    }

    // 5. What I received adds up to my share of the key.
    let mut my_share = None;
    let finished = creation.finish_into(&mut my_share, me, &parts, &transcripts);
    for part in &mut parts {
        wipe(part);
    }
    finished?;
    write_member(folder, &my_share.ok_or("the creation gave no share")?, &commitment)
}

/// What a member says of the keys that they drew.
struct Received {
    commitment: Vec<PublicKey>,
    proof: [u8; SIGNATURE_BYTES],
}

impl Received {
    fn read(heard: &Heard, needed: usize) -> Result<Self, Box<dyn Error>> {
        let refused = || format!("{} did not say their keys", heard.name);
        let parts = heard.bytes.split_at_checked(needed * PUBLIC_KEY_BYTES);
        let (keys, proof) = parts.ok_or_else(refused)?;
        let mut commitment = Vec::new();
        for key in keys.chunks(PUBLIC_KEY_BYTES) {
            commitment.push(PublicKey::from_bytes(key).map_err(|_| refused())?);
        }
        Ok(Self { commitment, proof: proof.try_into().map_err(|_| refused())? })
    }
}
