use std::path::PathBuf;

use bitcoin2050_zstd::{EncoderDictionary, EncoderOptions, compress_with_dictionary};

use super::*;
use demonstration::{can_be_read, order_message};
use messages::{MAX_MESSAGE_BYTES, MOST_LATE, Receiver, Sender};
use sealed::{Opener, Saved};
use test_folder::{TestFolder, refusal};

#[path = "../shared/test_folder.rs"]
mod test_folder;

const OTHER_DICTIONARY: &str =
    "packed with another dictionary than the one here: give both ends the same file";

fn dictionary_of(first_message: u64) -> Vec<u8> {
    let messages: Vec<String> = (first_message..first_message + 1_000).map(order_message).collect();
    learn(&messages.iter().map(String::as_bytes).collect::<Vec<_>>()).unwrap()
}

/// The two files of a line.
struct Line {
    sender: PathBuf,
    receiver: PathBuf,
}

impl Line {
    fn new(folder: &TestFolder) -> Self {
        let line =
            Self { sender: folder.join("sender.line"), receiver: folder.join("receiver.line") };
        pair(&line.sender, &line.receiver).unwrap();
        line
    }
}

#[test]
fn passing_a_message_comes_back() {
    let mut shop = Shop::open(&dictionary_of(0)).unwrap();
    let message = order_message(5_000);
    let sent = shop.sender.pack(message.as_bytes()).unwrap();
    assert_eq!(shop.receiver.open(&sent).unwrap(), message.as_bytes());
}

#[test]
fn breaking_what_does_not_come_from_the_sender_is_refused() {
    let dictionary = dictionary_of(0);
    let (mut shop, mut stranger) =
        (Shop::open(&dictionary).unwrap(), Shop::open(&dictionary).unwrap());
    let message = order_message(5_000);
    let sent = shop.sender.pack(message.as_bytes()).unwrap();
    let wrong = "changed on the way, or not from the other end";
    for place in 0..sent.len() {
        let mut changed = sent.clone();
        changed[place] ^= 1;
        // Changed in its number, it seems to come from far ahead.
        let refusal = refusal(shop.receiver.open(&changed));
        assert!([wrong, "its number is too far ahead"].contains(&refusal.as_str()), "{refusal}");
    }
    let theirs = stranger.sender.pack(message.as_bytes()).unwrap();
    assert_eq!(refusal(shop.receiver.open(&theirs)), wrong);
    assert_eq!(refusal(shop.receiver.open(b"")), "cut short");
    // None of this has taken the place of the true one.
    assert!(shop.receiver.open(&sent).is_ok());
}

#[test]
fn breaking_a_true_message_is_taken_once_even_after_a_restart() {
    let folder = TestFolder::new("messages-restart");
    let (line, dictionary) = (Line::new(&folder), dictionary_of(0));
    let mut receiver = Receiver::new(&dictionary, &line.receiver).unwrap();
    let mut sender = Sender::new(&dictionary, &line.sender).unwrap();
    let sent = sender.pack(b"pay 100 euros").unwrap();
    receiver.open(&sent).unwrap();
    assert_eq!(refusal(receiver.open(&sent)), "it came already");

    receiver.keep().unwrap();
    drop(receiver);
    let mut receiver = Receiver::new(&dictionary, &line.receiver).unwrap();
    assert_eq!(refusal(receiver.open(&sent)), "it came already");
}

/// The queue has lost one message on the first day, and another one just now. The key of the first one opened all that followed, for ever.
#[test]
fn breaking_a_stolen_receiver_does_not_open_the_messages_of_before() {
    const SENT: usize = 5_000;
    const LOST: [usize; 2] = [5, SENT - 10];
    let folder = TestFolder::new("messages-stolen");
    let (line, dictionary) = (Line::new(&folder), dictionary_of(0));
    let mut sender = Sender::new(&dictionary, &line.sender).unwrap();
    let mut receiver = Receiver::new(&dictionary, &line.receiver).unwrap();
    let recorded: Vec<Vec<u8>> = (0..SENT)
        .map(|number| {
            let sent = sender.pack(format!("order {number}").as_bytes()).unwrap();
            if !LOST.contains(&number) {
                receiver.open(&sent).unwrap();
            }
            sent
        })
        .collect();
    receiver.keep().unwrap();
    let is_opened = |place: usize| {
        let mut thieves = keys_in(&line.receiver).into_iter().map(Opener::at_home);
        thieves.any(|thief| thief.salted().open(&recorded[place]).is_ok())
    };
    // They do have a key: that of now.
    assert!(is_opened(SENT - 1));
    let first_opened = (0..SENT).find(|place| is_opened(*place)).unwrap();
    let oldest = SENT - MOST_LATE as usize;
    assert!(first_opened >= oldest, "{first_opened} is before {oldest}");
}

/// All the keys that a thief finds in the file of a line: the present one, and that of the first message that is still waited for.
fn keys_in(line: &Path) -> Vec<Saved> {
    const PRESENT_BYTES: usize = Saved::BYTES;
    const WHEELS_BYTES: usize = PRESENT_BYTES - 17;
    let file = fs::read(line).unwrap();
    let written = key_files::without_its_check(&file).unwrap();
    let (present, late) = written.split_at(PRESENT_BYTES);
    let mut keys = vec![Saved::from_bytes(present).unwrap()];
    if let Some((count, late)) = late.split_first_chunk::<4>() {
        let (ranges, wheels) = late.split_at(8 * u32::from_be_bytes(*count) as usize);
        let first_missing = &ranges[..4];
        // The same line, as it was when this message should have come.
        let earlier = [&present[..5], first_missing, &[0; 8], &wheels[..WHEELS_BYTES]].concat();
        keys.push(Saved::from_bytes(&earlier).unwrap());
    }
    keys
}

/// A sender that starts again leaves out the numbers that it had reserved, thousands of them. The queue brought its first message, then the last one of
/// before: that one was refused as too late, and its key was gone.
#[test]
fn breaking_an_order_of_before_a_restart_is_still_taken() {
    let folder = TestFolder::new("messages-late");
    let (line, dictionary) = (Line::new(&folder), dictionary_of(0));
    let pack = |order: &[u8]| {
        let mut sender = Sender::new(&dictionary, &line.sender).unwrap();
        sender.pack(order).unwrap()
    };
    let (before, after) = (pack(b"order 1"), pack(b"order 2"));
    let mut receiver = Receiver::new(&dictionary, &line.receiver).unwrap();
    assert_eq!(receiver.open(&after).unwrap(), b"order 2");
    receiver.keep().unwrap();
    drop(receiver);
    let mut receiver = Receiver::new(&dictionary, &line.receiver).unwrap();
    assert_eq!(receiver.open(&before).unwrap(), b"order 1");
    assert_eq!(refusal(receiver.open(&before)), "it came already");
}

/// A queue that brings a message a second time does it half a minute later: hundreds of others have come since.
#[test]
fn neutral_a_message_may_come_after_a_thousand_others() {
    for (others, expected) in
        [(MOST_LATE - 1, "accepted"), (MOST_LATE, "it comes too late, or it came already")]
    {
        let mut shop = Shop::open(&dictionary_of(0)).unwrap();
        let late = shop.sender.pack(b"the late one").unwrap();
        for _ in 0..others {
            let sent = shop.sender.pack(b"another one").unwrap();
            shop.receiver.open(&sent).unwrap();
        }
        assert_eq!(refusal(shop.receiver.open(&late)), expected);
    }
}

#[test]
fn breaking_another_dictionary_and_a_huge_message_are_refused() {
    let folder = TestFolder::new("messages-dictionary");
    let line = Line::new(&folder);
    let mut sender = Sender::new(&dictionary_of(0), &line.sender).unwrap();
    let mut other = Receiver::new(&dictionary_of(50_000), &line.receiver).unwrap();
    let error = refusal(other.open(&sender.pack(order_message(5_000).as_bytes()).unwrap()));
    assert_eq!(error, OTHER_DICTIONARY);

    // Sealed all the same, it would be refused by the receiver, and lost: its number is taken.
    let mut shop = Shop::open(&dictionary_of(0)).unwrap();
    let longest = vec![b' '; MAX_MESSAGE_BYTES as usize];
    let sent = shop.sender.pack(&longest).unwrap();
    assert!(shop.receiver.open(&sent).unwrap() == longest);
    let error = refusal(shop.sender.pack(&[&longest[..], b" "].concat()));
    assert_eq!(error, "a message of 65537 bytes, 65536 at most");
    let sent = shop.sender.pack(b"the next one").unwrap();
    assert_eq!(shop.receiver.open(&sent).unwrap(), b"the next one");
}

/// The seal covers what travels, and not the file of the dictionary, that sleeps at each end. A copy that had lost its last byte opened two thousand
/// messages without a word, and each said something else.
#[test]
fn breaking_a_dictionary_that_was_damaged_reads_nothing() {
    let whole = dictionary_of(0);
    let without_its_end = |bytes: usize| whole[..whole.len() - bytes].to_vec();
    let with_a_bit_changed = |place: usize| {
        let mut changed = whole.clone();
        changed[place] ^= 1;
        changed
    };
    let damaged = [without_its_end(1), without_its_end(100), with_a_bit_changed(whole.len() - 1)];
    for dictionary in damaged {
        let folder = TestFolder::new("messages-damaged");
        let line = Line::new(&folder);
        let mut sender = Sender::new(&whole, &line.sender).unwrap();
        let mut receiver = Receiver::new(&dictionary, &line.receiver).unwrap();
        let orders: Vec<String> = (5_000..5_100).map(order_message).collect();
        let sent: Vec<Vec<u8>> =
            orders.iter().map(|order| sender.pack(order.as_bytes()).unwrap()).collect();
        for message in &sent {
            assert_eq!(refusal(receiver.open(message)), OTHER_DICTIONARY);
        }
        // Nothing is lost: started again with the true one, it opens the same messages.
        drop(receiver);
        let mut receiver = Receiver::new(&whole, &line.receiver).unwrap();
        for (message, order) in sent.iter().zip(&orders) {
            assert_eq!(receiver.open(message).unwrap(), order.as_bytes());
        }
    }
}

/// It said that they held "no d-mer".
#[test]
fn breaking_messages_that_teach_nothing_are_told_in_plain_words() {
    let expected =
        "the samples are too short to learn from: the longest has 7 bytes, and 8 are the least";
    assert_eq!(refusal(learn(&[b"1".as_slice(), b"1234567"])), expected);
    learn(&[b"12345678"]).unwrap();
}

/// Two messages under one number would open both: neither a second program, nor a line that starts again.
#[test]
fn breaking_a_line_has_one_sender_and_starts_once() {
    let folder = TestFolder::new("messages-line");
    let (line, dictionary) = (Line::new(&folder), dictionary_of(0));
    let first = Sender::new(&dictionary, &line.sender).unwrap();
    let error = refusal(Sender::new(&dictionary, &line.sender).map(|_| ()));
    assert!(error.ends_with("sender.line.lock: another program is at work here"), "{error}");
    drop(first);
    let error = refusal(pair(&line.sender, &line.receiver));
    assert!(error.ends_with("sender.line: there is something of this name already"), "{error}");
    fs::remove_file(&line.sender).unwrap();
    let error = refusal(Sender::new(&dictionary, &line.sender).map(|_| ()));
    assert!(error.ends_with("sender.line: no such line, pair both ends"), "{error}");
}

/// Carried to the receiver on a stick, or put back by an editor: the present key of the line is there for all the accounts of the computer.
#[cfg(unix)]
#[test]
fn breaking_a_line_that_others_can_read_is_refused() {
    use std::os::unix::fs::PermissionsExt;

    let folder = TestFolder::new("messages-open-line");
    let (line, dictionary) = (Line::new(&folder), dictionary_of(0));
    for path in [&line.sender, &line.receiver] {
        fs::set_permissions(path, fs::Permissions::from_mode(0o644)).unwrap();
        let sender = refusal(Sender::new(&dictionary, path).map(|_| ()));
        let receiver = refusal(Receiver::new(&dictionary, path).map(|_| ()));
        let advice = format!("others can read this key: chmod 600 {}", path.display());
        assert!(sender.ends_with(&advice) && receiver.ends_with(&advice), "{sender}, {receiver}");
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }
    let sealed = Sender::new(&dictionary, &line.sender).unwrap().pack(b"one order").unwrap();
    let opened = Receiver::new(&dictionary, &line.receiver).unwrap().open(&sealed).unwrap();
    assert_eq!(opened, b"one order");
}

/// The server was put back as it was yesterday, with the file of the line: the same numbers came again under the same key, and the difference of two
/// messages was there to be read in the queue.
#[test]
fn breaking_a_sender_put_back_as_it_was_shows_nothing() {
    let folder = TestFolder::new("messages-put-back");
    let (line, dictionary) = (Line::new(&folder), dictionary_of(0));
    let as_it_was = fs::read(&line.sender).unwrap();
    // The same message, to see at once whether it is sealed in the same way.
    let send_one = || {
        fs::write(&line.sender, &as_it_was).unwrap();
        Sender::new(&dictionary, &line.sender).unwrap().pack(b"pay 100 euros").unwrap()
    };
    let (first, second) = (send_one(), send_one());
    assert_eq!(first[..4], second[..4], "the same number");
    let (first_content, second_content) = (&first[11..], &second[11..]);
    let same_bytes = first_content.iter().zip(second_content).filter(|(one, other)| one == other);
    assert!(same_bytes.count() < first_content.len() / 2);

    // Nobody pays twice either.
    let mut receiver = Receiver::new(&dictionary, &line.receiver).unwrap();
    receiver.open(&first).unwrap();
    assert_eq!(refusal(receiver.open(&second)), "it came already");
}

/// An antivirus reads each file that has just changed. Meanwhile, Windows lets nobody replace the file of the line.
#[cfg(windows)]
#[test]
fn breaking_a_line_that_an_antivirus_reads_is_written_once_it_has_read() {
    use std::os::windows::fs::OpenOptionsExt;
    use std::time::Duration;

    const READ_AND_WRITE: u32 = 3; // what the antivirus shares: neither a new name, nor a removal
    let folder = TestFolder::new("messages-antivirus");
    let (line, dictionary) = (Line::new(&folder), dictionary_of(0));
    let mut sender = Sender::new(&dictionary, &line.sender).unwrap();
    let mut receiver = Receiver::new(&dictionary, &line.receiver).unwrap();
    for path in [&line.sender, &line.receiver] {
        let mut reading = fs::OpenOptions::new();
        let antivirus = reading.read(true).share_mode(READ_AND_WRITE).open(path).unwrap();
        let ends = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            drop(antivirus);
        });
        let sent = sender.pack(b"an order").unwrap();
        assert_eq!(receiver.open(&sent).unwrap(), b"an order");
        ends.join().unwrap();
    }
}

#[test]
fn neutral_a_sender_stopped_at_any_moment_never_uses_a_number_twice() {
    let folder = TestFolder::new("messages-numbers");
    let (line, dictionary) = (Line::new(&folder), dictionary_of(0));
    let mut receiver = Receiver::new(&dictionary, &line.receiver).unwrap();
    let mut numbers = Vec::new();
    for _ in 0..5 {
        let mut sender = Sender::new(&dictionary, &line.sender).unwrap();
        for _ in 0..3 {
            let sent = sender.pack(b"an order").unwrap();
            numbers.push(sent[..4].to_vec());
            assert_eq!(receiver.open(&sent).unwrap(), b"an order");
        }
    }
    numbers.sort();
    numbers.dedup();
    assert_eq!(numbers.len(), 15);
}

#[test]
fn inverse_messages_that_overtake_one_another_are_all_opened() {
    let mut shop = Shop::open(&dictionary_of(0)).unwrap();
    let sent: Vec<Vec<u8>> =
        (0..50).map(|number| shop.sender.pack(order_message(number).as_bytes()).unwrap()).collect();
    for (number, sent) in sent.iter().enumerate().rev() {
        assert_eq!(shop.receiver.open(sent).unwrap(), order_message(number as u64).as_bytes());
    }
}

#[test]
fn derived_a_message_takes_a_third_of_its_size_and_shows_nothing() {
    let dictionary = dictionary_of(0);
    let mut shop = Shop::open(&dictionary).unwrap();
    for number in 5_000..5_100 {
        let message = order_message(number);
        let sent = shop.sender.pack(message.as_bytes()).unwrap();
        assert!(sent.len() < message.len() / 3, "{}", sent.len());
        assert!(!can_be_read(&sent, &message, &dictionary).unwrap());
    }
    // Compressed is not sealed: whoever has the dictionary opens it.
    let (message, dictionary_read) =
        (order_message(1), EncoderDictionary::parse(&dictionary).unwrap());
    let options = EncoderOptions::default();
    let packed = compress_with_dictionary(message.as_bytes(), &options, &dictionary_read);
    assert!(can_be_read(&packed, &message, &dictionary).unwrap());
}

#[test]
fn derived_the_demonstration_shows_each_refusal() {
    let lines = attacks().unwrap();
    let outcomes: Vec<&str> = lines[1..].iter().map(|line| line[38..].trim()).collect();
    let refused = "refused, changed on the way, or not from the other end";
    assert_eq!(outcomes, ["noise", refused, refused, "opened", "refused, it came already"]);
}

/// A dictionary made of a single one was taken without a word, and all the next ones took it.
#[test]
fn breaking_too_few_messages_to_learn_from_are_told() {
    for few in [1, 999] {
        let expected = format!(
            "messages in it: {few}. Learn again from a thousand or more, that look like those to come"
        );
        assert_eq!(advice_for(few), Some(expected));
    }
    assert_eq!(advice_for(1_000), None);
}
