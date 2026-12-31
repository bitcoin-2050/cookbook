//! One signature made by several people, each with their own key at home (MuSig2). It is checked as any other, with one public key.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::path::Path;

use bitcoin2050_p521_schnorr::musig2::{
    Group, NoncePurpose, PublicNonce, SecretNonce, Session, SignatureShare, sort_keys,
};
use bitcoin2050_p521_schnorr::{PublicKey, SIGNATURE_BYTES, SecretKey};

use crate::files::{refuse_if_there, with_ending};
use crate::keys::{fresh_bytes, read_public_key, read_secret_key, write_public_key};
use crate::meeting::{Heard, Meeting, Members, Patience};
use crate::paper::Paper;
use crate::signing::text_to_sign;

/// Two programs with another purpose never talk to each other. Write your own.
pub const PURPOSE: &str = "sign-together v3";

/// Signs this text with all the people of the folder, each at their own computer. `<result>.public` is the joint key, and `<result>.signature` the
/// signature. The answer is for you to read.
pub fn sign(
    secret: &Path,
    people: &Path,
    text: &str,
    result: &Path,
    patience: Patience,
    told: &dyn Fn(&str),
) -> Result<String, Box<dyn Error>> {
    let (public, signature) = (with_ending(result, ".public"), with_ending(result, ".signature"));
    let (my_key, members) = (read_secret_key(secret)?, Members::read(people)?);
    let me = members.name_of(my_key.public_key())?;
    let key = joint_key(&members)?;
    // What is there already is seen now, and not once the others have signed.
    if let Err(refusal) = refuse_if_there(&public) {
        read_public_key(&public).ok().filter(|there| *there == key).ok_or(refusal)?;
    }
    let mut paper = Paper::open(text, key, &signature)?;
    if let Some(line) = paper.what_is_there() {
        told(&line);
        write_public_key_once(&public, &key)?;
    }

    let names = members.names();
    let gathered = Meeting::gather(PURPOSE, secret, &members, &names, patience, told);
    let ended = gathered.and_then(|meeting| {
        paper.sign_in(meeting, |meeting, paper| sign_together(meeting, &members, &my_key, paper))
    });
    if paper.is_signed() {
        write_public_key_once(&public, &key)?;
    }
    let others: Vec<&str> = names.iter().copied().filter(|name| *name != me).collect();
    paper.outcome(ended, &others.join(" and "))
}

/// The power may have gone off between the signature and this file.
fn write_public_key_once(path: &Path, key: &PublicKey) -> Result<(), String> {
    if path.exists() { Ok(()) } else { write_public_key(path, key) }
}

/// The key that stands for all the people of the folder.
pub fn joint_key(members: &Members) -> Result<PublicKey, Box<dyn Error>> {
    Ok(*Group::from_keys(&sorted_keys(members))?.public_key())
}

/// Sorted, so that everybody builds the same joint key.
fn sorted_keys(members: &Members) -> Vec<PublicKey> {
    let mut keys: Vec<PublicKey> = members.people.iter().map(|person| person.key).collect();
    sort_keys(&mut keys);
    keys
}

/// Everybody of the folder signs, or there is no signature.
pub fn sign_together(
    meeting: &mut Meeting<'_>,
    members: &Members,
    my_key: &SecretKey,
    paper: &Paper<'_>,
) -> Result<[u8; SIGNATURE_BYTES], Box<dyn Error>> {
    let (keys, to_sign) = (sorted_keys(members), text_to_sign(paper.text));
    let group = Group::from_keys(&keys)?;
    let purpose = NoncePurpose::Message { group: &group, message: &to_sign };
    // It stays in memory, on purpose: used twice, it would give the key away.
    let mut my_nonce = SecretNonce::generate(my_key, purpose, &mut fresh_bytes()?)?;

    let nonce = my_nonce.public_nonce().to_bytes().to_vec();
    let nonces = meeting.exchange("nonce", |_| Ok(nonce.clone()))?;
    let nonces = in_the_order_of(&keys, members, &nonces, |heard| {
        Ok(PublicNonce::from_bytes(heard.exactly()?))
    })?;
    let session = Session::start(&group, &nonces, &to_sign)?;

    let share = session.sign_share(&mut my_nonce, my_key)?.to_bytes().to_vec();
    paper.my_part_leaves(meeting)?;
    let shares = meeting.exchange("share", |_| Ok(share.clone()))?;
    let shares = in_the_order_of(&keys, members, &shares, |heard| {
        Ok(SignatureShare::from_bytes(heard.exactly()?))
    })?;
    // The text and the keys are the same for all: whoever sent a false share did it on purpose.
    for (place, share) in shares.iter().enumerate() {
        let name = members.name_of(&keys[place])?;
        session.verify_share(place, share).map_err(|_| format!("the share of {name} is false"))?;
    }
    Ok(session.combine(&shares)?)
}

/// What came is in the order of the names, and the crate wants it in that of the keys.
fn in_the_order_of<Part>(
    keys: &[PublicKey],
    members: &Members,
    heard: &[Heard],
    read: impl Fn(&Heard) -> Result<Part, Box<dyn Error>>,
) -> Result<Vec<Part>, Box<dyn Error>> {
    let mut parts = Vec::new();
    for key in keys {
        let name = members.name_of(key)?;
        let of_this_key = heard.iter().find(|heard| heard.name == name);
        parts.push(read(of_this_key.ok_or_else(|| format!("{name} said nothing"))?)?);
    }
    Ok(parts)
}
