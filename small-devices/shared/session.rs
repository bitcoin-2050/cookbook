//! A new key for each flight, for each call: for a device that hears as well as it speaks.
//!
//! Each end takes a number at random, they exchange what X25519 makes of it (RFC 7748), and the key of the session comes out of both and of
//! the pairing key, by HKDF (RFC 5869). Without the pairing key nobody takes part. And who copied the pairing key, but only
//! listened, does not find the key of the session: the two random numbers never go on the air, and are wiped at once. The steps are those of
//! the pattern NNpsk0 of the Noise protocol.

#![allow(dead_code, reason = "each device takes what it needs")]

use alloc::vec::Vec;

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use curve25519_dalek::montgomery::MontgomeryPoint;
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::sealed::{
    ADDED_BYTES, Direction, KEY_BYTES, KeyBytes, Nowhere, Opener, PairingKey, Refusal, Saved,
    Sealer,
};

const PUBLIC_BYTES: usize = 32;
/// The same as BIP 324. At ten messages a second, a key serves for 22 seconds.
pub const MESSAGES_PER_KEY: u32 = 224;
/// What the two keys are for. Another program that would have the same pairing key gets other ones.
const CALL: &[u8] = b"cookbook small-devices v1, call";
const SESSION: &[u8] = b"cookbook small-devices v1, session";
/// How many calls may wait for their first message. Somebody may send old ones again, that never get any: the true one has its place beside
/// them.
const MOST_WAITING: usize = 4;

/// 32 bytes of the random generator of the chip. No device calls without them.
pub struct Random(Zeroizing<[u8; KEY_BYTES]>);

/// The generator gives the same byte again and again: it is off, or broken.
#[derive(Debug, PartialEq, Eq)]
pub struct NotRandom;

impl Random {
    pub fn new(bytes: [u8; KEY_BYTES]) -> Result<Self, NotRandom> {
        let bytes = Zeroizing::new(bytes);
        if bytes.iter().all(|byte| *byte == bytes[0]) {
            return Err(NotRandom);
        }
        Ok(Self(bytes))
    }

    fn public(&self) -> [u8; PUBLIC_BYTES] {
        MontgomeryPoint::mul_base_clamped(*self.0).to_bytes()
    }
}

/// Why nothing was said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotSaid {
    /// The other end did not answer yet: a drone stays on the grass.
    NoSession,
    /// Four billion messages in one session.
    KeyWornOut,
}

/// Both directions of a session. It is in the memory alone, and ends with the power.
struct Session {
    sealer: Sealer<Nowhere>,
    opener: Opener,
}

/// The end that calls: a drone before its flight, a device that looks for a new version.
pub struct Calling {
    pairing_key: PairingKey,
    speaks: Direction,
    /// The random number of a call that waits for its answer, and what was said of it.
    call: Option<(Random, [u8; PUBLIC_BYTES])>,
    session: Option<Session>,
}

/// What came to the end that called.
#[derive(Debug, PartialEq, Eq)]
pub enum Heard {
    /// The other end answered: the session begins here. It begins there with your first message. Before something hangs on it, a flight for
    /// example, wait for a message of the other end: it says that both have the same session.
    Ready,
    Message(Vec<u8>),
}

impl Calling {
    pub fn new(pairing_key: PairingKey, speaks: Direction) -> Self {
        Self { pairing_key, speaks, call: None, session: None }
    }

    /// The call to send, with a few words that the other end reads before it answers. No answer? Call again, with new random bytes.
    pub fn call(&mut self, random: Random, words: &[u8]) -> Option<Vec<u8>> {
        let public = random.public();
        let mut call = public.to_vec();
        let cipher = call_cipher(&self.pairing_key, &public)?;
        call.extend(cipher.encrypt(&Nonce::default(), words).ok()?);
        self.call = Some((random, public));
        Some(call)
    }

    /// Give it all that comes. The answer of a stranger changes nothing: it goes on waiting for the true one. The session of before goes on
    /// too, until the new one begins.
    pub fn open(&mut self, message: &[u8]) -> Result<Heard, Refusal> {
        let Some(session) = &mut self.session else {
            return self.open_answer(message);
        };
        match session.opener.open(message) {
            Ok(content) => Ok(Heard::Message(content)),
            Err(refusal) => self.open_answer(message).map_err(|_| refusal),
        }
    }

    fn open_answer(&mut self, message: &[u8]) -> Result<Heard, Refusal> {
        let (random, caller) = self.call.as_ref().ok_or(Refusal::WrongSeal)?;
        let (called, first_message) = split(message)?;
        let keys = session_keys(&self.pairing_key, random, called, caller, called);
        let session = keys.and_then(|keys| keys.session(self.speaks));
        let mut session = session.ok_or(Refusal::WrongSeal)?;
        session.opener.open(first_message)?;
        self.session = Some(session);
        self.call = None; // the random number is wiped: nobody finds this session again
        Ok(Heard::Ready)
    }

    pub fn seal(&mut self, content: &[u8]) -> Result<Vec<u8>, NotSaid> {
        seal(&mut self.session, content)
    }

    /// How many messages it said in this session.
    pub fn said(&self) -> u32 {
        self.session.as_ref().map_or(0, |session| session.sealer.next_number())
    }

    /// What a thief finds in the memory of the device.
    pub fn memory(&self) -> Option<&Saved> {
        self.session.as_ref().map(|session| session.sealer.saved())
    }
}

/// The end that is called: a ground station, a server. One for each device.
pub struct Answering {
    pairing_key: PairingKey,
    speaks: Direction,
    session: Option<Session>,
    /// The call that began this session.
    call: Option<[u8; PUBLIC_BYTES]>,
    /// The calls that were answered, the last one at the end. A session begins with the first message that opens: until then, the call may
    /// be an old one that somebody sends again.
    waiting: Vec<Waiting>,
}

struct Waiting {
    call: [u8; PUBLIC_BYTES],
    answer: Vec<u8>,
    session: Session,
}

/// What came to the end that is called.
#[derive(Debug, PartialEq, Eq)]
pub enum Received {
    /// Somebody who has the pairing key calls, or called one day. Send the answer.
    Call {
        answer: Vec<u8>,
        words: Vec<u8>,
    },
    Message {
        content: Vec<u8>,
        is_first: bool,
    },
}

impl Answering {
    pub fn new(pairing_key: PairingKey, speaks: Direction) -> Self {
        Self { pairing_key, speaks, session: None, call: None, waiting: Vec::new() }
    }

    /// Give it all that comes, with new random bytes each time. A message that a stranger makes gets a refusal here, and nothing on the
    /// air. An old call that they recorded gets an answer, that nobody can use without the random number of this call.
    pub fn open(&mut self, message: &[u8], random: &Random) -> Result<Received, Refusal> {
        self.open_if(message, random, |_| true)
    }

    /// The same, when the words of a call say whether it is a good one. Those that are not get no answer, and change nothing.
    pub fn open_if(
        &mut self,
        message: &[u8],
        random: &Random,
        is_wanted: impl FnOnce(&[u8]) -> bool,
    ) -> Result<Received, Refusal> {
        let opened = self.session.as_mut().map(|session| session.opener.open(message));
        if let Some(Ok(content)) = opened {
            return Ok(Received::Message { content, is_first: false });
        }
        if let Some(content) = self.begin(message) {
            return Ok(Received::Message { content, is_first: true });
        }
        self.answer(message, random, is_wanted).map_err(|refusal| match (refusal, opened) {
            (Refusal::Unwanted | Refusal::AlreadySeen, _) | (_, None) => refusal,
            (_, Some(in_session)) => in_session.err().unwrap_or(refusal),
        })
    }

    pub fn seal(&mut self, content: &[u8]) -> Result<Vec<u8>, NotSaid> {
        seal(&mut self.session, content)
    }

    /// Ends the session, and forgets the calls that wait. A device that obeys, or that must not be found, does it some time after each call:
    /// somebody may keep back a message that it did not hear, and let it go when nobody is there any more.
    pub fn hang_up(&mut self) {
        (self.session, self.call) = (None, None);
        self.waiting.clear();
    }

    /// It stays in the device, for the next call.
    pub fn pairing_key(&self) -> &PairingKey {
        &self.pairing_key
    }

    /// How many messages the other end said in this session, those that were lost included.
    pub fn heard(&self) -> u32 {
        self.session.as_ref().map_or(0, |session| session.opener.next_number())
    }

    /// The first message of a call that was answered: its session replaces the one of before.
    fn begin(&mut self, message: &[u8]) -> Option<Vec<u8>> {
        for (place, waiting) in self.waiting.iter_mut().enumerate() {
            if let Ok(content) = waiting.session.opener.open(message) {
                let begun = self.waiting.swap_remove(place);
                self.waiting.clear();
                (self.session, self.call) = (Some(begun.session), Some(begun.call));
                return Some(content);
            }
        }
        None
    }

    fn answer(
        &mut self,
        call: &[u8],
        random: &Random,
        is_wanted: impl FnOnce(&[u8]) -> bool,
    ) -> Result<Received, Refusal> {
        let (caller, sealed_words) = split(call)?;
        let cipher = call_cipher(&self.pairing_key, caller).ok_or(Refusal::WrongSeal)?;
        let words = cipher.decrypt(&Nonce::default(), sealed_words);
        let words = words.map_err(|_| Refusal::WrongSeal)?;
        if self.call.as_ref() == Some(caller) {
            return Err(Refusal::AlreadySeen); // an echo of the call that began this session
        }
        if !is_wanted(&words) {
            return Err(Refusal::Unwanted);
        }
        // The same call by two ways gets the same answer: the caller may have heard either.
        if let Some(waiting) = self.waiting.iter().find(|waiting| waiting.call == *caller) {
            return Ok(Received::Call { answer: waiting.answer.clone(), words });
        }

        let public = random.public();
        let keys = session_keys(&self.pairing_key, random, caller, caller, &public);
        let session = keys.and_then(|keys| keys.session(self.speaks));
        let mut session = session.ok_or(Refusal::WrongSeal)?;
        let mut answer = public.to_vec();
        answer.extend(session.sealer.seal(b"").map_err(|_| Refusal::WrongSeal)?);
        if self.waiting.len() == MOST_WAITING {
            self.waiting.remove(0);
        }
        self.waiting.push(Waiting { call: *caller, answer: answer.clone(), session });
        Ok(Received::Call { answer, words })
    }
}

/// The public number of a call or of an answer, then what it seals. A shorter one is a message of another session.
fn split(message: &[u8]) -> Result<(&[u8; PUBLIC_BYTES], &[u8]), Refusal> {
    let is_cut = message.len() < ADDED_BYTES;
    let refusal = if is_cut { Refusal::TooShort } else { Refusal::WrongSeal };
    message.split_first_chunk().ok_or(refusal)
}

fn seal(session: &mut Option<Session>, content: &[u8]) -> Result<Vec<u8>, NotSaid> {
    let session = session.as_mut().ok_or(NotSaid::NoSession)?;
    session.sealer.seal(content).map_err(|_| NotSaid::KeyWornOut)
}

/// The key that seals the words of one call: `public` is new each time, and so is this key.
fn call_cipher(pairing_key: &PairingKey, public: &[u8; PUBLIC_BYTES]) -> Option<ChaCha20Poly1305> {
    let mut key = Zeroizing::new([0; KEY_BYTES]);
    let info = [CALL, public.as_slice()].concat();
    Hkdf::<Sha256>::new(None, pairing_key.bytes()).expand(&info, key.as_mut_slice()).ok()?;
    Some(ChaCha20Poly1305::new((&*key).into()))
}

struct SessionKeys {
    from_device: KeyBytes,
    to_device: KeyBytes,
}

impl SessionKeys {
    fn session(&self, speaks: Direction) -> Option<Session> {
        let (from_device, to_device) = (
            Saved::new(&self.from_device, Direction::FromDevice, MESSAGES_PER_KEY)?,
            Saved::new(&self.to_device, Direction::ToDevice, MESSAGES_PER_KEY)?,
        );
        let (said, heard) = match speaks {
            Direction::FromDevice => (from_device, to_device),
            Direction::ToDevice => (to_device, from_device),
        };
        Some(Session { sealer: Sealer::new(said, Nowhere), opener: Opener::new(heard) })
    }
}

fn session_keys(
    pairing_key: &PairingKey,
    random: &Random,
    other: &[u8; PUBLIC_BYTES],
    caller: &[u8; PUBLIC_BYTES],
    called: &[u8; PUBLIC_BYTES],
) -> Option<SessionKeys> {
    let shared = Zeroizing::new(MontgomeryPoint(*other).mul_clamped(*random.0).to_bytes());
    // Some points give zero whatever the random number is (RFC 7748, 6.1).
    if shared.iter().all(|byte| *byte == 0) {
        return None;
    }
    let mut keys = Zeroizing::new([0; 2 * KEY_BYTES]);
    let info = [SESSION, caller.as_slice(), called.as_slice()].concat();
    Hkdf::<Sha256>::new(Some(pairing_key.bytes()), shared.as_slice())
        .expand(&info, keys.as_mut_slice())
        .ok()?;
    let (from_device, rest) = keys.split_first_chunk()?;
    let from_device = KeyBytes::copied_from(from_device);
    Some(SessionKeys { from_device, to_device: KeyBytes::copied_from(rest.first_chunk()?) })
}
