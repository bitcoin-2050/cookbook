//! Tokens that say who is connected: `Issuer` signs them where people log in, and `Checker` reads them everywhere else, with public
//! keys alone.
//!
//! A token reads `<key>.<sign-outs>.<end>.<user>.<signature in hexadecimal>`. The sign-outs are how many times this user was signed out before,
//! and the end is in seconds since 1970. It goes as it is in a cookie, a header or a link: in there, the `+` of a name is written `~`, since a
//! server reads the one of a link as a space.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bitcoin2050_p521_schnorr::{PublicKey, SecretKey};
use bitcoin2050_primitives::hex;

use crate::files::named;
use crate::keys::{fresh_bytes, from_digits, make_keys, read_public_key, read_secret_key};
use crate::list::{lock_for, read_list, write_list};

/// Signed in front of each token: what this key signs elsewhere is never taken for a token. Write your own.
const PURPOSE: &str = "token of my-api v3\n";
const SECRET: &str = "secret";
const PUBLIC: &str = "public";
/// A line for each user whose tokens were taken back: the name, then how many times. After `start-over`, a first line says from which key on the
/// tokens are good. No user has its name.
pub const SIGNED_OUT: &str = "signed-out";
const FIRST_KEY: &str = "*";
/// The address of a mail has no more (RFC 5321). A token is in a cookie, and a browser forgets one of more than 4,096 bytes without a word.
const MOST_USER_CHARACTERS: usize = 254;
/// A service reads its folder again after this time, and a token of a key that it does not know makes it look sooner.
const TIME_BETWEEN_READS: Duration = Duration::from_secs(5);
const TIME_BETWEEN_LOOKS: Duration = Duration::from_millis(200);

/// Signs the tokens: open it once, when your server starts.
pub struct Issuer {
    folder: PathBuf,
    key_number: u32,
    secret_key: SecretKey,
}

impl Issuer {
    /// Signs with the newest key of the folder.
    pub fn open(folder: &Path) -> Result<Self, Box<dyn Error>> {
        let last = key_numbers(folder, SECRET)?.into_iter().max();
        let key_number = last.ok_or("no key yet: run new-key")?;
        let public = key_file(folder, key_number, PUBLIC);
        if !public.exists() {
            // It was taken away, or the power went off while the key was drawn.
            return Err(named(
                &public,
                &"it is not there, so no service would take a token: run new-key",
            )
            .into());
        }
        let secret_key = read_secret_key(&key_file(folder, key_number, SECRET))?;
        if key_number < SignedOut::read(folder)?.first_key {
            return Err("the next key is not drawn yet: run new-key".into());
        }
        Ok(Self { folder: folder.to_owned(), key_number, secret_key })
    }

    pub fn issue(&self, user: &str, end: u64) -> Result<String, Box<dyn Error>> {
        refuse_a_bad_name(user)?;
        // Read now: this user may have been signed out a moment ago, and comes back.
        let sign_outs = SignedOut::read(&self.folder)?.times(user);
        let claims = format!("{}.{sign_outs}.{end}.{}", self.key_number, user.replace('+', "~"));
        let signature = self.secret_key.sign(&signed_bytes(&claims), &fresh_bytes()?)?;
        Ok(format!("{claims}.{}", hex::encode(&signature)))
    }
}

/// Checks the tokens, in any of your services: open it once, and share it between your threads. Its folder has the files `.public` and
/// `signed-out`, and no secret.
pub struct Checker {
    folder: PathBuf,
    known: Mutex<Known>,
}

struct Known {
    keys: BTreeMap<u32, PublicKey>,
    signed_out: SignedOut,
    read_at: Instant,
    /// Why the folder could not be read the last time.
    trouble: String,
}

/// What the file `signed-out` says.
#[derive(Default)]
struct SignedOut {
    /// The keys before this one are over, and their tokens with them.
    first_key: u32,
    /// For each user who was signed out, how many times.
    users: BTreeMap<String, u64>,
}

impl Checker {
    pub fn open(folder: &Path) -> Result<Self, String> {
        Ok(Self { folder: folder.to_owned(), known: Mutex::new(Known::read(folder)?) })
    }

    /// The user of this token.
    pub fn check(&self, token: &str, now: u64) -> Result<String, String> {
        let not_a_token = || "this is not a token".to_owned();
        let (claims, signature) = token.rsplit_once('.').ok_or_else(not_a_token)?;
        let mut parts = claims.splitn(4, '.');
        let mut number = || parts.next().and_then(|part| part.parse::<u64>().ok());
        let (key_number, sign_outs, end) = (number(), number(), number());
        let user = parts.next().ok_or_else(not_a_token)?.replace('~', "+");
        let key_number = key_number.and_then(|number| u32::try_from(number).ok());
        let signature = from_digits(signature).ok_or_else(not_a_token)?;

        // Nothing is believed before the signature is checked: the number only says which key to try.
        let (key, sign_outs_now) = self.look_up(key_number.ok_or_else(not_a_token)?, &user)?;
        key.verify(&signed_bytes(claims), &signature).map_err(|_| "this token is false")?;

        let (sign_outs, end) = (sign_outs.ok_or_else(not_a_token)?, end.ok_or_else(not_a_token)?);
        if end <= now {
            return Err("this token is over".to_owned());
        }
        // A token from before the last time. One from after it may come before the list does.
        if sign_outs < sign_outs_now {
            return Err("this user was signed out".to_owned());
        }
        Ok(user)
    }

    /// A key that you add, and a user that you sign out, count within seconds: no service is started again.
    fn look_up(&self, key_number: u32, user: &str) -> Result<(PublicKey, u64), String> {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let age = known.read_at.elapsed();
        let is_unknown = !known.keys.contains_key(&key_number);
        if age >= TIME_BETWEEN_READS || is_unknown && age >= TIME_BETWEEN_LOOKS {
            known.read_again(&self.folder);
        }
        let is_over = key_number < known.signed_out.first_key;
        let key = known.keys.get(&key_number).filter(|_| !is_over);
        let key = key.ok_or("the key of this token is not accepted")?;
        Ok((*key, known.signed_out.times(user)))
    }
}

impl Known {
    fn read(folder: &Path) -> Result<Self, String> {
        let signed_out = SignedOut::read(folder)?;
        let mut keys = BTreeMap::new();
        for number in key_numbers(folder, PUBLIC)? {
            keys.insert(number, read_public_key(&key_file(folder, number, PUBLIC))?);
        }
        Ok(Self { keys, signed_out, read_at: Instant::now(), trouble: String::new() })
    }

    /// A file that is being copied now is not whole yet: what was known stays until the next time, and the journal of the service says why.
    fn read_again(&mut self, folder: &Path) {
        self.read_at = Instant::now();
        match Self::read(folder) {
            Ok(mut newer) => {
                newer.signed_out.keep_what_was_known(std::mem::take(&mut self.signed_out));
                *self = newer;
            }
            Err(trouble) if trouble != self.trouble => {
                writeln!(io::stderr(), "{trouble}. Until then, we go on with what we had").ok(); // nobody may be there to read it
                self.trouble = trouble;
            }
            Err(_) => {}
        }
    }
}

impl SignedOut {
    fn read(folder: &Path) -> Result<Self, String> {
        let path = folder.join(SIGNED_OUT);
        if !path.exists() {
            let missing = "this list is missing. Copy it from the server that signs, or from another service: without it, whoever was signed out is back. Nobody has it any more? `start-over` ends every token, and begins a new list";
            return Err(named(&path, &missing));
        }
        let list = read_list(&path)?;
        let read = || {
            let mut signed_out = Self::default();
            for line in list.lines() {
                match line.split_once(' ')? {
                    (FIRST_KEY, number) => signed_out.first_key = number.parse().ok()?,
                    (user, times) => {
                        signed_out.users.insert(user.to_owned(), times.parse().ok()?);
                    }
                }
            }
            Some(signed_out)
        };
        read().ok_or_else(|| named(&path, &"this is not a list of users"))
    }

    fn write(&self, folder: &Path) -> Result<(), String> {
        let first = (self.first_key > 0).then(|| format!("{FIRST_KEY} {}\n", self.first_key));
        let users = self.users.iter().map(|(user, times)| format!("{user} {times}\n"));
        write_list(&folder.join(SIGNED_OUT), &first.into_iter().chain(users).collect::<String>())
    }

    /// How many times this user was signed out.
    fn times(&self, user: &str) -> u64 {
        self.users.get(user).copied().unwrap_or(0)
    }

    /// An older list, copied over that of today by mistake, lets nobody back in. One that starts over counts from zero.
    fn keep_what_was_known(&mut self, known: Self) {
        if self.first_key < known.first_key {
            *self = known;
        } else if self.first_key == known.first_key {
            for (user, times) in known.users {
                let newer = self.users.entry(user).or_default();
                *newer = times.max(*newer);
            }
        }
    }
}

/// Draws the next key. The ones before stay, so that their tokens are still good.
pub fn new_key(folder: &Path) -> Result<u32, Box<dyn Error>> {
    fs::create_dir_all(folder).map_err(|error| named(folder, &error))?;
    let _lock = lock_for(&folder.join(SIGNED_OUT))?;
    let last = last_key(folder)?;
    if last == 0 && !folder.join(SIGNED_OUT).exists() {
        SignedOut::default().write(folder)?;
    }
    let first = SignedOut::read(folder)?.first_key; // without this list, the new key would sign nothing
    draw_key(folder, last.saturating_add(1).max(first))
}

/// Ends every token that there is, and begins a new list: for the day when the list is lost and nobody has a copy, or when a secret key was
/// stolen. The list says which keys are over, so the services need nothing else than this list and the new key.
pub fn start_over(folder: &Path) -> Result<u32, Box<dyn Error>> {
    let _lock = lock_for(&folder.join(SIGNED_OUT))?;
    let first_key = last_key(folder)?.saturating_add(1);
    SignedOut { first_key, users: BTreeMap::new() }.write(folder)?;
    draw_key(folder, first_key)
}

fn draw_key(folder: &Path, number: u32) -> Result<u32, Box<dyn Error>> {
    make_keys(&key_file(folder, number, SECRET), &key_file(folder, number, PUBLIC))?;
    Ok(number)
}

/// The greatest number that a key has here, or 0. That of a key whose one file is gone does not serve again.
fn last_key(folder: &Path) -> Result<u32, String> {
    let (public, secret) = (key_numbers(folder, PUBLIC)?, key_numbers(folder, SECRET)?);
    Ok(public.into_iter().chain(secret).max().unwrap_or(0))
}

/// Takes back every token that this user has now: a telephone that was stolen, somebody who leaves. They can log in again at once. Gives how many
/// times they were signed out: nobody has a list of the users here, so 1 may also be a name that was not written as in the token.
pub fn sign_out(folder: &Path, user: &str) -> Result<u64, Box<dyn Error>> {
    refuse_a_bad_name(user)?;
    let _lock = lock_for(&folder.join(SIGNED_OUT))?;
    let mut signed_out = SignedOut::read(folder)?;
    let times = signed_out.times(user) + 1;
    signed_out.users.insert(user.to_owned(), times);
    signed_out.write(folder)?;
    Ok(times)
}

fn key_file(folder: &Path, number: u32, kind: &str) -> PathBuf {
    folder.join(format!("{number}.{kind}"))
}

/// The numbers of the files `<number>.<kind>`.
fn key_numbers(folder: &Path, kind: &str) -> Result<Vec<u32>, String> {
    let mut numbers = Vec::new();
    for entry in fs::read_dir(folder).map_err(|error| named(folder, &error))? {
        let path = entry.map_err(|error| named(folder, &error))?.path();
        let number: Option<u32> = path.file_stem().and_then(|stem| stem.to_str()?.parse().ok());
        if path.extension().is_some_and(|found| found == kind) {
            numbers.extend(number);
        }
    }
    Ok(numbers)
}

fn signed_bytes(claims: &str) -> Vec<u8> {
    [PURPOSE, claims].concat().into_bytes()
}

fn refuse_a_bad_name(user: &str) -> Result<(), &'static str> {
    let is_safe = |byte: u8| byte.is_ascii_alphanumeric() || b"@._+-".contains(&byte);
    if user.is_empty() || !user.bytes().all(is_safe) {
        return Err("a user is made of letters, digits and @ . _ + -");
    }
    if user.len() > MOST_USER_CHARACTERS {
        return Err("a user has 254 characters at most, as the address of a mail");
    }
    Ok(())
}

pub fn seconds_since_1970() -> Result<u64, Box<dyn Error>> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}
