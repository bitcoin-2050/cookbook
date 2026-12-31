use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use board::{GROUP, PUBLIC_KEY, SHARE};
use keys::read_public_key;
use known_peer::{call, read_secret_key};
use order::PURPOSE;
use paper::PART_GIVEN;
use signing::{check, text_to_sign};
use town::{Town, all_at_once, at_each_message};

use super::*;

const TEXT: &str = "two of us agree";

/// Three people, each with a share. Removed at the end.
struct Club {
    town: Town,
}

impl Club {
    fn new() -> Self {
        let town = Town::new(&["ana", "ben", "eve"]).unwrap();
        deal(&town.members().unwrap(), 2, &town.folder.join("dealt")).unwrap();
        Self { town }
    }

    fn share(&self, name: &str) -> PathBuf {
        self.town.folder.join("dealt").join(name)
    }

    /// What each of these gets, each with the text that they read.
    fn sign(&mut self, signers: &[(&str, &str)]) -> Vec<Result<Vec<u8>, String>> {
        self.town.take_new_ports().unwrap();
        for (name, _) in signers {
            fs::remove_file(self.town.folder.join(format!("signature-{name}"))).ok();
        }
        self.sign_again(signers)
    }

    /// The same, with what each of them has on their disk from the last time.
    fn sign_again(&self, signers: &[(&str, &str)]) -> Vec<Result<Vec<u8>, String>> {
        let names: Vec<&str> = signers.iter().map(|(name, _)| *name).collect();
        let text_of = |name: &str| signers.iter().find(|(other, _)| *other == name).unwrap().1;
        all_at_once(&names, |name| {
            let signature = self.town.folder.join(format!("signature-{name}"));
            let order = Order {
                secret: &self.town.secret(name),
                people: &self.town.people(name),
                share: &self.share(name),
                text: text_of(name),
                signature: &signature,
                with: names.iter().copied().filter(|other| *other != name).collect(),
            };
            let signed = order.sign(self.town.patience, &|line| self.town.tell(line));
            signed.map(|_| fs::read(&signature).unwrap()).map_err(|error| error.to_string())
        })
    }

    fn accepts(&self, text: &str, signature: &[u8]) -> bool {
        let path = self.town.folder.join("to-check");
        fs::write(&path, signature).unwrap();
        let key = read_public_key(&self.share("ben").join(PUBLIC_KEY)).unwrap();
        check(&key, &text_to_sign(text), &path).is_ok()
    }
}

#[test]
fn passing_any_two_of_the_three_sign_for_all_and_the_three_too() {
    let mut club = Club::new();
    for names in [&["ana", "ben"][..], &["ana", "eve"], &["ben", "eve"], &["ana", "ben", "eve"]] {
        let signers: Vec<(&str, &str)> = names.iter().map(|name| (*name, TEXT)).collect();
        let answers = club.sign(&signers);
        let first = answers[0].clone().unwrap();
        assert!(club.accepts(TEXT, &first), "{names:?}");
        assert!(answers.iter().all(|answer| *answer == Ok(first.clone())), "{names:?}");
    }
}

#[test]
fn passing_three_out_of_five_sign_and_two_do_not() {
    let names = ["ana", "ben", "eve", "joe", "zoe"];
    let town = Town::new(&names).unwrap();
    deal(&town.members().unwrap(), 3, &town.folder.join("dealt")).unwrap();
    let mut club = Club { town };
    let answers = club.sign(&[("ana", TEXT), ("eve", TEXT), ("zoe", TEXT)]);
    assert!(club.accepts(TEXT, answers[0].as_ref().unwrap()));
    let refused = Err("3 of you must sign: name the others".to_owned());
    assert_eq!(club.sign(&[("ana", TEXT), ("eve", TEXT)]), [refused.clone(), refused]);
}

/// The share came on a USB key, that knows nothing of who may read a file. Whoever has it signs as Ana.
#[cfg(unix)]
#[test]
fn breaking_a_share_that_others_can_read_signs_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let mut club = Club::new();
    let share = club.share("ana").join(SHARE);
    fs::set_permissions(&share, fs::Permissions::from_mode(0o644)).unwrap();
    let refused = club.sign(&[("ana", TEXT)]);
    let path = share.display();
    let expected = format!("{path}: others can read this share: chmod 600 {path}");
    assert_eq!(refused, [Err(expected)]);
    fs::set_permissions(&share, fs::Permissions::from_mode(0o600)).unwrap();
    let refused = club.sign(&[("ana", TEXT)]);
    assert_eq!(refused, [Err("2 of you must sign: name the others".to_owned())]);
}

/// The line between Ana and Eve is cut at each of the messages in turn, and is good again at once.
#[test]
fn passing_a_line_cut_anywhere_ends_with_a_signature_for_both() {
    cut_everywhere(true, |club, place| {
        for answer in club.sign_again(&[("ana", TEXT), ("eve", TEXT)]) {
            assert!(club.accepts(TEXT, &answer.unwrap()), "{place}");
        }
    });
}

/// The same, and the line does not come back: whoever has no signature knows whether the other may have one. The next day, both have it.
#[test]
fn breaking_who_has_no_signature_knows_that_the_other_may_have_one() {
    cut_everywhere(false, |club, place| {
        let answers = club.sign_again(&[("ana", TEXT), ("eve", TEXT)]);
        for (mine, theirs, name) in [(0, 1, "eve"), (1, 0, "ana")] {
            let Err(refusal) = &answers[mine] else { continue };
            let warning =
                format!("You gave your part: {name} may have the signature, and you do not.");
            if answers[theirs].is_ok() {
                assert!(refusal.contains(&warning), "{place}: {refusal}");
            }
        }
        club.town.take_new_ports().unwrap();
        club.town.patience = Town::LONG;
        for answer in club.sign_again(&[("ana", TEXT), ("eve", TEXT)]) {
            assert!(club.accepts(TEXT, &answer.unwrap()), "{place}, the next day");
        }
    });
}

/// Whoever holds the line lets Eve's part go by, and keeps Ana's: she has the signature, and Eve does not. Eve used to read "Start again", and would have
/// signed a second payment.
#[test]
fn breaking_the_last_word_kept_back_is_told_and_comes_the_next_day() {
    let mut club = Club::new();
    club.town.cut_the_last_word(("eve", "ana"), 2, PART_GIVEN, false).unwrap();
    let answers = club.sign_again(&[("ana", TEXT), ("eve", TEXT)]);
    let ana = answers[0].clone().unwrap();
    assert!(club.accepts(TEXT, &ana));
    let expected = "ana did not come back. You gave your part: ana may have the signature, and you do not. \
        Count this text as signed, and run this again to get it";
    assert_eq!(answers[1], Err(expected.to_owned()));

    club.town.take_new_ports().unwrap();
    assert_eq!(club.sign_again(&[("ana", TEXT), ("eve", TEXT)])[1], Ok(ana));
}

/// Plays `work` in a club for each message of each side, where the line between Ana and Eve is cut at this message.
fn cut_everywhere(comes_back: bool, work: impl Fn(&mut Club, &str) + Sync) {
    const MOST_MESSAGES: usize = 13;
    at_each_message(MOST_MESSAGES, |side, place| {
        let mut club = Club::new();
        club.town.patience = if comes_back { Town::LONG } else { Town::SHORT };
        let cuts = move |who, said| who == side && said == place;
        club.town.cut_the_line("eve", "ana", comes_back, cuts).unwrap();
        work(&mut club, &format!("message {place} of {side:?}"));
    });
}

/// Eve is of the club, and two of the others meet without her. What said so was lost when the line closed at once, on some systems.
#[test]
fn breaking_a_member_who_calls_a_meeting_without_them_reads_why() {
    let club = Club::new();
    let answers = all_at_once(&["ana", "eve"], |name| {
        if name == "ana" {
            let order = Order {
                secret: &club.town.secret(name),
                people: &club.town.people(name),
                share: &club.share(name),
                text: TEXT,
                signature: &club.town.folder.join("signature-ana"),
                with: vec!["ben"],
            };
            return order.sign(club.town.patience, &|_| {}).unwrap_err().to_string();
        }
        let ana = club.town.members().unwrap().people[0].clone();
        let key = read_secret_key(&club.town.secret(name)).unwrap();
        let address = club.town.ports["ana"].to_string();
        let mut line = loop {
            match call(&address, PURPOSE, &key, &ana) {
                Ok(line) => break line,
                Err(_) => thread::sleep(Duration::from_millis(20)), // she starts now
            }
        };
        line.say("where", &[0; 40]).unwrap();
        line.hear_any().unwrap_err().to_string()
    });
    let expected = "the other end says no: ana: this meeting is without you";
    assert_eq!(answers, ["ben did not come", expected]);
}

#[test]
fn breaking_two_texts_give_no_signature() {
    let mut club = Club::new();
    let answers = club.sign(&[("ana", TEXT), ("ben", "pay it all to Ben")]);
    let expected =
        ["ben has another text: pay it all to Ben", "ana has another text: two of us agree"];
    assert_eq!(answers, expected.map(|text| Err(text.to_owned())));
}

/// It is told at once, before the others are there: the program used to wait for them first.
#[test]
fn breaking_a_share_that_is_damaged_or_of_another_group_is_told_at_once() {
    let (mut ours, theirs) = (Club::new(), Club::new());
    let share = ours.share("ana").join(SHARE);
    let good = fs::read(&share).unwrap();
    let refused = |why: &str| Err(format!("{}: {why}", share.display()));

    fs::copy(theirs.share("ana").join(SHARE), &share).unwrap();
    let not_ours = "the secret share does not match the commitment";
    let start = std::time::Instant::now();
    assert_eq!(ours.sign(&[("ana", TEXT)]), [refused(not_ours)]);
    assert!(start.elapsed() < Town::SHORT.to_come);
    let mut damaged = good.clone();
    damaged[40] = if damaged[40] == b'7' { b'8' } else { b'7' };
    fs::write(&share, damaged).unwrap();
    assert_eq!(ours.sign(&[("ana", TEXT)]), [refused(not_ours)]);
    for not_a_share in ["", "1", "0 00", "1 80ab"] {
        fs::write(&share, not_a_share).unwrap();
        assert_eq!(ours.sign(&[("ana", TEXT)]), [refused("this is not a share")], "{not_a_share}");
    }
    let group = ours.share("ben").join(GROUP);
    fs::write(&group, "80ab").unwrap();
    let refused = Err(format!("{}: this is not a group", group.display()));
    assert_eq!(ours.sign(&[("ben", TEXT)]), [refused]);
}

#[test]
fn breaking_one_share_used_twice_signs_nothing() {
    let mut club = Club::new();
    fs::copy(club.share("eve").join(SHARE), club.share("ana").join(SHARE)).unwrap();
    let refused = Err("two of you have the same share: each needs their own".to_owned());
    assert_eq!(club.sign(&[("ana", TEXT), ("eve", TEXT)]), [refused.clone(), refused]);
}

#[test]
fn breaking_a_key_for_one_or_for_more_people_than_there_are_is_not_dealt() {
    let club = Club::new();
    for needed in [0, 1, 4] {
        let folder = club.town.folder.join("new");
        let error = deal(&club.town.members().unwrap(), needed, &folder).unwrap_err().to_string();
        assert_eq!(error, format!("{needed} of 3 people: from 2 to all of them must sign"));
        assert!(!folder.exists());
    }
    let dealt = club.town.folder.join("dealt");
    let error = deal(&club.town.members().unwrap(), 2, &dealt).unwrap_err().to_string();
    let taken = "there is a file of this name already: take another name";
    assert_eq!(error, format!("{}: {taken}", dealt.display()));
    assert_eq!(run(&["sign".into()]).unwrap_err().to_string(), USAGE);
}

/// `Ben` came before `ana`, as capital letters do for a computer: Ana thought that nobody would have to call her.
#[test]
fn neutral_capitals_do_not_change_the_order_of_the_names() {
    let town = Town::new(&["Ben", "ana", "Eve"]).unwrap();
    let members = town.members().unwrap();
    assert_eq!(members.names(), ["ana", "Ben", "Eve"]);
    deal(&members, 2, &town.folder.join("dealt")).unwrap();
    let mut club = Club { town };
    // Eve comes last, and needs no address.
    club.town.ports.remove("Eve");
    for pair in [["ana", "Ben"], ["Ben", "Eve"]] {
        let answers = club.sign(&pair.map(|name| (name, TEXT)));
        let signature = fs::read(club.town.folder.join("signature-Ben")).unwrap();
        assert_eq!(answers, [Ok(signature.clone()), Ok(signature)], "{pair:?}");
    }
}

/// Two groups of the same people: a member of one and a member of the other sign nothing.
#[test]
fn neutral_two_keys_do_not_mix() {
    let mut club = Club::new();
    let other = club.town.folder.join("other");
    deal(&club.town.members().unwrap(), 2, &other).unwrap();
    fs::remove_dir_all(club.share("eve")).unwrap();
    fs::rename(other.join("eve"), club.share("eve")).unwrap();
    for (answer, name) in club.sign(&[("ana", TEXT), ("eve", TEXT)]).iter().zip(["eve", "ana"]) {
        let refusal = answer.as_ref().unwrap_err();
        assert!(refusal.starts_with(&format!("{name} has another key: ")), "{refusal}");
    }
}

#[test]
fn inverse_the_signature_is_good_for_its_text_alone() {
    let mut club = Club::new();
    let answers = club.sign(&[("ana", TEXT), ("eve", TEXT)]);
    assert!(!club.accepts("something else", answers[0].as_ref().unwrap()));
}

#[cfg(unix)]
#[test]
fn derived_nobody_else_reads_a_share() {
    use std::os::unix::fs::PermissionsExt;
    let club = Club::new();
    for name in ["ana", "ben", "eve"] {
        let mode = fs::metadata(club.share(name).join(SHARE)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

/// What the page shows, attack by attack.
#[test]
fn derived_the_demonstration_refuses_every_attack() {
    let expected = "\
Ana and Eve sign:         a good signature
Ben and Eve sign:         a good signature
somebody listens:         a good signature, and they read nothing
they cut the last word:   a good signature, once the line is back
they stand in the middle: Eve learns: ana: this is not ana: another program answers here, or somebody stands in the middle
they call with their key: not let in, and a good signature
one share, twice:         two of you have the same share: each needs their own";
    assert_eq!(demonstration::run().unwrap(), expected);
}
