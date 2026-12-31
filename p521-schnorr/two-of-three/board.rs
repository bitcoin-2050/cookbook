//! A key that several people share (FROST): enough of them sign for all. The signature is checked as any other, with one public key.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::io::Write;
use std::num::NonZeroU16;
use std::path::Path;

use bitcoin2050_p521_schnorr::frost::{
    GROUP_HASH_BYTES, Group, KeyShare, PublicNonce, SECRET_SHARE_BYTES, SecretNonce, Session,
    SignatureShare, Signer, deal_share,
};
use bitcoin2050_p521_schnorr::{PublicKey, SIGNATURE_BYTES, SecretKey, wipe};
use bitcoin2050_primitives::hex;

use crate::files::{Readers, named, read, refuse_if_others_read, write_new, write_new_folder};
use crate::keys::{fresh_bytes, random_key, write_public_key};
use crate::meeting::{Meeting, Members};
use crate::paper::Paper;
use crate::signing::text_to_sign;

/// What each member keeps in a folder of their own.
pub const SHARE: &str = "share";
pub const GROUP: &str = "group";
pub const PUBLIC_KEY: &str = "key.public";

/// Deals a share to each of the people, `needed` of whom sign. Whoever runs this has the whole key for a moment.
pub fn deal(members: &Members, needed: usize, folder: &Path) -> Result<(), Box<dyn Error>> {
    refuse_a_bad_number(needed, members.people.len())?;
    // As many random keys as people who must sign. The first one is the key of the group.
    let dealer_keys: Vec<SecretKey> =
        (0..needed).map(|_| random_key()).collect::<Result<_, _>>()?;
    let commitment: Vec<PublicKey> = dealer_keys.iter().map(|key| *key.public_key()).collect();
    let group = Group::from_commitment(&commitment)?;

    write_new_folder(folder, |folder| {
        for name in members.names() {
            let member = number_of(members, name)?;
            let mut secret = [0; SECRET_SHARE_BYTES];
            let dealt = deal_share(&mut secret, &dealer_keys, member)
                .map_err(Box::from)
                .and_then(|()| Ok(KeyShare::accept(&group, member, &secret)?))
                .and_then(|share| write_member(&folder.join(name), &share, &commitment));
            wipe(&mut secret);
            dealt?;
            write_public_key(&folder.join(name).join(PUBLIC_KEY), group.public_key())?;
        }
        Ok(())
    })
}

pub fn refuse_a_bad_number(needed: usize, count: usize) -> Result<(), String> {
    if needed < 2 || needed > count {
        return Err(format!("{needed} of {count} people: from 2 to all of them must sign"));
    }
    Ok(())
}

/// The number that a member has in the group: their place in the order of the names, on the day when the key is made.
pub fn number_of(members: &Members, name: &str) -> Result<NonZeroU16, String> {
    NonZeroU16::new(members.number_of(name)?).ok_or_else(|| "members are counted from 1".to_owned())
}

/// The signature of the group, made with those who are at the meeting.
pub fn sign_for_all(
    meeting: &mut Meeting<'_>,
    member: &Member,
    paper: &Paper<'_>,
) -> Result<[u8; SIGNATURE_BYTES], Box<dyn Error>> {
    // Everybody has a share of the same key.
    meeting.agree_on("key", hex::encode(&member.group_hash()?).as_bytes())?;
    let group = Group::from_commitment(&member.commitment)?;
    let to_sign = text_to_sign(paper.text);

    // It stays in memory, on purpose: used twice, it would give the share away.
    let mut my_nonce = SecretNonce::generate(&member.share, &mut fresh_bytes()?)?;
    let me =
        [&member.share.identifier().get().to_be_bytes()[..], &my_nonce.public_nonce().to_bytes()];
    let me = me.concat();
    let heard = meeting.exchange("nonce", |_| Ok(me.clone()))?;
    let mut signers = Vec::new();
    for one in &heard {
        let (number, nonce) = one.bytes.split_at_checked(2).ok_or("a nonce is too short")?;
        let number = NonZeroU16::new(u16::from_be_bytes(number.try_into()?));
        let nonce = nonce.try_into().map_err(|_| format!("{} did not send a nonce", one.name))?;
        let public_nonce = PublicNonce::from_bytes(nonce);
        let identifier = number.ok_or_else(|| format!("{} has no number", one.name))?;
        signers.push((one.name.as_str(), Signer { identifier, public_nonce }));
    }
    // The order of the numbers, the same for all.
    signers.sort_by_key(|(_, signer)| signer.identifier);
    if signers.windows(2).any(|pair| pair[0].1.identifier == pair[1].1.identifier) {
        return Err("two of you have the same share: each needs their own".into());
    }
    let (names, signers): (Vec<&str>, Vec<Signer>) = signers.into_iter().unzip();
    let session = Session::start(&group, &signers, &to_sign)?;

    let mine = session.sign_share(&mut my_nonce, &member.share)?.to_bytes().to_vec();
    paper.my_part_leaves(meeting)?;
    let heard = meeting.exchange("share", |_| Ok(mine.clone()))?;
    let mut shares = Vec::new();
    for (place, name) in names.iter().enumerate() {
        let theirs = heard.iter().find(|one| one.name == *name).ok_or("a share is missing")?;
        let share = SignatureShare::from_bytes(theirs.exactly()?);
        let verdict = session.verify_share(place, &share);
        verdict.map_err(|_| format!("the share of {name} is false: sign without them"))?;
        shares.push(share);
    }
    Ok(session.combine(&shares)?)
}

/// A share of the key, and the group that it is a share of.
pub struct Member {
    share: KeyShare,
    commitment: Vec<PublicKey>,
}

impl Member {
    /// Reads the folder of a member. A share that was damaged, or that is of another group, is refused.
    pub fn read(folder: &Path) -> Result<Self, Box<dyn Error>> {
        let group_file = folder.join(GROUP);
        let lines = String::from_utf8_lossy(&read(&group_file)?).into_owned();
        let keys = lines.lines().map(|line| PublicKey::from_bytes(&hex::decode(line).ok()?).ok());
        let commitment: Option<Vec<PublicKey>> = keys.collect();
        let commitment = commitment.ok_or_else(|| named(&group_file, &"this is not a group"))?;
        let group =
            Group::from_commitment(&commitment).map_err(|error| named(&group_file, &error))?;

        let share_file = folder.join(SHARE);
        refuse_if_others_read(&share_file, SHARE)?;
        let mut line = read(&share_file)?;
        let share = share_of(&line, &group);
        wipe(&mut line);
        Ok(Self { share: share.map_err(|error| named(&share_file, &error))?, commitment })
    }

    /// The key of the group: it checks what enough of the members sign.
    pub fn public_key(&self) -> &PublicKey {
        &self.commitment[0]
    }

    /// The same for all the members of a group, and for no other group.
    pub fn group_hash(&self) -> Result<[u8; GROUP_HASH_BYTES], Box<dyn Error>> {
        Ok(Group::from_commitment(&self.commitment)?.hash())
    }

    /// How many must sign.
    pub fn needed(&self) -> usize {
        self.commitment.len()
    }
}

fn share_of(line: &[u8], group: &Group<'_>) -> Result<KeyShare, Box<dyn Error>> {
    let not_a_share = "this is not a share";
    let (number, digits) = str::from_utf8(line)?.trim().split_once(' ').ok_or(not_a_share)?;
    let mut bytes = hex::decode(digits).map_err(|_| not_a_share)?;
    let number: Option<NonZeroU16> = number.parse().ok();
    let secret: Result<&[u8; SECRET_SHARE_BYTES], _> = bytes.as_slice().try_into();
    let share = match (number, secret) {
        (Some(number), Ok(secret)) => KeyShare::accept(group, number, secret).map_err(Into::into),
        _ => Err(not_a_share.into()),
    };
    wipe(&mut bytes);
    share
}

/// The folder of one member, whole or not there. Whoever has the file `share` signs as this member: only its owner reads it.
pub fn write_member(
    folder: &Path,
    share: &KeyShare,
    commitment: &[PublicKey],
) -> Result<(), Box<dyn Error>> {
    write_new_folder(folder, |folder| {
        let lines: String =
            commitment.iter().map(|key| format!("{}\n", hex::encode(&key.to_bytes()))).collect();
        write_new(&folder.join(GROUP), Readers::Everybody, |file| {
            file.write_all(lines.as_bytes())
        })?;

        let mut secret = [0; SECRET_SHARE_BYTES];
        share.write_secret(&mut secret)?;
        let mut line = format!("{} {}\n", share.identifier(), hex::encode(&secret)).into_bytes();
        wipe(&mut secret);
        let written =
            write_new(&folder.join(SHARE), Readers::OwnerOnly, |file| file.write_all(&line));
        wipe(&mut line);
        Ok(written?)
    })
}
