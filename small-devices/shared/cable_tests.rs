use std::collections::VecDeque;

use crate::cable::{Cable, Kind, Wire};

/// What was said waits here until it is heard.
#[derive(Default)]
struct Loop(VecDeque<u8>);

#[derive(Debug, PartialEq, Eq)]
struct Nothing;

impl Wire for Loop {
    type Error = Nothing;

    fn read(&mut self, bytes: &mut [u8]) -> Result<(), Nothing> {
        for byte in bytes {
            *byte = self.0.pop_front().ok_or(Nothing)?;
        }
        Ok(())
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), Nothing> {
        self.0.extend(bytes);
        Ok(())
    }
}

const KINDS: [Kind; 8] = [
    Kind::Hello,
    Kind::HasAKey,
    Kind::HasNoKey,
    Kind::Key,
    Kind::Measure,
    Kind::Do,
    Kind::Radio,
    Kind::Done,
];

#[test]
fn inverse_each_frame_comes_back_empty_or_full() {
    let mut cable = Cable(Loop::default());
    for kind in KINDS {
        for length in [0, 1, 255, 256, usize::from(u16::MAX)] {
            let content = vec![0x5A; length];
            cable.say(kind, &content).unwrap();
            assert_eq!(cable.hear(), Ok((kind, content)));
        }
    }
}

/// The loader of a chip writes its own lines on the same port, and a board that restarts leaves half a frame.
#[test]
fn breaking_what_is_no_frame_is_dropped_and_the_next_frame_is_heard() {
    let mut cable = Cable(Loop::default());
    cable.0.0.extend(b"ESP-ROM:esp32c3\r\nRST:0x1 (POWERON)\r\nM\x00\x02M\x00");
    cable.say(Kind::HasNoKey, b"").unwrap();
    cable.say(Kind::Done, b"hello").unwrap();
    assert_eq!(cable.hear(), Ok((Kind::HasNoKey, Vec::new())));
    assert_eq!(cable.hear(), Ok((Kind::Done, b"hello".to_vec())));
}

#[test]
fn breaking_a_silent_wire_is_told() {
    assert_eq!(Cable(Loop::default()).hear(), Err(Nothing));
}

#[test]
fn neutral_a_frame_holds_what_looks_like_another_frame() {
    let mut cable = Cable(Loop::default());
    let mut inner = Cable(Loop::default());
    inner.say(Kind::Done, b"inside").unwrap();
    let inside: Vec<u8> = inner.0.0.into();
    cable.say(Kind::Radio, &inside).unwrap();
    assert_eq!(cable.hear(), Ok((Kind::Radio, inside)));
    assert!(cable.0.0.is_empty());
}

#[test]
fn derived_a_frame_takes_four_bytes_more_than_what_it_holds() {
    let mut cable = Cable(Loop::default());
    cable.say(Kind::Measure, &[1, 2, 3]).unwrap();
    assert_eq!(cable.0.0, [b'M', 0, 3, !(b'M' ^ 3), 1, 2, 3]);
}
