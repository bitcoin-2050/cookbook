use std::fs;
use std::path::PathBuf;

use board::{GROUP, Member, PUBLIC_KEY, SHARE, sign_for_all};
use creation::{PURPOSE, SHARE_KEPT, make_key_together};
use files::with_ending;
use keys::read_public_key;
use meeting::{Meeting, Members};
use paper::Paper;
use signing::{check, text_to_sign};
use town::{Town, all_at_once, at_each_message, until_it_tells};

use super::*;

const ALL: [&str; 3] = ["ana", "ben", "eve"];
const TEXT: &str = "two of us agree";

fn folder_of(town: &Town, name: &str) -> PathBuf {
    town.folder.join(format!("key-{name}"))
}

/// What each of these gets, all at once, when each wants `needed_of` people to sign.
fn make_each(
    town: &Town,
    names: &[&str],
    needed_of: impl Fn(&str) -> usize + Sync,
) -> Vec<Result<(), String>> {
    all_at_once(names, |name| {
        let told = |line: &str| town.tell(&format!("{name}: {line}"));
        let (secret, people, folder) =
            (town.secret(name), town.people(name), folder_of(town, name));
        let made = make(&secret, &people, needed_of(name), &folder, town.patience, &told);
        let told = made.map_err(|error| error.to_string())?;
        let how_many = format!(". {} of {} sign", needed_of(name), ALL.join(", "));
        assert!(told.starts_with(&format!("{}: your share, and ", folder.display())), "{told}");
        assert!(told.ends_with(&how_many), "{told}");
        Ok(())
    })
}

/// These sign with what each of them keeps, and the signature is checked with the public key that everybody has.
fn sign_with_the_key(town: &mut Town, names: &[&str]) -> Result<(), String> {
    town.take_new_ports().unwrap();
    let town = &*town;
    let made = all_at_once(names, |name| {
        let (secret, members) = (town.secret(name), Members::read(&town.people(name)).unwrap());
        let told = |line: &str| town.tell(&format!("{name}: {line}"));
        let meeting =
            Meeting::gather("test", &secret, &members, names, town.patience, &told).unwrap();
        let member = Member::read(&folder_of(town, name)).unwrap();
        let signature = town.folder.join(format!("{}-{name}", names.join("-")));
        let mut paper = Paper::open(TEXT, *member.public_key(), &signature).unwrap();
        let signed = paper
            .sign_in(meeting, |meeting, paper| sign_for_all(meeting, &member, paper))
            .map_err(|error| error.to_string());
        signed.map(|()| signature)
    });
    let key = read_public_key(&folder_of(town, "ana").join(PUBLIC_KEY)).unwrap();
    made.into_iter().try_for_each(|signature| check(&key, &text_to_sign(TEXT), &signature?))
}

#[test]
fn passing_any_two_of_the_three_sign_with_the_key() {
    let mut town = Town::new(&ALL).unwrap();
    assert_eq!(make_each(&town, &ALL, |_| 2), [Ok(()), Ok(()), Ok(())]);
    for names in [["ana", "ben"], ["ana", "eve"], ["ben", "eve"]] {
        assert_eq!(sign_with_the_key(&mut town, &names), Ok(()), "{names:?}");
    }
}

#[test]
fn breaking_a_member_who_never_comes_leaves_no_key() {
    let town = Town::new(&ALL).unwrap();
    let absent = Err("eve did not come".to_owned());
    assert_eq!(make_each(&town, &["ana", "ben"], |_| 2), [absent.clone(), absent]);
    assert!(!folder_of(&town, "ana").exists() && !folder_of(&town, "ben").exists());
}

/// Eve has no room for her share at the end, and leaves: the others must not use a key that one of them may lack.
#[test]
fn breaking_a_member_who_stops_at_the_end_leaves_no_public_key() {
    let town = Town::new(&ALL).unwrap();
    let answers = all_at_once(&ALL, |name| {
        let (secret, members) = (town.secret(name), Members::read(&town.people(name)).unwrap());
        let meeting =
            Meeting::gather(PURPOSE, &secret, &members, &ALL, Town::SHORT, &|_| {}).unwrap();
        let folder =
            if name == "eve" { town.folder.join("nowhere/key") } else { folder_of(&town, name) };
        make_key_together(meeting, &members, 2, &folder).map_err(|error| error.to_string())
    });
    assert!(answers[2].as_ref().unwrap_err().contains("nowhere"), "{answers:?}");
    for (answer, name) in answers.iter().zip(["ana", "ben"]) {
        let refusal = answer.as_ref().unwrap_err();
        assert_eq!(refusal, "eve stopped, ask them why");
        assert!(folder_of(&town, name).join(SHARE).exists());
        assert!(!folder_of(&town, name).join(PUBLIC_KEY).exists());
    }
}

/// Eve waits for a word of Ana, who takes her time, when Ben stops. She used to look at the line of Ana alone: at three, each could wait for another one
/// for ever.
#[test]
fn breaking_one_who_stops_is_heard_while_another_says_nothing() {
    let town = Town::new(&ALL).unwrap();
    let answers = all_at_once(&ALL, |name| {
        let (secret, members) = (town.secret(name), Members::read(&town.people(name)).unwrap());
        let mut meeting =
            Meeting::gather(PURPOSE, &secret, &members, &ALL, Town::LONG, &|_| {}).unwrap();
        let start = std::time::Instant::now();
        match name {
            "ana" => std::thread::sleep(std::time::Duration::from_secs(6)),
            "ben" => {
                meeting.until_done(|_| Err::<(), _>("no room left".into())).unwrap_err();
            }
            _ => {
                let error = meeting.exchange("word", |_| Ok(Vec::new())).err().unwrap();
                assert_eq!(error.to_string(), "ben stopped, ask them why");
            }
        }
        start.elapsed()
    });
    assert!(answers[2] < answers[0], "{answers:?}");
}

#[test]
fn breaking_members_who_want_two_different_keys_are_told() {
    let town = Town::new(&ALL).unwrap();
    let answers = make_each(&town, &ALL, |name| if name == "ben" { 3 } else { 2 });
    assert_eq!(answers[0], Err("ben has another number: 3 of 3".to_owned()));
    assert_eq!(answers[1], Err("ana has another number: 2 of 3".to_owned()));
    let one = make_each(&town, &["ana"], |_| 1);
    assert_eq!(one, [Err("1 of 3 people: from 2 to all of them must sign".to_owned())]);
    assert!(run(&["one".into()]).unwrap_err().to_string().starts_with("usage: "));
}

/// The line between Ana and Eve is cut at each of the messages in turn, and is good again at once: they call again by themselves.
#[test]
fn passing_a_line_cut_anywhere_ends_with_a_share_for_each() {
    cut_everywhere(true, |town, place| {
        let answers = make_each(town, &ALL, |_| 2);
        assert_eq!(answers, [Ok(()), Ok(()), Ok(())], "{place} {:#?}", town.take_told());
        assert_eq!(sign_with_the_key(town, &["ana", "eve"]), Ok(()), "{place}");
        assert_eq!(sign_with_the_key(town, &["ben", "eve"]), Ok(()), "{place}");
    });
}

/// The same, and the line does not come back. Whoever has the public key may use it at once: the shares of all must be there. The others were told to
/// erase theirs. Now they keep it, and the next day all have the same key.
#[test]
fn breaking_a_key_that_somebody_may_use_loses_no_share() {
    cut_everywhere(false, |town, place| {
        let answers = make_each(town, &ALL, |_| 2);
        let has = |name: &str, file: &str| folder_of(town, name).join(file).exists();
        let is_used = ALL.iter().any(|name| has(name, PUBLIC_KEY));
        for (answer, name) in answers.iter().zip(ALL) {
            assert!(
                !is_used || has(name, SHARE),
                "{place}: the key is used, and {name} has no share"
            );
            let is_kept = answer.as_ref().is_err_and(|refusal| refusal.contains("Keep yours"));
            assert_eq!(is_kept, has(name, SHARE) && !has(name, PUBLIC_KEY), "{place}: {answer:?}");
        }
        town.take_new_ports().unwrap();
        town.patience = Town::LONG;
        assert_eq!(make_each(town, &ALL, |_| 2), [Ok(()), Ok(()), Ok(())], "{place}, the next day");
        assert_eq!(sign_with_the_key(town, &["ana", "eve"]), Ok(()), "{place}, the next day");
    });
}

/// Whoever holds the line keeps Ana's last word from Eve. Ana and Ben have a good key: Eve was told to erase her share, and Ben too if his line was the
/// one. With two shares erased, nobody would sign again.
#[test]
fn breaking_the_last_word_kept_back_loses_no_share() {
    let mut town = Town::new(&ALL).unwrap();
    town.cut_the_last_word(("eve", "ana"), 3, SHARE_KEPT, false).unwrap();
    let answers = make_each(&town, &ALL, |_| 2);
    assert_eq!(answers[0], Ok(()));
    let refusal = answers[2].clone().unwrap_err();
    let advice = ". Do not use this key yet: somebody may miss a share. Keep yours: somebody may use the key. Run this again, all of you";
    assert!(refusal.ends_with(advice), "{refusal}");
    let share = fs::read(folder_of(&town, "eve").join(SHARE)).unwrap();
    assert!(!folder_of(&town, "eve").join(PUBLIC_KEY).exists());

    town.take_new_ports().unwrap();
    assert_eq!(make_each(&town, &ALL, |_| 2), [Ok(()), Ok(()), Ok(())]);
    let there = format!("ana: {}: this key is good. ", folder_of(&town, "ana").display());
    assert!(town.take_told().iter().any(|line| line.starts_with(&there)));
    assert_eq!(fs::read(folder_of(&town, "eve").join(SHARE)).unwrap(), share);
    assert_eq!(sign_with_the_key(&mut town, &["ana", "eve"]), Ok(()));
}

#[test]
fn passing_a_program_that_stopped_before_the_shares_runs_again_and_has_its_own() {
    the_power_goes_off_when_it_tells("waiting for ana");
}

#[test]
fn passing_a_program_that_stopped_once_it_had_its_share_runs_again_and_ends() {
    the_power_goes_off_when_it_tells("Waiting for them");
}

/// At Eve's. She runs the program again, while the others wait.
fn the_power_goes_off_when_it_tells(words: &str) {
    cut_everywhere(true, |town, place| {
        let answers = all_at_once(&ALL, |name| {
            if name != "eve" {
                return make_each(town, &[name], |_| 2).remove(0);
            }
            let (secret, people, folder) =
                (town.secret("eve"), town.people("eve"), folder_of(town, "eve"));
            let makes =
                |patience, told: &dyn Fn(&str)| make(&secret, &people, 2, &folder, patience, told);
            // Not every cut comes at a moment when she tells these words: then she has ended.
            let ended = until_it_tells(words, |told| makes(town.patience, told));
            let ended = ended.unwrap_or_else(|| makes(Town::BACK, &|line| town.tell(line)));
            ended.map(|_| ()).map_err(|error| error.to_string())
        });
        assert_eq!(answers, [Ok(()), Ok(()), Ok(())], "{place}: {:#?}", town.take_told());
        let signed = sign_with_the_key(town, &["ana", "eve"]);
        assert_eq!(signed, Ok(()), "{place}: {:#?}", town.take_told());
    });
}

/// Plays `work` in a town for each message of each side, where the line between Ana and Eve is cut at this message.
fn cut_everywhere(comes_back: bool, work: impl Fn(&mut Town, &str) + Sync) {
    const MOST_MESSAGES: usize = 16;
    at_each_message(MOST_MESSAGES, |side, place| {
        let mut town = Town::new(&ALL).unwrap();
        town.patience = if comes_back { Town::LONG } else { Town::SHORT };
        let cuts = move |who, said| who == side && said == place;
        town.cut_the_line("eve", "ana", comes_back, cuts).unwrap();
        work(&mut town, &format!("message {place} of {side:?}"));
    });
}

/// The power went off in the middle of the last file. What was begun is no share, and stops nobody.
#[test]
fn neutral_a_share_that_was_not_written_to_the_end_is_not_there() {
    let town = Town::new(&ALL).unwrap();
    // What says that a folder is being written, then this folder.
    let sign = with_ending(&folder_of(&town, "ana"), ".0123456789abcdef.being-written");
    let unfinished = with_ending(&sign, ".folder");
    fs::write(&sign, "").unwrap();
    fs::create_dir(&unfinished).unwrap();
    fs::write(unfinished.join(GROUP), "80ab").unwrap();
    assert_eq!(make_each(&town, &ALL, |_| 2), [Ok(()), Ok(()), Ok(())]);
    assert!(!unfinished.exists() && !sign.exists());
}

/// They have a good key, and Eve lost her share, or has that of another key: each is told, and no folder is touched.
#[test]
fn breaking_folders_that_do_not_go_together_are_left_as_they_are() {
    let mut town = Town::new(&ALL).unwrap();
    assert_eq!(make_each(&town, &ALL, |_| 2), [Ok(()), Ok(()), Ok(())]);
    let share = fs::read(folder_of(&town, "ana").join(SHARE)).unwrap();
    let eve = folder_of(&town, "eve");
    board::deal(&town.members().unwrap(), 2, &town.folder.join("dealt")).unwrap();

    fs::remove_dir_all(&eve).unwrap();
    town.take_new_ports().unwrap();
    let refused = Err("ana has a key that is good, and eve has no share of it there. For another key, take new folders".to_owned());
    assert_eq!(make_each(&town, &ALL, |_| 2), [refused.clone(), refused.clone(), refused]);
    assert!(!eve.exists());

    fs::rename(town.folder.join("dealt/eve"), &eve).unwrap();
    town.take_new_ports().unwrap();
    let refused = Err("ana and eve have shares of two keys: take new folders".to_owned());
    assert_eq!(make_each(&town, &ALL, |_| 2), [refused.clone(), refused.clone(), refused]);
    assert_eq!(fs::read(folder_of(&town, "ana").join(SHARE)).unwrap(), share);
}

/// Eve says the keys of Ben as hers: she cannot prove that she has them.
#[test]
fn breaking_keys_that_a_member_cannot_prove_are_refused() {
    let town = Town::new(&ALL).unwrap();
    let answers = all_at_once(&ALL, |name| {
        let (secret, members) = (town.secret(name), Members::read(&town.people(name)).unwrap());
        let mut meeting =
            Meeting::gather(PURPOSE, &secret, &members, &ALL, Town::SHORT, &|_| {}).unwrap();
        if name == "eve" {
            meeting.agree_on("number", b"2 of 3").unwrap();
            meeting.exchange("have", |_| Ok(Vec::new())).unwrap();
            meeting.exchange("part", |_| Ok(vec![7; 32])).unwrap();
            // Something of the right length, that proves nothing.
            let false_keys = [members.people[1].key.to_bytes(); 2].concat();
            meeting.exchange("keys", |_| Ok([&false_keys[..], &[1; 131]].concat())).unwrap();
            return Err("the thief".to_owned());
        }
        make_key_together(meeting, &members, 2, &folder_of(&town, name))
            .map_err(|error| error.to_string())
    });
    for (answer, name) in answers.iter().zip(["ana", "ben"]) {
        let refusal = answer.as_ref().unwrap_err();
        assert!(refusal.starts_with("the proof of member 3: "), "{refusal}");
        assert!(!folder_of(&town, name).exists());
    }
}

#[test]
fn neutral_a_folder_that_is_there_is_left_as_it_is() {
    let town = Town::new(&ALL).unwrap();
    let folder = folder_of(&town, "ana");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join(SHARE), "of last year").unwrap();
    let start = std::time::Instant::now();
    let refusal = make_each(&town, &["ana"], |_| 2)[0].clone().unwrap_err();
    assert!(
        refusal.ends_with("there is a file of this name already: take another name"),
        "{refusal}"
    );
    assert!(start.elapsed() < Town::SHORT.to_come);
    assert_eq!(fs::read(folder.join(SHARE)).unwrap(), b"of last year");
}

/// What each proves is checked at their place in the order of the names: with `Ben` before `ana` for one and after her for another, no key is made.
#[test]
fn neutral_capitals_do_not_change_the_places() {
    let names = ["ana", "Ben", "Eve"];
    let town = Town::new(&names).unwrap();
    let shares = all_at_once(&names, |name| {
        let (secret, people) = (town.secret(name), town.people(name));
        let folder = folder_of(&town, name);
        let made = make(&secret, &people, 2, &folder, town.patience, &|line| town.tell(line));
        assert!(made.unwrap().ends_with("2 of ana, Ben, Eve sign"));
        fs::read_to_string(folder.join(SHARE)).unwrap()
    });
    let numbers: Vec<&str> = shares.iter().map(|share| share.split(' ').next().unwrap()).collect();
    assert_eq!(numbers, ["1", "2", "3"]);
}

#[test]
fn inverse_two_creations_give_two_keys() {
    let keys = [0, 1].map(|_| {
        let town = Town::new(&ALL).unwrap();
        assert_eq!(make_each(&town, &ALL, |_| 2), [Ok(()), Ok(()), Ok(())]);
        fs::read(folder_of(&town, "ana").join(PUBLIC_KEY)).unwrap()
    });
    assert_ne!(keys[0], keys[1]);
}

#[test]
fn derived_everybody_has_one_key_and_a_share_that_nobody_else_reads() {
    let town = Town::new(&ALL).unwrap();
    assert_eq!(make_each(&town, &ALL, |_| 3), [Ok(()), Ok(()), Ok(())]);
    let read = |name: &str, file: &str| fs::read(folder_of(&town, name).join(file)).unwrap();
    for file in [PUBLIC_KEY, GROUP] {
        assert!(ALL.iter().all(|name| read(name, file) == read("ana", file)));
    }
    assert_ne!(read("ana", SHARE)[2..], read("ben", SHARE)[2..]);
    #[cfg(unix)]
    for name in ALL {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(folder_of(&town, name).join(SHARE)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

/// What the page shows, attack by attack.
#[test]
fn derived_the_demonstration_refuses_every_attack() {
    let expected = "\
the three make a key:     a share for each, and one key
somebody listens:         a share for each, and one key, and they read nothing
they cut the last word:   a share for each, and one key, once the line is back
they stand in the middle: Eve learns: ana: this is not ana: another program answers here, or somebody stands in the middle
they call with their key: not let in, and a share for each, and one key
Ben does not come:        no key. Ana learns: ben did not come";
    assert_eq!(demonstration::run().unwrap(), expected);
}
