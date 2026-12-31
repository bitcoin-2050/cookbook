use alloc::rc::Rc;
use core::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use chacha20poly1305::aead::{Aead, Payload};

use crate::sealed::*;
use crate::session::{Answering, Calling, Heard, NotRandom, NotSaid, Random, Received};

const PER_KEY: u32 = 224;

/// A sector of flash, that a test may wear out.
#[derive(Clone)]
struct Sector {
    saved: Rc<RefCell<Saved>>,
    writes: Rc<Cell<u32>>,
    is_worn: Rc<Cell<bool>>,
}

impl Sector {
    fn new(saved: Saved) -> Self {
        Self { saved: Rc::new(RefCell::new(saved)), writes: Rc::default(), is_worn: Rc::default() }
    }

    /// The power is back.
    fn sealer(&self) -> Sealer<Self> {
        let saved = Saved::from_bytes(&self.saved.borrow().to_bytes()).unwrap();
        Sealer::new(saved, self.clone())
    }
}

impl Kept for Sector {
    type Error = &'static str;

    fn write(&mut self, saved: &Saved) -> Result<(), &'static str> {
        if self.is_worn.get() {
            return Err("the flash is worn");
        }
        self.writes.set(self.writes.get() + 1);
        *self.saved.borrow_mut() = saved.clone();
        Ok(())
    }
}

fn key(first: u8) -> PairingKey {
    let bytes: Vec<u8> = (first..).take(KEY_BYTES).collect();
    PairingKey::new(&bytes).unwrap()
}

fn start(messages_per_key: u32) -> Saved {
    key(1).start(Direction::FromDevice, messages_per_key).unwrap()
}

/// Both ends of a line, and the first `count` messages.
fn line(messages_per_key: u32, count: u32) -> (Sealer<Sector>, Opener, Vec<Vec<u8>>) {
    let mut sealer = Sector::new(start(messages_per_key)).sealer();
    let messages = (0..count).map(|number| sealer.seal(&number.to_be_bytes()).unwrap()).collect();
    (sealer, Opener::new(start(messages_per_key)), messages)
}

fn random(first: u8) -> Random {
    Random::new(std::array::from_fn(|place| first.wrapping_add(place as u8))).unwrap()
}

/// A drone on the grass and its ground, that have this pairing key.
fn ends(pairing_key: u8) -> (Calling, Answering) {
    let key = key(pairing_key);
    (Calling::new(key.clone(), Direction::FromDevice), Answering::new(key, Direction::ToDevice))
}

fn answer_to(ground: &mut Answering, call: &[u8], first: u8) -> Vec<u8> {
    match ground.open(call, &random(first)).unwrap() {
        Received::Call { answer, words } if words == b"hello" => answer,
        other => panic!("{other:?}"),
    }
}

/// A flight begins, with these two random numbers.
fn take_off(drone: &mut Calling, ground: &mut Answering, first: u8) {
    let call = drone.call(random(first), b"hello").unwrap();
    let answer = answer_to(ground, &call, first + 1);
    assert_eq!(drone.open(&answer), Ok(Heard::Ready));
    let received = ground.open(&drone.seal(b"up").unwrap(), &random(9)).unwrap();
    assert_eq!(received, Received::Message { content: b"up".to_vec(), is_first: true });
}

fn from_hex(text: &str) -> Vec<u8> {
    let digits: Vec<u8> = text.bytes().filter(u8::is_ascii_hexdigit).collect();
    digits
        .chunks(2)
        .map(|pair| u8::from_str_radix(str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

/// The example of RFC 8439, 2.8.2, and that of its appendix A.5.
#[test]
fn passing_the_cipher_is_the_one_of_the_rfc() {
    struct Example {
        key: &'static str,
        nonce: &'static str,
        added: &'static str,
        sealed: &'static str,
        start: &'static [u8],
    }
    let examples = [
        Example {
            key: "808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f",
            nonce: "070000004041424344454647",
            added: "50515253c0c1c2c3c4c5c6c7",
            sealed: "d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d63dbea45e8ca9671282fafb69da92728b\
                     1a71de0a9e060b2905d6a5b67ecd3b3692ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc\
                     3ff4def08e4b7a9de576d26586cec64b61161ae10b594f09e26a7e902ecbd0600691",
            start: b"Ladies and Gentlemen of the class of '99",
        },
        Example {
            key: "1c9240a5eb55d38af333888604f6b5f0473917c1402b80099dca5cbc207075c0",
            nonce: "000000000102030405060708",
            added: "f33388860000000000004e91",
            sealed: "64a0861575861af460f062c79be643bd5e805cfd345cf389f108670ac76c8cb24c6cfc18755d43eea09ee94e382d26b0\
                     bdb7b73c321b0100d4f03b7f355894cf332f830e710b97ce98c8a84abd0b948114ad176e008d33bd60f982b1ff37c855\
                     9797a06ef4f0ef61c186324e2b3506383606907b6a7c02b0f9f6157b53c867e4b9166c767b804d46a59b5216cde7a4e9\
                     9040c5a40433225ee282a1b0a06c523eaf4534d7f83fa1155b0047718cbc546a0d072b04b3564eea1b422273f548271a\
                     0bb2316053fa76991955ebd63159434ecebb4e466dae5a1073a6727627097a1049e617d91d361094fa68f0ff77987130\
                     305beaba2eda04df997b714d6c6f2c29a6ad5cb4022b02709beead9d67890cbb22392336fea1851f38",
            start: b"Internet-Drafts are draft documents valid for a maximum of six months",
        },
    ];
    for Example { key, nonce, added, sealed, start } in examples {
        let key: [u8; 32] = from_hex(key).try_into().unwrap();
        let nonce: [u8; 12] = from_hex(nonce).try_into().unwrap();
        let sealed = Payload { msg: &from_hex(sealed), aad: &from_hex(added) };
        assert!(cipher(&key).decrypt(&nonce.into(), sealed).unwrap().starts_with(start));
    }
}

/// The public number of Bob in RFC 7748, 6.1, and the thousand exchanges of its section 5.2.
#[test]
fn passing_the_exchange_is_the_one_of_the_rfc() {
    use curve25519_dalek::montgomery::MontgomeryPoint;
    let bytes = |text| <[u8; 32]>::try_from(from_hex(text)).unwrap();
    let bob = bytes("5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb");
    let public = bytes("de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f");
    assert_eq!(MontgomeryPoint::mul_base_clamped(bob).to_bytes(), public);

    let mut start = [0; 32];
    start[0] = 9;
    let (mut scalar, mut point) = (start, start);
    for exchange in 1..=1_000 {
        let shared = MontgomeryPoint(point).mul_clamped(scalar).to_bytes();
        (point, scalar) = (scalar, shared);
        let expected = match exchange {
            1 => "422c8e7a6227d7bca1350b3e2bb7279f7897b87bb6854b783c60e80311ae3079",
            1_000 => "684cf59ba83309552800ef566f2f4d3c1c3887c49360e3875f2eb94d99532c51",
            _ => continue,
        };
        assert_eq!(scalar, bytes(expected), "{exchange}");
    }
}

fn cipher(key: &[u8; 32]) -> chacha20poly1305::ChaCha20Poly1305 {
    <chacha20poly1305::ChaCha20Poly1305 as chacha20poly1305::KeyInit>::new(key.into())
}

#[test]
fn passing_what_is_sealed_opens_through_many_keys() {
    for messages_per_key in [1, 24, PER_KEY] {
        let (_, mut opener, messages) = line(messages_per_key, 1_000);
        for (number, message) in (0_u32..).zip(&messages) {
            assert_eq!(message.len(), 4 + ADDED_BYTES);
            assert_eq!(message[..4], number.to_be_bytes());
            assert_eq!(opener.open(message).unwrap(), number.to_be_bytes());
        }
        assert_eq!(opener.next_number(), 1_000);
    }
}

#[test]
fn passing_a_flight_speaks_both_ways() {
    let (mut drone, mut ground) = ends(1);
    assert_eq!(drone.seal(b"up"), Err(NotSaid::NoSession));
    assert_eq!(ground.seal(b"land"), Err(NotSaid::NoSession));
    take_off(&mut drone, &mut ground, 10);
    for number in 0..500_u32 {
        let content = number.to_be_bytes().to_vec();
        let received = ground.open(&drone.seal(&content).unwrap(), &random(9)).unwrap();
        assert_eq!(received, Received::Message { content: content.clone(), is_first: false });
        assert_eq!(drone.open(&ground.seal(&content).unwrap()), Ok(Heard::Message(content)));
    }
    assert_eq!((drone.said(), ground.heard()), (501, 501));
}

#[test]
fn breaking_one_changed_bit_anywhere_is_refused() {
    let (_, _, messages) = line(PER_KEY, 1);
    let open = |message: &[u8]| Opener::new(start(PER_KEY)).open(message);
    for place in 0..messages[0].len() {
        for bit in 0..8 {
            let mut changed = messages[0].clone();
            changed[place] ^= 1 << bit;
            let refusal = open(&changed).unwrap_err();
            assert_eq!(refusal, Refusal::WrongSeal, "byte {place}, bit {bit}");
        }
    }
    for length in 0..messages[0].len() {
        let expected = if length < ADDED_BYTES { Refusal::TooShort } else { Refusal::WrongSeal };
        assert_eq!(open(&messages[0][..length]), Err(expected), "{length} bytes");
    }
}

#[test]
fn breaking_a_message_sent_again_is_refused_after_a_restart_too() {
    for messages_per_key in [1, PER_KEY] {
        let (mut sealer, mut opener, messages) = line(messages_per_key, 300);
        for message in &messages {
            opener.open(message).unwrap();
            assert_eq!(opener.open(message), Err(Refusal::AlreadySeen));
        }
        let saved = Saved::from_bytes(&opener.saved().to_bytes()).unwrap();
        let in_a_flash = Saved::from_bytes(&saved.without_the_late().to_bytes()).unwrap();
        for mut opener in [opener, Opener::new(saved), Opener::new(in_a_flash)] {
            for message in &messages {
                assert_eq!(opener.open(message), Err(Refusal::AlreadySeen));
            }
            assert_eq!(opener.open(&sealer.seal(b"new").unwrap()).unwrap(), b"new");
        }
    }
}

#[test]
fn breaking_another_key_or_the_other_direction_does_not_open() {
    let (_, _, messages) = line(PER_KEY, 1);
    // Another device, then what the device said, sent back to it.
    let other_key = key(2).start(Direction::FromDevice, PER_KEY).unwrap();
    let other_direction = key(1).start(Direction::ToDevice, PER_KEY).unwrap();
    for saved in [other_key, other_direction] {
        assert_eq!(Opener::new(saved).open(&messages[0]), Err(Refusal::WrongSeal));
    }
}

/// Who opens a device after its message `count` finds what it needs for the next ones, and nothing for those of the keys before.
#[test]
fn breaking_the_memory_of_a_device_does_not_open_the_past() {
    for messages_per_key in [1, 24, PER_KEY] {
        for count in [1, 25, 224, 225, 600] {
            let (sealer, _, messages) = line(messages_per_key, count);
            let mut thief = Archive::new(sealer.saved().clone());
            let first_opened = messages.iter().position(|message| thief.open(message).is_ok());
            // The present key is that of the next message.
            let of_this_key = count / messages_per_key * messages_per_key;
            let expected = (of_this_key < count).then_some(of_this_key as usize);
            assert_eq!(first_opened, expected, "{messages_per_key}, {count}");
        }
        // With the power gone, the flash alone holds a key that did not serve yet: it opens nothing.
        let sector = Sector::new(start(messages_per_key));
        let mut sealer = sector.sealer();
        let messages: Vec<Vec<u8>> = (0..600).map(|_| sealer.seal(b"a").unwrap()).collect();
        let mut thief = Archive::new(sector.saved.borrow().clone());
        assert!(messages.iter().all(|message| thief.open(message) == Err(Refusal::WrongSeal)));
    }
}

/// A device keeps the key before only for the messages that may still come late.
#[test]
fn breaking_a_device_forgets_the_late_keys_in_time() {
    let (_, mut opener, messages) = line(PER_KEY, PER_KEY + 65);
    let last_of_the_first_key = PER_KEY as usize - 1;
    let others = messages.iter().enumerate().skip(1).filter(|(n, _)| *n != last_of_the_first_key);
    for (_, message) in others.take(PER_KEY as usize + 61) {
        opener.open(message).unwrap();
    }
    // 63 messages came after it: it is still taken. One more, and its key is gone.
    let late = &messages[last_of_the_first_key];
    let mut one_more = Opener::new(opener.saved().clone());
    one_more.open(messages.last().unwrap()).unwrap();
    assert_eq!(one_more.open(late), Err(Refusal::TooLate));
    assert_eq!(opener.open(late).unwrap(), 223_u32.to_be_bytes());
}

/// The sender started again, and left out the numbers that it had reserved. The queue brings the first message after the restart, then one of before.
#[test]
fn neutral_a_restart_of_the_sender_pushes_no_late_message_out() {
    for messages_per_key in [1, 24, PER_KEY] {
        let sector = Sector::new(start(messages_per_key));
        let mut sealer = sector.sealer();
        let before: Vec<Vec<u8>> = (0..3).map(|_| sealer.seal(b"before").unwrap()).collect();
        let after: Vec<Vec<u8>> = (0..9).map(|_| sector.sealer().seal(b"after").unwrap()).collect();
        let mut opener = Opener::waiting_for(start(messages_per_key), 11);
        for message in &after {
            assert_eq!(opener.open(message).unwrap(), b"after");
        }
        for message in &before {
            assert_eq!(opener.open(message).unwrap(), b"before");
            assert_eq!(opener.open(message), Err(Refusal::AlreadySeen));
        }
        // It waits for eleven others, and no more: the last that never came is given up then.
        let mut sealer = sector.sealer();
        let never_came = sealer.seal(b"lost").unwrap();
        for others in 1..=11 {
            let mut now = Opener::waiting_for(opener.saved().clone(), 11);
            assert_eq!(now.open(&never_came).unwrap(), b"lost", "{others}");
            opener.open(&sealer.seal(b"another").unwrap()).unwrap();
        }
        assert_eq!(opener.open(&never_came), Err(Refusal::TooLate));
    }
}

/// The first message never came, the second one did, and the device has started again since: its flash has no room for the keys of the past.
#[test]
fn breaking_a_message_that_never_came_is_not_told_to_have_come() {
    let (_, mut opener, messages) = line(1, 200);
    for (number, message) in messages.iter().enumerate().skip(1).filter(|(n, _)| *n != 150) {
        opener.open(message).unwrap();
        assert_eq!(opener.open(message), Err(Refusal::AlreadySeen), "{number}");
    }
    assert_eq!(opener.open(&messages[0]), Err(Refusal::TooLate));
    let mut restarted = Opener::new(opener.saved().without_the_late());
    assert_eq!(restarted.open(&messages[150]), Err(Refusal::TooLate));
    assert_eq!(restarted.open(&messages[199]), Err(Refusal::AlreadySeen));
    // The device that did not start again still waits for this one.
    assert_eq!(opener.open(&messages[150]).unwrap(), 150_u32.to_be_bytes());
}

/// Anybody may write any number in front of twenty bytes: a thousand of them take less than a tenth of a second, and not a processor for a day.
#[test]
fn breaking_an_absurd_number_costs_little() {
    let (_, opener, messages) = line(1, 1);
    let mut far = messages[0].clone();
    for mut opener in [Opener::new(opener.saved().clone()), Opener::at_home(start(1))] {
        opener.open(&messages[0]).unwrap();
        let begins = Instant::now();
        for number in (0..1_000).map(|place| u32::MAX - place) {
            far[..4].copy_from_slice(&number.to_be_bytes());
            assert_eq!(opener.open(&far), Err(Refusal::WrongSeal));
        }
        // Without optimisation, it takes twenty times longer.
        let most = Duration::from_secs(if cfg!(debug_assertions) { 60 } else { 1 });
        assert!(begins.elapsed() < most, "{:?}", begins.elapsed());
        assert_eq!(opener.next_number(), 1);
    }
}

/// Nobody heard this device for years, or a radio was behind a mountain for a day: the next message opens, at home and in a device.
#[test]
fn neutral_a_long_silence_ends_nothing() {
    for messages_per_key in [1, 3, PER_KEY] {
        let (mut sealer, _, _) = line(messages_per_key, 70_000);
        let messages = [b"still here", b"and again."].map(|content| sealer.seal(content).unwrap());
        let first = start(messages_per_key);
        for (mut opener, missing) in
            [(Opener::new(first.clone()), 63), (Opener::at_home(first), 70_000)]
        {
            assert_eq!(opener.open(&messages[0]).unwrap(), b"still here");
            assert_eq!(opener.missing(), missing);
            assert_eq!(opener.open(&messages[1]).unwrap(), b"and again.");
        }
    }
}

/// At home, a message is taken however late it is, once, and whether the computer has started again since or not.
#[test]
fn passing_at_home_a_message_is_taken_however_late() {
    for messages_per_key in [1, 24, PER_KEY] {
        let (_, _, messages) = line(messages_per_key, 2_000);
        let mut opener = Opener::at_home(start(messages_per_key));
        let is_late = |number: usize| number % 100 < 3 || (500..700).contains(&number);
        let (late, others): (Vec<_>, Vec<_>) =
            messages.iter().enumerate().partition(|(number, _)| is_late(*number));
        let restarted = |opener: &Opener| {
            Opener::at_home(Saved::from_bytes(&opener.saved().to_bytes()).unwrap())
        };
        for (number, message) in others.iter().chain(late.iter().rev()) {
            if number % 7 == 0 {
                opener = restarted(&opener);
            }
            assert_eq!(opener.open(message).unwrap(), (*number as u32).to_be_bytes());
            assert_eq!(opener.open(message), Err(Refusal::AlreadySeen));
        }
        assert_eq!((opener.missing(), opener.next_number()), (0, 2_000));
        for message in &messages {
            assert_eq!(restarted(&opener).open(message), Err(Refusal::AlreadySeen));
        }
        assert_eq!(opener.saved().to_bytes().len(), Saved::BYTES);
    }
}

/// The file of a line is put back as it was, with a snapshot of the whole computer: the same number and the same key come again.
#[test]
fn breaking_a_line_put_back_as_it_was_opens_nothing() {
    let (one, other) = ([1_u8; 40], [7_u8; 40]);
    let difference = |one: &[u8], other: &[u8]| -> Vec<u8> {
        one.iter().zip(other).map(|(one, other)| one ^ other).collect()
    };
    let shows_both = |first: &[u8], second: &[u8]| {
        let expected = difference(&one, &other);
        difference(first, second).windows(expected.len()).any(|part| part == expected)
    };
    let sealer = || Sealer::new(start(PER_KEY), Nowhere);
    // This is what must not happen.
    assert!(shows_both(&sealer().seal(&one).unwrap(), &sealer().seal(&other).unwrap()));

    let first = sealer().seal_salted([1; SALT_BYTES], &one).unwrap();
    let second = sealer().seal_salted([2; SALT_BYTES], &other).unwrap();
    assert!(!shows_both(&first, &second));
    let branch = |salt| start(PER_KEY).branch(&[salt; BRANCH_SALT_BYTES], PER_KEY).unwrap();
    let first = Sealer::new(branch(1), Nowhere).seal(&one).unwrap();
    let second = Sealer::new(branch(2), Nowhere).seal(&other).unwrap();
    assert!(!shows_both(&first, &second));
    for saved in [branch(2), start(PER_KEY)] {
        assert_eq!(Opener::new(saved).open(&first), Err(Refusal::WrongSeal));
    }
    assert_eq!(Opener::new(branch(1)).open(&first).unwrap(), one);
}

/// The same computer, that answers this time. Its answer says how much it has: 500 bytes, then 80 once it was put back as it was.
#[test]
fn breaking_two_answers_to_one_message_open_nothing() {
    let (one, other) = ([1_u8; 40], [7_u8; 40]);
    let message = Sealer::new(start(PER_KEY), Nowhere).seal(b"what do you have").unwrap();
    let put_back = || {
        let mut opener = Opener::new(start(PER_KEY));
        opener.open(&message).unwrap();
        opener
    };
    let difference = |one: &[u8], other: &[u8]| -> Vec<u8> {
        one.iter().zip(other).map(|(one, other)| one ^ other).collect()
    };
    // This is what must not happen: their difference is that of what they say.
    let first = put_back().answer(&one, &mut Nowhere).unwrap();
    let second = put_back().answer(&other, &mut Nowhere).unwrap();
    assert_eq!(difference(&first, &second)[..40], difference(&one, &other));

    let first = put_back().answer_salted([1; SALT_BYTES], &one, &mut Nowhere).unwrap();
    let second = put_back().answer_salted([2; SALT_BYTES], &other, &mut Nowhere).unwrap();
    let said = difference(&first[SALT_BYTES..], &second[SALT_BYTES..]);
    assert_ne!(said[..40], difference(&one, &other));
}

#[test]
fn inverse_an_answer_with_a_salt_is_heard_once_and_unchanged() {
    let mut sealer = Sealer::new(start(PER_KEY), Nowhere);
    let mut opener = Opener::new(start(PER_KEY));
    for number in 0..500_u32 {
        opener.open(&sealer.ask(b"what do you have").unwrap()).unwrap();
        let salt = std::array::from_fn(|place| (number >> place) as u8);
        let answer = opener.answer_salted(salt, &number.to_be_bytes(), &mut Nowhere).unwrap();
        assert_eq!(answer.len(), SALT_BYTES + 4 + Receipt::BYTES);
        for place in 0..answer.len() {
            let mut changed = answer.clone();
            changed[place] ^= 1;
            assert_eq!(sealer.open_salted_answer(&changed), Err(Refusal::WrongSeal), "{place}");
            assert_eq!(
                sealer.open_salted_answer(&answer[..place]),
                Err(Refusal::WrongSeal),
                "{place}"
            );
        }
        assert_eq!(sealer.open_answer(&answer), Err(Refusal::WrongSeal));
        assert_eq!(sealer.open_salted_answer(&answer).unwrap(), number.to_be_bytes());
        assert_eq!(sealer.open_salted_answer(&answer), Err(Refusal::AlreadySeen));
    }
}

#[test]
fn passing_a_message_with_a_salt_opens_once_and_unchanged() {
    let mut sealer = Sealer::new(start(PER_KEY), Nowhere);
    let mut opener = Opener::new(start(PER_KEY)).salted();
    for number in 0..500_u32 {
        let salt = std::array::from_fn(|place| (number >> place) as u8);
        let message = sealer.seal_salted(salt, &number.to_be_bytes()).unwrap();
        assert_eq!(message.len(), 4 + ADDED_BYTES + SALT_BYTES);
        assert_eq!(message[4..4 + SALT_BYTES], salt);
        for place in 4..message.len() {
            let mut changed = message.clone();
            changed[place] ^= 1;
            assert_eq!(opener.open(&changed), Err(Refusal::WrongSeal), "byte {place}");
        }
        assert_eq!(opener.open(&message).unwrap(), number.to_be_bytes());
        assert_eq!(opener.open(&message), Err(Refusal::AlreadySeen));
    }
    assert_eq!(opener.open(&[0; ADDED_BYTES]), Err(Refusal::AlreadySeen));
    assert_eq!(opener.open(&[9; ADDED_BYTES]), Err(Refusal::WrongSeal));
}

#[test]
fn breaking_what_is_no_key_is_refused() {
    let random: Vec<u8> = (0..33).collect();
    for bytes in [&random[..0], &random[..31], &random[..33], &[0xFF; 32], &[0; 32]] {
        assert_eq!(PairingKey::new(bytes).err(), Some(NotAKey));
    }
    PairingKey::new(&random[..32]).unwrap();
    assert_eq!(Random::new([0xFF; 32]).err(), Some(NotRandom));

    let saved = start(PER_KEY).to_bytes();
    assert_eq!(saved.len(), Saved::BYTES);
    Saved::from_bytes(&saved).unwrap();
    for (place, value) in [(0, 9), (4, 0)] {
        let mut wrong = saved.to_vec();
        wrong[place] = value;
        assert_eq!(Saved::from_bytes(&wrong).err(), Some(NotAKey), "byte {place}");
    }
    for wrong in [&[0xFF; Saved::BYTES][..], &[]] {
        assert_eq!(Saved::from_bytes(wrong).err(), Some(NotAKey));
    }
}

#[test]
fn breaking_when_the_flash_refuses_nothing_is_sealed() {
    let sector = Sector::new(start(PER_KEY));
    sector.is_worn.set(true);
    assert_eq!(sector.sealer().seal(b"a"), Err(NotSealed::Kept("the flash is worn")));

    let mut last = start(1).to_bytes();
    last[5..9].copy_from_slice(&(u32::MAX - 2).to_be_bytes());
    let mut sealer = Sector::new(Saved::from_bytes(&last).unwrap()).sealer();
    assert_eq!(sealer.seal(b"a"), Err(NotSealed::KeyWornOut));
}

/// The power of the station goes just after its answer. It starts again from what it had written, and somebody sends it the same message:
/// a second answer, with other words under the same number, would open both.
#[test]
fn breaking_a_station_never_answers_the_same_message_twice() {
    for messages_per_key in [1, PER_KEY] {
        let mut sealer = Sector::new(start(messages_per_key)).sealer();
        let mut sector = Sector::new(start(messages_per_key));
        for _ in 0..300 {
            let message = sealer.ask(b"what time is it").unwrap();
            let mut opener = Opener::new(sector.saved.borrow().clone());
            opener.open(&message).unwrap();
            opener.answer(b"noon", &mut sector).unwrap();

            let mut restarted = Opener::new(sector.saved.borrow().clone());
            assert_eq!(restarted.open(&message), Err(Refusal::AlreadySeen));
            let again = restarted.answer(b"midnight", &mut sector);
            assert_eq!(again, Err(NotSealed::NothingToAnswer));
        }
    }
    // When it cannot write, it does not answer.
    let mut sector = Sector::new(start(1));
    sector.is_worn.set(true);
    let mut opener = Opener::new(start(1));
    opener.open(&Sector::new(start(1)).sealer().seal(b"what time is it").unwrap()).unwrap();
    assert_eq!(opener.answer(b"noon", &mut sector), Err(NotSealed::Kept("the flash is worn")));
}

#[test]
fn breaking_a_stranger_neither_calls_nor_answers() {
    let ((mut drone, mut ground), (mut false_drone, mut false_ground)) = (ends(1), ends(2));
    let call = drone.call(random(10), b"hello").unwrap();
    let false_call = false_drone.call(random(30), b"hello").unwrap();
    assert_eq!(ground.open(&false_call, &random(20)), Err(Refusal::WrongSeal));
    assert_eq!(ground.open(&[], &random(20)), Err(Refusal::TooShort));

    let false_answer = answer_to(&mut false_ground, &false_call, 40);
    assert_eq!(drone.open(&false_answer), Err(Refusal::WrongSeal));
    // A point that would give a key known to all.
    assert_eq!(drone.open(&[0; 52]), Err(Refusal::WrongSeal));
    let answer = answer_to(&mut ground, &call, 20);
    for place in 0..answer.len() {
        let mut changed = answer.clone();
        changed[place] ^= 1;
        assert_eq!(drone.open(&changed), Err(Refusal::WrongSeal), "byte {place}");
    }
    assert_eq!(drone.open(&answer), Ok(Heard::Ready));
}

/// Each flight has its own random numbers: what was recorded in one is worth nothing in another.
#[test]
fn breaking_two_flights_have_two_keys() {
    let (mut drone, mut ground) = ends(1);
    take_off(&mut drone, &mut ground, 10);
    let of_the_first = drone.seal(b"where I am").unwrap();
    let order_of_the_first = ground.seal(b"land").unwrap();
    take_off(&mut drone, &mut ground, 20);
    let mut thief = Archive::new(drone.memory().unwrap().clone());
    assert_eq!(thief.open(&of_the_first), Err(Refusal::WrongSeal));
    assert_eq!(ground.open(&of_the_first, &random(9)), Err(Refusal::WrongSeal));
    assert_eq!(drone.open(&order_of_the_first), Err(Refusal::WrongSeal));
    assert!(ground.open(&drone.seal(b"where I am").unwrap(), &random(9)).is_ok());
}

/// Somebody copied the pairing key, and only listened: with the call, the answer and the key, one of the random numbers is still missing.
#[test]
fn breaking_the_pairing_key_does_not_open_a_flight_that_was_recorded() {
    let (mut drone, mut ground) = ends(1);
    let call = drone.call(random(10), b"hello").unwrap();
    let answer = answer_to(&mut ground, &call, 20);
    assert_eq!(drone.open(&answer), Ok(Heard::Ready));
    let recorded = drone.seal(b"where I am").unwrap();

    let (mut false_drone, mut false_ground) = ends(1);
    false_drone.call(random(99), b"hello").unwrap();
    assert_eq!(false_drone.open(&answer), Err(Refusal::WrongSeal));
    answer_to(&mut false_ground, &call, 99);
    assert_eq!(false_ground.open(&recorded, &random(98)), Err(Refusal::WrongSeal));
}

/// The key of a flight, from the random number of one end: X25519, then HKDF with the pairing key. The devices that are out there count on
/// it, and a listener lacks the first line.
fn key_of_a_flight(
    own_random: [u8; 32],
    other: [u8; 32],
    caller: [u8; 32],
    called: [u8; 32],
) -> [u8; 32] {
    let shared =
        curve25519_dalek::montgomery::MontgomeryPoint(other).mul_clamped(own_random).to_bytes();
    let label = b"cookbook small-devices v1, session".as_slice();
    let info = [label, caller.as_slice(), called.as_slice()].concat();
    let pairing_key: [u8; 32] = std::array::from_fn(|place| place as u8 + 1);
    let mut keys = [0; 64];
    let kdf = hkdf::Hkdf::<sha2::Sha256>::new(Some(&pairing_key), &shared);
    kdf.expand(&info, &mut keys).unwrap();
    *keys.first_chunk().unwrap()
}

#[test]
fn derived_the_key_of_a_flight_comes_from_both_random_numbers_and_the_pairing_key() {
    let (mut drone, mut ground) = ends(1);
    let call = drone.call(random(10), b"hello").unwrap();
    let answer = answer_to(&mut ground, &call, 20);
    drone.open(&answer).unwrap();
    let message = drone.seal(b"up").unwrap();

    let (caller, called): ([u8; 32], [u8; 32]) =
        (*call.first_chunk().unwrap(), *answer.first_chunk().unwrap());
    let random_of_the_drone = std::array::from_fn(|place| 10 + place as u8);
    let key = key_of_a_flight(random_of_the_drone, called, caller, called);
    let nonce = [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0].into();
    let key = keys_on_the_way_to(key, 0)[7];
    assert_eq!(cipher(&key).decrypt(&nonce, &message[4..]).unwrap(), b"up");
}

/// Somebody who has the pairing key answers with a point that gives zero whatever the drone took at random: every listener who has this key
/// too would know the key of the flight.
#[test]
fn breaking_a_point_that_gives_a_known_key_is_refused() {
    let (mut drone, _) = ends(1);
    let call = drone.call(random(10), b"hello").unwrap();
    let mut keys = [0; 64];
    let label = b"cookbook small-devices v1, session".as_slice();
    let info = [label, &call[..32], &[0; 32]].concat();
    let pairing_key: [u8; 32] = std::array::from_fn(|place| place as u8 + 1);
    hkdf::Hkdf::<sha2::Sha256>::new(Some(&pairing_key), &[0; 32]).expand(&info, &mut keys).unwrap();
    let to_the_drone = keys_on_the_way_to(*keys.last_chunk().unwrap(), 0)[7];
    let nonce = [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0].into();
    let seal = cipher(&to_the_drone).encrypt(&nonce, b"".as_slice()).unwrap();
    let answer = [&[0; 32][..], &[0; 4], &seal].concat();
    assert_eq!(drone.open(&answer), Err(Refusal::WrongSeal));
}

/// The calls of the days before, recorded by somebody without a key, and sent again between the answer to the true call and the first message.
/// Then this call too, that a repeater says a second time.
#[test]
fn neutral_old_calls_do_not_take_the_place_of_the_true_one() {
    let (mut drone, mut ground) = ends(1);
    let old_calls: Vec<Vec<u8>> =
        (100..103).map(|first| drone.call(random(first), b"hello").unwrap()).collect();
    let call = drone.call(random(10), b"hello").unwrap();
    let answer = answer_to(&mut ground, &call, 20);
    for old_call in &old_calls {
        answer_to(&mut ground, old_call, 30);
        assert_eq!(answer_to(&mut ground, &call, 40), answer);
    }
    assert_eq!(drone.open(&answer), Ok(Heard::Ready));
    let first = drone.seal(b"up").unwrap();
    let received = ground.open(&first, &random(9)).unwrap();
    assert_eq!(received, Received::Message { content: b"up".to_vec(), is_first: true });
    assert_eq!(drone.open(&ground.seal(b"go").unwrap()), Ok(Heard::Message(b"go".to_vec())));

    // From here on, an echo of the call or of the first message gets nothing.
    assert_eq!(ground.open(&call, &random(50)), Err(Refusal::AlreadySeen));
    assert_eq!(ground.open(&first, &random(50)), Err(Refusal::AlreadySeen));
}

/// With enough old calls, somebody drives the true one out, as by drowning it in noise. The drone hears nothing of its ground, and calls
/// again: this is how it knows.
#[test]
fn breaking_a_call_that_was_driven_out_begins_nothing() {
    let (mut drone, mut ground) = ends(1);
    let old_calls: Vec<Vec<u8>> =
        (100..104).map(|first| drone.call(random(first), b"hello").unwrap()).collect();
    let answer = answer_to(&mut ground, &drone.call(random(10), b"hello").unwrap(), 20);
    for old_call in &old_calls {
        answer_to(&mut ground, old_call, 30);
    }
    assert_eq!(drone.open(&answer), Ok(Heard::Ready));
    assert_eq!(ground.open(&drone.seal(b"up").unwrap(), &random(9)), Err(Refusal::WrongSeal));
    assert_eq!(ground.seal(b"go"), Err(NotSaid::NoSession));
    take_off(&mut drone, &mut ground, 60);
}

#[test]
fn breaking_a_call_whose_words_are_refused_takes_no_place() {
    let (mut drone, mut ground) = ends(1);
    let old_calls: Vec<Vec<u8>> =
        (100..110).map(|first| drone.call(random(first), b"yesterday").unwrap()).collect();
    let call = drone.call(random(10), b"now").unwrap();
    let Ok(Received::Call { answer, .. }) = ground.open(&call, &random(20)) else { panic!() };
    for old_call in &old_calls {
        let refused = ground.open_if(old_call, &random(30), |words| words == b"now");
        assert_eq!(refused, Err(Refusal::Unwanted));
    }
    assert_eq!(drone.open(&answer), Ok(Heard::Ready));
    assert!(ground.open(&drone.seal(b"up").unwrap(), &random(9)).is_ok());
}

/// The computer of the ground started again in the middle of a flight. The drone calls, and obeys the session of before until the new one
/// begins.
#[test]
fn inverse_a_call_in_flight_ends_nothing_before_its_answer() {
    let (mut drone, mut ground) = ends(1);
    take_off(&mut drone, &mut ground, 10);
    let call = drone.call(random(30), b"hello").unwrap();
    assert_eq!(drone.open(&ground.seal(b"land").unwrap()), Ok(Heard::Message(b"land".to_vec())));
    assert_eq!(drone.open(&[7; 60]), Err(Refusal::WrongSeal));

    let (_, mut restarted) = ends(1);
    let answer = answer_to(&mut restarted, &call, 40);
    assert_eq!(drone.open(&answer), Ok(Heard::Ready));
    let received = restarted.open(&drone.seal(b"back").unwrap(), &random(9)).unwrap();
    assert_eq!(received, Received::Message { content: b"back".to_vec(), is_first: true });
}

#[test]
fn neutral_an_old_call_does_not_end_a_flight() {
    let (mut drone, mut ground) = ends(1);
    let old_call = drone.call(random(10), b"hello").unwrap();
    let answer = answer_to(&mut ground, &old_call, 20);
    assert_eq!(drone.open(&answer), Ok(Heard::Ready));
    ground.open(&drone.seal(b"up").unwrap(), &random(9)).unwrap();
    // The one that began this flight gets nothing more, and one of another day gets an answer.
    assert_eq!(ground.open(&old_call, &random(30)), Err(Refusal::AlreadySeen));
    let older_call = ends(1).0.call(random(40), b"hello").unwrap();
    answer_to(&mut ground, &older_call, 50);
    let received = ground.open(&drone.seal(b"still up").unwrap(), &random(9)).unwrap();
    assert_eq!(received, Received::Message { content: b"still up".to_vec(), is_first: false });
}

#[test]
fn neutral_a_refused_message_leaves_the_opener_as_it_was() {
    let (mut sealer, mut opener, messages) = line(PER_KEY, 1);
    opener.open(&messages[0]).unwrap();
    let message = sealer.seal(b"second").unwrap();
    // A false message with a high number must not close the door to the true ones.
    let mut far = message.clone();
    far[..4].copy_from_slice(&40_000_u32.to_be_bytes());
    assert_eq!(opener.open(&far), Err(Refusal::WrongSeal));
    assert_eq!(opener.next_number(), 1);
    assert_eq!(opener.open(&message).unwrap(), b"second");
}

#[test]
fn neutral_one_message_lost_then_a_hundred_and_the_line_goes_on() {
    for messages_per_key in [1, 24, PER_KEY] {
        let (_, mut opener, messages) = line(messages_per_key, 1_000);
        let came = messages.iter().enumerate().filter(|(number, _)| {
            *number != 5 && !(300..400).contains(number) && !(700..950).contains(number)
        });
        for (number, message) in came {
            assert_eq!(opener.open(message).unwrap(), (number as u32).to_be_bytes());
        }
    }
}

#[test]
fn inverse_messages_that_come_mixed_are_taken_once_in_the_window() {
    for messages_per_key in [1, 24, PER_KEY] {
        let (_, mut opener, messages) = line(messages_per_key, 301);
        opener.open(&messages[300 - 64]).unwrap();
        opener.open(&messages[300]).unwrap();
        // The 63 before the last one may still come, in any order. Older ones may not.
        for number in (237..300_u32).rev() {
            let message = &messages[number as usize];
            assert_eq!(opener.open(message).unwrap(), number.to_be_bytes());
            assert_eq!(opener.open(message), Err(Refusal::AlreadySeen));
        }
        assert_eq!(opener.open(&messages[236]), Err(Refusal::AlreadySeen));
        for message in &messages[..236] {
            assert_eq!(opener.open(message), Err(Refusal::TooLate));
        }
    }
}

#[test]
fn inverse_an_answer_is_for_the_last_message_alone() {
    let (mut sealer, mut opener, _) = line(1, 0);
    let first = sealer.ask(b"first").unwrap();
    opener.open(&first).unwrap();
    let mut sector = Sector::new(start(1));
    let answer = opener.answer(b"received", &mut sector).unwrap();
    assert_eq!(opener.answer(b"twice", &mut sector), Err(NotSealed::NothingToAnswer));
    let mut changed = answer.clone();
    changed[0] ^= 1;
    assert_eq!(sealer.open_answer(&changed), Err(Refusal::WrongSeal));
    assert_eq!(sealer.open_answer(&answer).unwrap(), b"received");
    assert_eq!(sealer.open_answer(&answer), Err(Refusal::AlreadySeen));

    // The answer was lost: the same message comes again, and gets the same answer.
    assert_eq!(opener.open(&first), Err(Refusal::AlreadySeen));
    assert_eq!(opener.answer_again(&first), Some(answer.as_slice()));

    let second = sealer.ask(b"second").unwrap();
    assert_eq!(sealer.unanswered(), Some(second.as_slice()));
    assert_eq!(opener.answer_again(&second), None);
    assert_eq!(sealer.open_answer(&answer), Err(Refusal::WrongSeal));
    opener.open(&second).unwrap();
    assert_eq!(sealer.open_answer(&opener.answer(b"", &mut sector).unwrap()).unwrap(), b"");
}

#[test]
fn inverse_an_archive_opens_in_any_order() {
    let (_, _, messages) = line(24, 500);
    let mut archive = Archive::new(start(24));
    for number in [499, 0, 250, 251, 3, 499_usize] {
        let content = (number as u32).to_be_bytes().to_vec();
        assert_eq!(archive.open(&messages[number]).unwrap(), (number as u32, content));
    }
}

#[test]
fn inverse_an_archive_forgets_what_it_is_told_to() {
    let (_, _, messages) = line(1, 20);
    let mut archive = Archive::new(start(1));
    archive.forget_before(12).unwrap();
    archive.forget_before(3).unwrap(); // the past does not come back
    let saved = Saved::from_bytes(&archive.saved().to_bytes()).unwrap();
    for mut archive in [archive, Archive::new(saved)] {
        let opened = messages.iter().map(|message| archive.open(message).is_ok());
        assert_eq!(
            opened.collect::<Vec<bool>>(),
            (0..20).map(|number| number >= 12).collect::<Vec<_>>()
        );
    }
}

/// Without a hole in what came, the station keeps no key of the past. With one, it keeps that of the missing message, and not those before.
#[test]
fn derived_the_late_keys_go_when_nothing_is_missing() {
    let (_, _, messages) = line(1, 40);
    let mut opener = Opener::at_home(start(1));
    for message in messages.iter().filter(|message| ![5, 20].contains(&message[3])) {
        opener.open(message).unwrap();
    }
    // Which keys of the line are in what it keeps.
    let held = |opener: &Opener| -> Vec<u32> {
        let kept = opener.saved().to_bytes();
        (0..=40).filter(|number| kept.windows(32).any(|key| key == key_at(*number))).collect()
    };
    assert_eq!(held(&opener), [5, 40]);
    opener.open(&messages[5]).unwrap();
    assert_eq!(held(&opener), [20, 40]);
    opener.open(&messages[20]).unwrap();
    assert_eq!(held(&opener), [40]);
}

#[test]
fn derived_no_number_comes_twice_whatever_the_cuts_of_power() {
    for messages_per_key in [1, PER_KEY] {
        let sector = Sector::new(start(messages_per_key));
        let mut numbers = std::collections::BTreeSet::new();
        let mut opener = Opener::new(start(messages_per_key));
        for count in [0, 1, 4, 5, 896, 897, 3, 2_000, 0, 1] {
            let mut sealer = sector.sealer();
            for _ in 0..count {
                let number = sealer.next_number();
                assert!(numbers.insert(number), "{number} was used twice");
                opener.open(&sealer.seal(b"a").unwrap()).unwrap();
            }
        }
        assert_eq!(numbers.len(), 3_807);
        assert!(sector.writes.get() <= 3_807 / (4 * messages_per_key) + 8);
    }
}

fn next(key: &[u8; 32], key_use: u8) -> [u8; 32] {
    let nonce = [key_use, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0].into();
    let stream = cipher(key).encrypt(&nonce, [0; 32].as_slice()).unwrap();
    *stream.first_chunk().unwrap()
}

/// The keys on the way to that of this place, from the key that both ends agreed on: 32 zeros, encrypted under the last one. Eight wheels of
/// sixteen positions: use 4 gives the next position, and use 6 the first one of the wheel before.
fn keys_on_the_way_to(mut key: [u8; 32], place: u32) -> Vec<[u8; 32]> {
    let mut keys = Vec::new();
    for wheel in (0..8).rev() {
        for _ in 0..(place >> (4 * wheel)) & 15 {
            key = next(&key, 4);
        }
        keys.push(key);
        if wheel > 0 {
            key = next(&key, 6);
        }
    }
    keys
}

/// What comes out of the pairing key 1, for what the device says.
fn first_key() -> [u8; 32] {
    next(&std::array::from_fn(|place| place as u8 + 1), 1)
}

fn key_at(place: u32) -> [u8; 32] {
    keys_on_the_way_to(first_key(), place)[7]
}

/// The devices that are out there read this format: the number, then what the cipher gives under the use and the number.
#[test]
fn derived_the_format_of_a_message_is_this_one() {
    let (_, _, messages) = line(2, 600);
    for (number, message) in (0_u32..).zip(&messages) {
        let [.., a, b, c, d] = number.to_be_bytes();
        let nonce = [1, 0, 0, 0, 0, 0, 0, 0, a, b, c, d].into();
        let content = cipher(&key_at(number / 2)).decrypt(&nonce, &message[4..]).unwrap();
        assert_eq!((&message[..4], content), (&[a, b, c, d][..], vec![a, b, c, d]));
    }
}

/// Of all the keys that a device holds, none is on the way to a key of before: with one of those, a thief would find it again.
#[test]
fn breaking_no_wheel_opens_the_past() {
    for count in [1, 15, 16, 17, 255, 256, 257, 4_096, 5_000] {
        let (sealer, _, _) = line(1, count);
        let held = sealer.saved().to_bytes();
        let is_held = |key: &[u8; 32]| held.windows(32).any(|bytes| bytes == key);
        assert!(is_held(&key_at(count)));
        for place in 0..count {
            let on_the_way = keys_on_the_way_to(first_key(), place);
            assert!(!on_the_way.iter().any(is_held), "{place}, {count}");
        }
    }
}

/// A key far away is the same, whatever the jumps that led to it.
#[test]
fn derived_a_jump_leads_to_the_same_key() {
    for seed in 1..30_u32 {
        let mut opener = Opener::new(start(1));
        let mut number = 0_u32;
        while number < 3_000_000_000 {
            // Sometimes one key further, sometimes a billion.
            number += 1 + ((number + seed).wrapping_mul(0x9E37_79B9) >> (number % 29 + 2));
            let [a, b, c, d] = number.to_be_bytes();
            let nonce = [1, 0, 0, 0, 0, 0, 0, 0, a, b, c, d].into();
            let sealed = cipher(&key_at(number)).encrypt(&nonce, b"far".as_slice()).unwrap();
            let message = [&[a, b, c, d], sealed.as_slice()].concat();
            assert_eq!(opener.open(&message).unwrap(), b"far", "{number}");
        }
    }
}

/// What a station wrote, with messages that are missing and an answer, comes back. Cut anywhere, it is no key: a file is whole or refused.
#[test]
fn inverse_what_was_kept_comes_back_whole_or_not_at_all() {
    let mut sealer = Sector::new(start(3)).sealer();
    let messages: Vec<Vec<u8>> = (0..50).map(|_| sealer.ask(b"a").unwrap()).collect();
    let mut opener = Opener::at_home(start(3));
    let mut sector = Sector::new(start(3));
    for number in [4, 9, 10, 30] {
        opener.open(&messages[number]).unwrap();
    }
    let answer = opener.answer(b"received", &mut sector).unwrap();
    let kept = sector.saved.borrow().to_bytes();
    let restarted = Opener::at_home(Saved::from_bytes(&kept).unwrap());
    assert_eq!(restarted.saved().to_bytes(), kept);
    // The answer was lost, and the station started again: the same message gets the same answer.
    assert_eq!(restarted.answer_again(&messages[30]), Some(answer.as_slice()));
    assert_eq!(restarted.answer_again(&messages[10]), None);
    assert_eq!((restarted.missing(), opener.missing()), (27, 27));

    let whole_without_an_answer = kept.len() - 4 - messages[30].len() - answer.len();
    let is_a_whole = |length| {
        length == Saved::BYTES
            || length == whole_without_an_answer
            || length >= kept.len() - answer.len()
    };
    for length in 0..kept.len() {
        assert_eq!(Saved::from_bytes(&kept[..length]).is_ok(), is_a_whole(length), "{length}");
    }
}

/// The disk of the station is full for a moment. It gives no answer, so the same message comes again, and it takes it once there is room. A message
/// that was answered is not taken twice.
#[test]
fn inverse_a_message_whose_answer_was_not_kept_is_taken_again() {
    let mut sealer = Sector::new(start(1)).sealer();
    let mut sector = Sector::new(start(1));
    let mut opener = Opener::at_home(start(1));
    for number in 0..5_u8 {
        let message = sealer.ask(&[number]).unwrap();
        sector.is_worn.set(true);
        for _ in 0..3 {
            assert_eq!(opener.open(&message).unwrap(), [number]);
            let refused = opener.answer(b"received", &mut sector);
            assert_eq!(refused, Err(NotSealed::Kept("the flash is worn")));
        }
        sector.is_worn.set(false);
        assert_eq!(opener.open(&message).unwrap(), [number]);
        let answer = opener.answer(b"received", &mut sector).unwrap();
        assert_eq!(opener.open(&message), Err(Refusal::AlreadySeen));
        assert_eq!(sealer.open_answer(&answer).unwrap(), b"received");
    }
}

/// The patch gives its key up before the packet leaves, and still knows the answer of its phone.
#[test]
fn inverse_a_receipt_is_the_empty_answer_to_its_message() {
    let mut sealer = Sector::new(start(1)).sealer();
    let mut opener = Opener::new(start(1));
    let mut receipts = Vec::new();
    for _ in 0..3 {
        let (message, receipt) = sealer.seal_with_receipt(b"a heart").unwrap();
        opener.open(&message).unwrap();
        receipts.push((receipt, opener.answer(b"", &mut Nowhere).unwrap()));
    }
    for (place, (receipt, _)) in receipts.iter().enumerate() {
        let known: Vec<bool> = receipts.iter().map(|(_, answer)| receipt.is(answer)).collect();
        assert_eq!(known, (0..3).map(|other| other == place).collect::<Vec<bool>>());
        assert!(!receipt.is(&receipt.0[..15]) && !receipt.is(b""));
        assert!(!receipt.is(&[receipt.0.as_slice(), &[0]].concat()));
    }
}
