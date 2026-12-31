//! The headquarters: it seals a dossier, cuts it, and gives three copies of each piece to the posts. It checks them each night, makes again
//! what a post has lost from the copies of the others, and brings the dossier back from those that are left.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::fs::{File, TryLockError};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_primitives::{HmacSha256, Sha256, hex};
use bitcoin2050_private_line::{CallError, Caller, KnownPeer, Person};
use bitcoin2050_shrincs::SecretKey;
use chacha20poly1305::aead::Aead;
use chacha20poly1305::{ChaCha20Poly1305, Key, KeyInit, Nonce};

use crate::card::{Card, Digest, Salt, check_name};
use crate::counted::counted;
use crate::files::{Readers, named, open_lock, write_new};
use crate::post::{ask, keep};

pub const PIECE_BYTES: usize = 256 << 10;
pub const KEY_BYTES: usize = 32;
/// Any two posts may be lost: each piece is at three of them.
pub const COPIES: usize = 3;
const NONCE_BYTES: usize = 12;

/// Where a post is, and the key that it must answer with.
pub struct Address {
    pub address: String,
    pub post: Person,
}

/// A card that the posts gave back.
pub struct Found {
    pub card: Card,
    pub signed: String,
    /// The posts that could not say which card they have.
    pub lines: Vec<String>,
}

pub struct Headquarters {
    caller: Caller,
    posts: Vec<Address>,
    /// Beside the keys: one dossier leaves at a time.
    lock: PathBuf,
}

/// What became of the pieces at each post, and how many good copies the rarest piece has.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// What each post had lost and has again.
    pub mended: Vec<String>,
    /// What is wrong.
    pub lines: Vec<String>,
    pub fewest_copies: usize,
}

/// The posts that must have this piece, one after the other around the circle.
fn keepers(piece: usize, posts: usize) -> impl Iterator<Item = usize> {
    (0..COPIES).map(move |copy| (piece + copy) % posts)
}

impl Report {
    /// Any two posts may be lost.
    pub fn is_whole(&self) -> bool {
        self.lines.is_empty() && self.fewest_copies == COPIES
    }
}

impl Headquarters {
    /// `safe` is the folder of the keys, on a disk where this program may write.
    pub fn new(caller: Caller, posts: Vec<Address>, safe: &Path) -> Result<Self, String> {
        if posts.len() < COPIES {
            return Err(format!("{COPIES} posts at least: each piece is at {COPIES} of them"));
        }
        Ok(Self { caller, posts, lock: safe.join("lock") })
    }

    fn call(&self, place: usize) -> Result<KnownPeer, CallError> {
        let Address { address, post } = &self.posts[place];
        self.caller.call(address, post)
    }

    /// Calls every post at once. One that is down is told, and the others go on.
    fn call_all(&self, lines: &mut Vec<String>) -> Vec<Option<KnownPeer>> {
        let calls: Vec<_> = std::thread::scope(|scope| {
            let calls = (0..self.posts.len()).map(|place| scope.spawn(move || self.call(place)));
            let calls: Vec<_> = calls.collect();
            calls.into_iter().map(|call| call.join().unwrap_or(Err(CallError::Cut))).collect()
        });
        let named = self.posts.iter().zip(calls);
        let answered = named.map(|(Address { post, .. }, call)| match call {
            Ok(call) => Some(call),
            Err(why) => {
                lines.push(format!("{}: {why}", post.name));
                None
            }
        });
        answered.collect()
    }

    /// Seals a file and gives its pieces to the posts, then its signed card to each of them. Gives the card too: a copy of it outside the
    /// headquarters is worth having, and the posts have one. A number serves once: another dossier under it would take the place of the first.
    pub fn put_away(
        &self,
        file: &Path,
        (name, version): (&str, u32),
        sealing_key: &[u8; KEY_BYTES],
        signing_key: &SecretKey,
    ) -> Result<(String, Report), String> {
        check_name(name)?;
        let _alone = self.hold_the_lock()?;
        let mut content = File::open(file).map_err(|error| named(file, &error))?;
        let mut report = Report::default();
        let mut posts = self.call_all(&mut report.lines);
        let mut salt = Salt::default();
        getrandom::fill(&mut salt).map_err(|error| error.to_string())?;
        let mut card =
            Card { name: name.to_owned(), version, salt, size_bytes: 0, pieces: Vec::new() };
        if let Err(taken) = self.refuse_if_taken(&card.label(), &mut posts, &mut report.lines) {
            say_goodbye(posts);
            return Err(taken);
        }
        let cipher = cipher_of(sealing_key, &card);
        let mut copies = Vec::new();
        loop {
            let mut piece = Vec::new();
            let read = Read::by_ref(&mut content).take(PIECE_BYTES as u64).read_to_end(&mut piece);
            if read.map_err(|error| named(file, &error))? == 0 {
                break;
            }
            let number = card.pieces.len();
            card.size_bytes += piece.len() as u64;
            let sealed = seal(&cipher, &piece, number)?;
            card.pieces.push(Sha256::digest(&sealed));
            let label = format!("{} {number}", card.label());
            copies.push(0);
            for place in keepers(number, self.posts.len()) {
                if self
                    .tell(&mut posts, place, &mut report.lines, |post| keep(post, &label, &sealed))
                {
                    copies[number] += 1;
                }
            }
        }
        report.fewest_copies = copies.into_iter().min().unwrap_or(COPIES);
        if report.fewest_copies == 0 {
            // Without its card, the number stays free, and `find` gives the last dossier that is whole.
            say_goodbye(posts);
            return Err(format!(
                "some pieces are nowhere: too few posts answer. {}",
                report.lines.join("; ")
            ));
        }
        let signed = card.sign(signing_key)?;
        for place in 0..self.posts.len() {
            self.tell(&mut posts, place, &mut report.lines, |post| {
                keep(post, &card.label(), signed.as_bytes())
            });
        }
        say_goodbye(posts);
        Ok((signed, report))
    }

    /// Two dossiers that leave at once under one number would mix their pieces, and each of them would be told that all is well.
    fn hold_the_lock(&self) -> Result<File, String> {
        let lock = open_lock(&self.lock).map_err(|error| named(&self.lock, &error))?;
        lock.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => {
                named(&self.lock, &"another dossier leaves now: wait for it, then try again")
            }
            TryLockError::Error(error) => named(&self.lock, &error),
        })?;
        Ok(lock)
    }

    /// Before anything leaves. The card goes last, so a post without it has only what a call that was cut has left: the same number may be said
    /// again. A post that cannot say what it has is given nothing.
    fn refuse_if_taken(
        &self,
        label: &str,
        posts: &mut [Option<KnownPeer>],
        lines: &mut Vec<String>,
    ) -> Result<(), String> {
        for (place, line) in posts.iter_mut().enumerate() {
            let Some(post) = line else { continue };
            let name = &self.posts[place].post.name;
            match ask(post, "names", "") {
                Ok(names) if String::from_utf8_lossy(&names).lines().any(|one| one == label) => {
                    return Err(format!(
                        "{name} has {label} already: `find` gives its card back, and a new version takes the next number"
                    ));
                }
                Ok(_) => {}
                Err(why) => {
                    lines.push(format!("{name}: {why}"));
                    *line = None;
                }
            }
        }
        Ok(())
    }

    /// Says something to a post that is still there. A post whose line is cut is told once, and left alone.
    fn tell(
        &self,
        posts: &mut [Option<KnownPeer>],
        place: usize,
        lines: &mut Vec<String>,
        say: impl FnOnce(&mut KnownPeer) -> Result<(), CallError>,
    ) -> bool {
        let Some(post) = &mut posts[place] else { return false };
        let Err(why) = say(post) else { return true };
        lines.push(format!("{}: {why}", self.posts[place].post.name));
        if !matches!(why, CallError::Declined(_)) {
            posts[place] = None;
        }
        false
    }

    /// Asks each post what it has, and compares with the card. A post that has been taken can say what it likes: one piece of each, drawn at
    /// random, is brought back and looked at.
    pub fn check(&self, card: &Card) -> Result<Report, String> {
        let mut report = Report::default();
        let mut posts = self.call_all(&mut report.lines);
        let mut copies = vec![0; card.pieces.len()];
        for place in 0..self.posts.len() {
            let wanted = wanted_of(card, place, self.posts.len());
            let Some(post) = &mut posts[place] else { continue };
            let name = &self.posts[place].post.name;
            let good = match good_pieces(post, card, &wanted) {
                Ok(good) => good,
                Err(why) => {
                    report.lines.push(format!("{name}: {why}"));
                    continue;
                }
            };
            let bad = wanted.len() - good.len();
            if bad > 0 {
                let pieces = if wanted.len() == 1 { "piece" } else { "pieces" };
                report.lines.push(format!(
                    "{name}: {bad} of its {} {pieces} lost or damaged",
                    wanted.len()
                ));
            }
            if let Some(drawn) = draw(&good)? {
                let given = ask(post, "give", &format!("{} {drawn}", card.label()));
                if given.map(|piece| Sha256::digest(&piece)) != Ok(card.pieces[drawn]) {
                    report
                        .lines
                        .push(format!("{name}: IT LIES, piece {drawn} is not what it says"));
                    continue;
                }
            }
            for piece in good {
                copies[piece] += 1;
            }
        }
        say_goodbye(posts);
        report.fewest_copies = copies.into_iter().min().unwrap_or(COPIES);
        Ok(report)
    }

    /// Gives back to each post what it has lost, from the copies of the others. Nobody needs the key: the pieces travel sealed. A post that was silent
    /// when this dossier left may have another one under its number: that one stays.
    pub fn mend(
        &self,
        card: &Card,
        signed_card: &str,
        public_key: &[u8],
    ) -> Result<Report, String> {
        let mut report = Report::default();
        let mut posts = self.call_all(&mut report.lines);
        for place in 0..self.posts.len() {
            let wanted = wanted_of(card, place, self.posts.len());
            let Some(post) = &mut posts[place] else { continue };
            if has_another_dossier(post, &card.label(), signed_card, public_key) {
                let (name, label) = (&self.posts[place].post.name, card.label());
                report.lines.push(format!(
                    "{name}: it has another dossier under {label}, and keeps it: put this one away again under the next number"
                ));
                continue;
            }
            let good = good_pieces(post, card, &wanted).unwrap_or_default();
            let lost: Vec<usize> =
                wanted.into_iter().filter(|piece| !good.contains(piece)).collect();
            let mut mended = 0;
            for piece in &lost {
                let label = format!("{} {piece}", card.label());
                let copy = self.find(&mut posts, &mut report.lines, card, *piece, Some(place));
                let Some(copy) = copy else {
                    report.lines.push(format!("piece {piece}: no post has a good copy"));
                    continue;
                };
                if self.tell(&mut posts, place, &mut report.lines, |post| keep(post, &label, &copy))
                {
                    mended += 1;
                }
            }
            self.tell(&mut posts, place, &mut report.lines, |post| {
                keep(post, &card.label(), signed_card.as_bytes())
            });
            if mended > 0 {
                let name = &self.posts[place].post.name;
                report.mended.push(format!("{name}: {} made again", counted(mended, "piece")));
            }
        }
        say_goodbye(posts);
        report.fewest_copies = self.check(card)?.fewest_copies;
        Ok(report)
    }

    /// A good copy of a piece, from any post that must have one. What comes is compared with the card before it is believed.
    fn find(
        &self,
        posts: &mut [Option<KnownPeer>],
        lines: &mut Vec<String>,
        card: &Card,
        piece: usize,
        but_not: Option<usize>,
    ) -> Option<Vec<u8>> {
        let label = format!("{} {piece}", card.label());
        let others = keepers(piece, self.posts.len()).filter(|place| Some(*place) != but_not);
        for place in others {
            let Some(post) = &mut posts[place] else { continue };
            match ask(post, "give", &label) {
                Ok(copy) if Sha256::digest(&copy) == card.pieces[piece] => return Some(copy),
                Ok(_) | Err(CallError::Declined(_)) => {}
                Err(why) => {
                    lines.push(format!("{}: {why}", self.posts[place].post.name));
                    posts[place] = None;
                }
            }
        }
        None
    }

    /// Brings the dossier back in a new file: whole, or not there.
    pub fn bring_back(
        &self,
        card: &Card,
        sealing_key: &[u8; KEY_BYTES],
        file: &Path,
    ) -> Result<Report, String> {
        let mut report = Report { fewest_copies: 1, ..Report::default() };
        let mut posts = self.call_all(&mut report.lines);
        let cipher = cipher_of(sealing_key, card);
        let mut size_bytes = 0;
        let brought = write_new(file, Readers::OwnerOnly, |out| {
            for piece in 0..card.pieces.len() {
                let sealed = self.find(&mut posts, &mut report.lines, card, piece, None);
                let sealed = sealed
                    .ok_or_else(|| told(&format!("piece {piece}: no post has a good copy")))?;
                let content = open(&cipher, &sealed, piece);
                let content = content.ok_or_else(|| told("this is not the key of this dossier"))?;
                size_bytes += content.len() as u64;
                out.write_all(&content)?;
            }
            if size_bytes == card.size_bytes {
                Ok(())
            } else {
                Err(told("its size is not that of the card"))
            }
        });
        say_goodbye(posts);
        // A line that is down is no dossier that is lost: whoever reads this knows who did not answer.
        brought.map_err(|why| [vec![why], report.lines.clone()].concat().join("; "))?;
        Ok(report)
    }

    /// The headquarters burned, and its cards with it: the last card of this dossier that any post has. One post alone may have been
    /// taken, and give an old card that was good in its day; the newest one wins. A post that did not answer may have a newer one: what
    /// went wrong is given with the card.
    pub fn find_card(&self, name: &str, public_key: &[u8]) -> Result<Found, String> {
        let mut lines = Vec::new();
        let mut newest: Option<(Card, String)> = None;
        let mut posts = self.call_all(&mut lines);
        for post in posts.iter_mut().flatten() {
            for card in cards_of(post, name, public_key) {
                match card {
                    Ok((card, signed)) => {
                        let is_newer =
                            newest.as_ref().is_none_or(|(last, _)| card.version > last.version);
                        if is_newer {
                            newest = Some((card, signed));
                        }
                    }
                    Err(why) => lines.push(format!("{}: {why}", post.person().name)),
                }
            }
        }
        say_goodbye(posts);
        let Some((card, signed)) = newest else {
            return Err([vec![format!("no post has a card of {name}")], lines].concat().join("; "));
        };
        Ok(Found { card, signed, lines })
    }
}

/// Each card of this dossier that a post has, with its signed text, or why it cannot be had.
fn cards_of(
    post: &mut KnownPeer,
    name: &str,
    public_key: &[u8],
) -> Vec<Result<(Card, String), String>> {
    let names = match ask(post, "names", "") {
        Ok(names) => String::from_utf8_lossy(&names).into_owned(),
        Err(why) => return vec![Err(why.to_string())],
    };
    let is_of_it = |label: &&str| label.rsplit_once(' ').is_some_and(|(one, _)| one == name);
    let mut card_at = |label: &str| {
        let signed = ask(post, "give", label).map_err(|why| why.to_string())?;
        let signed = String::from_utf8_lossy(&signed).into_owned();
        let card = Card::read(&signed, public_key);
        let card = card.map_err(|why| format!("its card {label}: {why}"))?;
        if card.name == name {
            Ok((card, signed))
        } else {
            Err(format!("its card {label} is that of {}", card.name))
        }
    };
    names.lines().filter(is_of_it).map(&mut card_at).collect()
}

/// Whether the card that a post has under this number is a good one, and not this one. A damaged card is no other dossier.
fn has_another_dossier(
    post: &mut KnownPeer,
    label: &str,
    signed_card: &str,
    public_key: &[u8],
) -> bool {
    let Ok(its_card) = ask(post, "give", label) else { return false };
    let its_card = String::from_utf8_lossy(&its_card);
    let is_ours = |other: Card| other.label() == label;
    its_card != signed_card && Card::read(&its_card, public_key).is_ok_and(is_ours)
}

/// A post that hears no goodbye would tell of a line that was cut. One that does not answer it changes nothing: all is done.
fn say_goodbye(posts: Vec<Option<KnownPeer>>) {
    for post in posts.into_iter().flatten() {
        post.hang_up().ok();
    }
}

fn told(why: &str) -> io::Error {
    io::Error::other(why.to_owned())
}

fn wanted_of(card: &Card, place: usize, posts: usize) -> Vec<usize> {
    let pieces = 0..card.pieces.len();
    pieces.filter(|piece| keepers(*piece, posts).any(|keeper| keeper == place)).collect()
}

/// Those of the wanted pieces that the post has as the card says.
fn good_pieces(
    post: &mut KnownPeer,
    card: &Card,
    wanted: &[usize],
) -> Result<Vec<usize>, CallError> {
    let has = String::from_utf8_lossy(&ask(post, "have", &card.label())?).into_owned();
    let read = |line: &str| -> Option<(usize, Digest)> {
        let (piece, digest) = line.split_once(' ')?;
        Some((piece.parse().ok()?, hex::decode(digest).ok()?.try_into().ok()?))
    };
    let has: BTreeMap<usize, Digest> = has.lines().filter_map(read).collect();
    let is_good = |piece: &&usize| has.get(piece) == Some(&card.pieces[**piece]);
    Ok(wanted.iter().filter(is_good).copied().collect())
}

/// One of them, that nobody can guess before it is asked.
fn draw(pieces: &[usize]) -> Result<Option<usize>, String> {
    let number = getrandom::u64().map_err(|error| error.to_string())?;
    let place = number.checked_rem(pieces.len() as u64);
    Ok(place.and_then(|place| pieces.get(usize::try_from(place).ok()?)).copied())
}

/// The number of a piece is in its seal: two pieces that change places do not open.
fn seal(cipher: &ChaCha20Poly1305, piece: &[u8], number: usize) -> Result<Vec<u8>, String> {
    let sealed = cipher.encrypt(&nonce_of(number), piece);
    sealed.map_err(|_| "this piece cannot be sealed".to_owned())
}

fn open(cipher: &ChaCha20Poly1305, sealed: &[u8], number: usize) -> Option<Vec<u8>> {
    cipher.decrypt(&nonce_of(number), sealed).ok()
}

/// A key for each card, out of the one in the safe and the salt of the card: a number never serves twice under one key.
fn cipher_of(key: &[u8; KEY_BYTES], card: &Card) -> ChaCha20Poly1305 {
    let own = [b"pieces of ", card.label().as_bytes(), b" ", &card.salt].concat();
    ChaCha20Poly1305::new(&Key::from(HmacSha256::digest(key, &own)))
}

fn nonce_of(number: usize) -> Nonce {
    let mut nonce = [0; NONCE_BYTES];
    nonce[..8].copy_from_slice(&(number as u64).to_le_bytes());
    Nonce::from(nonce)
}
