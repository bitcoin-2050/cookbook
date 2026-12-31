use std::fs;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

use contract::PURPOSE;
use files::with_ending;
use keys::read_public_key;
use known_peer::{Door, People, read_secret_key, serve};
use meeting::{Meeting, Members};
use paper::PART_GIVEN;
use signing::{check, text_to_sign};
use town::{PORTS, Town, all_at_once, at_each_message, until_it_tells};

use super::*;

const TEXT: &str = "we agree";

/// What each of them gets, all at once: the file of the result, without its ending.
fn sign_each(
    town: &Town,
    names: &[&str],
    result: &str,
    text_of: impl Fn(&str) -> String + Sync,
) -> Vec<Result<PathBuf, String>> {
    all_at_once(names, |name| {
        let result = town.folder.join(format!("{result}-{name}"));
        let told = |line: &str| town.tell(line);
        let signed = sign(
            &town.secret(name),
            &town.people(name),
            &text_of(name),
            &result,
            town.patience,
            &told,
        );
        signed.map(|_| result).map_err(|error| error.to_string())
    })
}

fn all_read(text: &str) -> impl Fn(&str) -> String + Sync {
    move |_| text.to_owned()
}

fn verified(result: &Path, text: &str) -> Result<(), String> {
    let joint_key = read_public_key(&with_ending(result, ".public")).unwrap();
    check(&joint_key, &text_to_sign(text), &with_ending(result, ".signature"))
}

fn bytes_of(result: &Path, ending: &str) -> Vec<u8> {
    fs::read(with_ending(result, ending)).unwrap()
}

#[test]
fn passing_two_or_five_people_have_the_same_good_signature() {
    for names in [&["ana", "ben"][..], &["ana", "ben", "eve", "joe", "zoe"]] {
        let town = Town::new(names).unwrap();
        let results: Vec<PathBuf> = sign_each(&town, names, "agreed", all_read(TEXT))
            .into_iter()
            .map(Result::unwrap)
            .collect();
        for result in &results {
            verified(result, TEXT).unwrap();
            assert_eq!(bytes_of(result, ".signature"), bytes_of(&results[0], ".signature"));
        }
    }
}

#[test]
fn passing_a_name_may_have_a_space_in_it() {
    let names = ["Anne Marie", "ben"];
    let town = Town::new(&names).unwrap();
    for answer in sign_each(&town, &names, "agreed", all_read(TEXT)) {
        assert_eq!(verified(&answer.unwrap(), TEXT), Ok(()));
    }
}

/// When nothing goes wrong, everybody hears the last word of the others, and nobody leaves without them.
#[test]
fn neutral_a_meeting_without_trouble_tells_three_things() {
    let town = Town::new(&["ana", "ben"]).unwrap();
    let result = sign_each(&town, &["ana", "ben"], "agreed", all_read(TEXT))[0].clone().unwrap();
    let signed = |name: &str| {
        let signature = with_ending(&result.with_file_name(format!("agreed-{name}")), ".signature");
        format!("{}: signed. Waiting until all have it", signature.display())
    };
    let mut told = town.take_told();
    told.retain(|line| !line.starts_with("a stranger calls. ")); // who tries whether a port is open
    told.sort();
    let mut expected = [
        signed("ana"),
        signed("ben"),
        "waiting for ana".to_owned(),
        "waiting for ben".to_owned(),
        PART_GIVEN.to_owned(),
        PART_GIVEN.to_owned(),
    ];
    expected.sort();
    assert_eq!(told, expected);
}

/// With three people or more, the first who left was told as a line that was cut, under a signature that all had.
#[test]
fn neutral_whoever_leaves_at_the_end_is_not_told_as_a_cut() {
    let names = ["ana", "ben", "eve", "joe", "zoe"];
    for round in 0..6 {
        let town = Town::new(&names).unwrap();
        for answer in sign_each(&town, &names, "agreed", all_read(TEXT)) {
            assert_eq!(verified(&answer.unwrap(), TEXT), Ok(()));
        }
        let told = town.take_told();
        assert!(!told.iter().any(|line| line.contains("the line is cut")), "{round}: {told:?}");
    }
}

/// A port that the system may give to a call that goes out could be gone before Ben listens there: Ana would wait for him in vain.
#[test]
fn neutral_the_ports_of_a_town_are_given_to_nobody_else() {
    let mut town = Town::new(&["ana", "ben", "eve"]).unwrap();
    let mut seen = std::collections::HashSet::new();
    for _ in 0..50 {
        town.take_new_ports().unwrap();
        for address in town.ports.values() {
            assert!(PORTS.contains(&address.port()), "{address}");
            assert!(seen.insert(*address), "{address} comes twice");
        }
    }
}

/// The two texts are shown, and not only that they differ.
#[test]
fn breaking_two_texts_make_no_signature_and_are_told() {
    let town = Town::new(&["ana", "ben"]).unwrap();
    let answers = sign_each(&town, &["ana", "ben"], "agreed", |name| {
        if name == "ana" { "ten coins".to_owned() } else { "a hundred coins".to_owned() }
    });
    let expected = ["ben has another text: a hundred coins", "ana has another text: ten coins"];
    assert_eq!(answers, expected.map(|text| Err(text.to_owned())));
}

/// Ben has the key of somebody else under the name of Ana.
/// Its lines would move after both have signed, under a good signature: nobody is called.
#[test]
fn breaking_a_contract_of_several_lines_is_not_signed_as_a_text() {
    let town = Town::new(&["ana", "ben"]).unwrap();
    let text = "the boat for 9,000 euros\n2 oars";
    let result = town.folder.join("agreed");
    let (secret, people) = (town.secret("ana"), town.people("ana"));
    let refusal = sign(&secret, &people, text, &result, town.patience, &|_| {}).unwrap_err();
    let start =
        "this text has several lines, columns, or two spaces side by side, and its signature";
    assert!(refusal.to_string().starts_with(start), "{refusal}");
}

/// The price of the boat shows 9,000 on the screen of Ana, and says something else.
#[test]
fn breaking_a_contract_that_does_not_read_as_it_shows_is_not_signed() {
    let town = Town::new(&["ana", "ben"]).unwrap();
    let result = town.folder.join("agreed");
    let (secret, people) = (town.secret("ana"), town.people("ana"));
    let text = "the boat for \u{202e}000,9\u{202c} euros";
    let refusal = sign(&secret, &people, text, &result, town.patience, &|_| {}).unwrap_err();
    let shown = "the boat for <U+202E>000,9<U+202C> euros. Write it again without them";
    assert!(refusal.to_string().ends_with(shown), "{refusal}");
}

#[test]
fn breaking_the_wrong_key_of_the_other_is_told_as_such() {
    let town = Town::new(&["ana", "ben", "joe"]).unwrap();
    for name in ["ana", "ben"] {
        fs::remove_file(town.people(name).join("joe.public")).unwrap();
    }
    fs::copy(town.folder.join("joe.public"), town.people("ben").join("ana.public")).unwrap();
    let answers = sign_each(&town, &["ana", "ben"], "agreed", all_read(TEXT));
    assert_eq!(answers[0], Err("ben did not come".to_owned()));
    let expected =
        "ana: this is not ana: another program answers here, or somebody stands in the middle";
    assert_eq!(answers[1], Err(expected.to_owned()));
}

#[test]
fn breaking_somebody_who_never_comes_is_named() {
    let town = Town::new(&["ana", "ben", "eve"]).unwrap();
    let answers = sign_each(&town, &["ana", "ben"], "agreed", all_read(TEXT));
    assert_eq!(answers, [Err("eve did not come".to_owned()), Err("eve did not come".to_owned())]);
    assert!(!town.folder.join("agreed-ana.public").exists());
}

/// Ana has waited long enough, and says so to whoever is on the line. Ben read there that "ben did not come", and he was there.
#[test]
fn breaking_whoever_comes_too_late_is_told_that_they_are_late() {
    let town = Town::new(&["ana", "ben"]).unwrap();
    let address = fs::read_to_string(town.people("ben").join("addresses")).unwrap();
    let address = address.lines().find_map(|line| line.strip_prefix("ana ")).unwrap().to_owned();
    let friends = People::in_folder(&town.people("ana")).unwrap();
    let door = Door::new(PURPOSE, read_secret_key(&town.secret("ana")).unwrap(), friends);
    let listener = TcpListener::bind(address).unwrap();
    thread::spawn(move || {
        serve(&listener, &Arc::new(door), |_, caller| {
            let mut ben = caller.unwrap();
            ben.decline("ben did not come").unwrap();
            ben.hang_up().ok(); // as she does it: a line that closes at once may lose what was said last
        })
    });
    let answers = sign_each(&town, &["ben"], "agreed", all_read(TEXT));
    let words = "you came too late, or your line is too slow: the others no longer wait";
    assert_eq!(answers[0].as_ref().unwrap_err(), words);
}

/// At the end of the wait, a last call that fails and the clock used to give two different answers, whichever came first.
#[test]
fn breaking_somebody_who_never_answers_is_named_in_one_way() {
    let town = Town::new(&["ana", "ben"]).unwrap();
    let patience = Patience { to_come: std::time::Duration::from_millis(300), ..Town::SHORT };
    for _ in 0..20 {
        let result = town.folder.join("agreed-ben");
        let (secret, people) = (town.secret("ben"), town.people("ben"));
        let answer = sign(&secret, &people, TEXT, &result, patience, &|_| {});
        assert_eq!(answer.unwrap_err().to_string(), "ana did not come");
    }
}

/// One side used to have the signature when the other learned that its file was there already.
#[test]
fn breaking_a_result_that_is_there_already_is_told_before_anybody_signs() {
    let town = Town::new(&["ana", "ben"]).unwrap();
    fs::write(town.folder.join("agreed-ana.signature"), "of last year").unwrap();
    let answers = sign_each(&town, &["ana", "ben"], "agreed", all_read(TEXT));
    let refusal = answers[0].as_ref().unwrap_err();
    assert!(refusal.ends_with("there is a file of this name already: take another name"));
    assert_eq!(answers[1].as_ref().unwrap_err(), "ana did not come");
    assert!(!town.folder.join("agreed-ben.signature").exists());
    assert_eq!(fs::read(town.folder.join("agreed-ana.signature")).unwrap(), b"of last year");
}

#[test]
fn breaking_a_folder_that_makes_no_sense_is_refused_in_words() {
    let town = Town::new(&["ana", "ben"]).unwrap();
    let refusal =
        |name: &str| sign_each(&town, &[name], "agreed", all_read(TEXT))[0].clone().unwrap_err();
    let addresses = town.people("ana").join("addresses");
    for (lines, expected) in
        [("ana", "a line is a name, then an address"), ("ben 127.0.0.1:1", "no address for ana")]
    {
        fs::write(&addresses, lines).unwrap();
        assert_eq!(refusal("ana"), format!("{}: {expected}", addresses.display()));
    }
    fs::write(&addresses, "ana 7521").unwrap();
    let expected = "7521: an address is a computer and a port, 203.0.113.7:7521";
    assert_eq!(refusal("ana"), expected);
    fs::remove_file(town.people("ben").join("ben.public")).unwrap();
    let expected =
        format!("{}: your public key is not in this folder", town.people("ben").display());
    assert_eq!(refusal("ben"), expected);
    assert!(run(&["one".into()]).unwrap_err().to_string().starts_with("usage: "));
}

/// A stranger who came first ended the signature. Now they are let go, and the two sign.
#[test]
fn neutral_a_stranger_who_calls_first_stops_nobody() {
    let town = Town::new(&["ana", "ben"]).unwrap();
    let stranger = town.stranger_calls("ana", PURPOSE).unwrap();
    let answers = all_at_once(&["ana", "ben"], |name| {
        if name == "ben" {
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        sign_each(&town, &[name], "agreed", all_read(TEXT))[0].is_ok()
    });
    assert_eq!(answers, [true, true]);
    let expected = "the other end does not let us in: is our public key in its folder, and is it the same program?";
    assert_eq!(stranger.join().unwrap(), expected);
    let told = town.take_told();
    assert!(
        told.contains(&"a stranger calls. refused: nobody in the list has this key".to_owned()),
        "{told:?}"
    );
}

/// The line is cut at each of the messages in turn, and is good again at once: they call again by themselves, and both have the signature.
#[test]
fn passing_a_line_cut_anywhere_ends_with_a_signature_for_both() {
    cut_everywhere(true, |town, place| {
        all_at_once(&["ana", "ben"], |name| {
            let result = town.folder.join(format!("agreed-{name}"));
            let (secret, people) = (town.secret(name), town.people(name));
            let told = |line: &str| town.tell(line);
            let answer = sign(&secret, &people, TEXT, &result, town.patience, &told).unwrap();
            // Nobody left before the other had it.
            assert!(answer.ends_with(" said that they have it too"), "{place}: {answer}");
            assert_eq!(verified(&result, TEXT), Ok(()), "{place}");
            assert!(!with_ending(&result, ".signature.given").exists(), "{place}");
        });
    });
}

/// The same, and the line does not come back. One of them may have the signature then, and the other not: that one used to read "Start again". Now
/// they know it, and the next day they get it.
#[test]
fn breaking_who_has_no_signature_knows_that_the_other_may_have_one() {
    cut_everywhere(false, |town, place| {
        let has_it = |name: &str| town.folder.join(format!("agreed-{name}.signature")).exists();
        let answers = sign_each(town, &["ana", "ben"], "agreed", all_read(TEXT));
        for (answer, (name, other)) in answers.iter().zip([("ana", "ben"), ("ben", "ana")]) {
            let given = town.folder.join(format!("agreed-{name}.signature.given"));
            let Err(refusal) = answer else {
                assert!(has_it(name) && !given.exists(), "{place}");
                continue;
            };
            let warning =
                format!("You gave your part: {other} may have the signature, and you do not.");
            assert_eq!(refusal.contains(&warning), given.exists(), "{place}: {refusal}");
            assert!(
                given.exists() || !has_it(other),
                "{place}: {other} has it, and {name} reads {refusal}"
            );
        }
        town.take_new_ports().unwrap();
        town.patience = Town::LONG;
        for answer in sign_each(town, &["ana", "ben"], "agreed", all_read(TEXT)) {
            assert_eq!(verified(&answer.unwrap(), TEXT), Ok(()), "{place}, the next day");
        }
        assert_eq!(
            fs::read(town.folder.join("agreed-ana.signature")).unwrap(),
            fs::read(town.folder.join("agreed-ben.signature")).unwrap()
        );
    });
}

/// Whoever holds the line lets Ben's part go by, and keeps Ana's: she has the signature, and he does not. He used to read "Start again".
#[test]
fn breaking_the_last_word_kept_back_is_told_and_comes_the_next_day() {
    let mut town = Town::new(&["ana", "ben"]).unwrap();
    town.cut_the_last_word(("ben", "ana"), 2, PART_GIVEN, false).unwrap();
    let answers = sign_each(&town, &["ana", "ben"], "agreed", all_read(TEXT));
    let ana = answers[0].clone().unwrap();
    assert_eq!(verified(&ana, TEXT), Ok(()));
    let expected = "ana did not come back. You gave your part: ana may have the signature, and you do not. \
        Count this text as signed, and run this again to get it";
    assert_eq!(answers[1], Err(expected.to_owned()));
    let given = town.folder.join("agreed-ben.signature.given");
    assert_eq!(fs::read_to_string(&given).unwrap(), TEXT);

    town.take_new_ports().unwrap();
    town.take_told();
    fs::remove_file(with_ending(&ana, ".public")).unwrap(); // the power went off before this one
    let ben = sign_each(&town, &["ana", "ben"], "agreed", all_read(TEXT))[1].clone().unwrap();
    let there = format!(
        "{} is there already. We call the others, to give it to them",
        with_ending(&ana, ".signature").display()
    );
    assert_eq!(town.take_told().iter().filter(|line| **line == there).count(), 1);
    assert_eq!(bytes_of(&ben, ".signature"), bytes_of(&ana, ".signature"));
    assert!(!given.exists());
    assert_eq!(bytes_of(&ben, ".public"), bytes_of(&ana, ".public"));
}

/// The power goes off at Ben's, when he gives his part, when the line has just been cut, or when he has the signature. He runs the program again,
/// while that of Ana still waits: she gives him what he misses.
#[test]
fn passing_a_program_that_stopped_and_runs_again_gets_the_signature() {
    let stop_and_run_again = |town: &Town, place: &str, words: &str| {
        let answers = all_at_once(&["ana", "ben"], |name| {
            if name == "ana" {
                return sign_each(town, &["ana"], "agreed", all_read(TEXT)).remove(0);
            }
            let result = town.folder.join("agreed-ben");
            let (secret, people) = (town.secret("ben"), town.people("ben"));
            let signs = |patience, told: &dyn Fn(&str)| {
                sign(&secret, &people, TEXT, &result, patience, told)
            };
            // Not every cut comes at a moment when he tells these words: then he has ended.
            let ended = until_it_tells(words, |told| signs(town.patience, told));
            let ended = ended.unwrap_or_else(|| signs(Town::BACK, &|line| town.tell(line)));
            ended.map(|_| result).map_err(|error| error.to_string())
        });
        for answer in answers {
            assert_eq!(verified(&answer.unwrap(), TEXT), Ok(()), "{place}: {words}");
        }
    };
    for words in [PART_GIVEN, "signed. Waiting"] {
        stop_and_run_again(&Town::new(&["ana", "ben"]).unwrap(), "no cut", words);
    }
    cut_everywhere(true, |town, place| stop_and_run_again(town, place, "Waiting for them"));
}

/// Ben says that he has the signature already, and sends anything: Ana checks it, and goes on as if he had none.
#[test]
fn breaking_a_false_signature_of_the_last_time_is_not_taken() {
    let town = Town::new(&["ana", "ben"]).unwrap();
    let answers = all_at_once(&["ana", "ben"], |name| {
        if name == "ana" {
            return sign_each(&town, &["ana"], "agreed", all_read(TEXT)).remove(0).err();
        }
        let (secret, members) = (town.secret("ben"), Members::read(&town.people("ben")).unwrap());
        let names = members.names();
        let mut meeting =
            Meeting::gather(PURPOSE, &secret, &members, &names, town.patience, &|_| {}).unwrap();
        meeting.agree_on("text", TEXT.as_bytes()).unwrap();
        meeting.exchange("signature", |_| Ok(vec![1; 131])).unwrap();
        let nonces = meeting.exchange("nonce", |_| Ok(b"no nonce".to_vec())).unwrap();
        assert_eq!(nonces[0].bytes.len(), 132);
        None
    });
    assert_eq!(answers[0].as_deref(), Some("ben did not say what was expected"));
    assert!(!town.folder.join("agreed-ana.signature").exists());
}

/// The line of Ben to Ana, for a Ben who wrote his own program.
fn line_of_ben(town: &Town) -> known_peer::KnownPeer {
    let ana = town.members().unwrap().people[0].clone();
    let key = known_peer::read_secret_key(&town.secret("ben")).unwrap();
    let address = town.ports["ana"].to_string();
    loop {
        match known_peer::call(&address, PURPOSE, &key, &ana) {
            Ok(line) => return line,
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(20)), // she starts now
        }
    }
}

#[test]
fn breaking_a_member_who_does_not_say_where_they_are_is_told() {
    let town = Town::new(&["ana", "ben"]).unwrap();
    let answers = all_at_once(&["ana", "ben"], |name| {
        if name == "ana" {
            return sign_each(&town, &["ana"], "agreed", all_read(TEXT)).remove(0).err();
        }
        let mut line = line_of_ben(&town);
        line.say("price", &[0; 40]).unwrap();
        line.hear_any().unwrap();
        None
    });
    let expected = "ben: they said \"price\" instead of \"where\"";
    assert_eq!(answers[0].as_deref(), Some(expected));
}

/// Ben says two hundred megabytes while Ana waits for Eve: they stay in the line, and not in her memory.
#[test]
fn breaking_a_member_who_says_too_much_does_not_fill_the_memory() {
    let town = Town::new(&["ana", "ben", "eve"]).unwrap();
    let answers = all_at_once(&["ana", "ben"], |name| {
        if name == "ana" {
            return sign_each(&town, &["ana"], "agreed", all_read(TEXT)).remove(0).err();
        }
        let mut line = line_of_ben(&town);
        line.say("where", &[1_u8; 16].into_iter().chain([0; 24]).collect::<Vec<u8>>()).unwrap();
        line.hear("where").unwrap();
        line.set_patience(std::time::Duration::from_secs(1));
        let megabyte = vec![7; known_peer::MOST_BYTES];
        let said = (0..200).take_while(|_| line.say("text", &megabyte).is_ok()).count();
        Some(said.to_string())
    });
    assert_eq!(answers[0].as_deref(), Some("eve did not come"));
    let megabytes: usize = answers[1].as_ref().unwrap().parse().unwrap();
    assert!(megabytes < 40, "{megabytes} megabytes went by");
}

/// Ana may have 9,000 euros signed, and tells Ben that nothing is: he does not sign 8,500 in its place without knowing.
#[test]
fn breaking_another_text_in_the_place_of_one_that_may_be_signed_is_refused() {
    let town = Town::new(&["ana", "ben"]).unwrap();
    let given = town.folder.join("agreed-ben.signature.given");
    fs::write(&given, "9,000 euros").unwrap();
    let refused = sign_each(&town, &["ben"], "agreed", all_read("8,500 euros"));
    let expected = format!(
        "{}: you gave your part for \"9,000 euros\", and the others may have its signature. Finish it first, or take another name for this one",
        given.display()
    );
    assert_eq!(refused, [Err(expected)]);
}

/// Plays `work` in a town for each message of each side, where the line between Ana and Ben is cut at this message.
fn cut_everywhere(comes_back: bool, work: impl Fn(&mut Town, &str) + Sync) {
    const MOST_MESSAGES: usize = 12;
    at_each_message(MOST_MESSAGES, |side, place| {
        let mut town = Town::new(&["ana", "ben"]).unwrap();
        town.patience = if comes_back { Town::LONG } else { Town::SHORT };
        let cuts = move |who, said| who == side && said == place;
        town.cut_the_line("ben", "ana", comes_back, cuts).unwrap();
        work(&mut town, &format!("message {place} of {side:?}"));
    });
}

/// They fill the line of Ana before Ben is there, and she is not told forty times: once, or never if she has signed before.
#[test]
fn neutral_forty_strangers_who_say_nothing_stop_nobody() {
    let mut town = Town::new(&["ana", "ben"]).unwrap();
    town.patience = Town::LONG;
    let ana = town.ports["ana"];
    let answers = all_at_once(&["ana", "ben"], |name| {
        let mut silent = Vec::new();
        while name == "ben" && silent.len() < 40 {
            // She may not listen yet.
            silent.extend(std::net::TcpStream::connect(ana));
        }
        sign_each(&town, &[name], "agreed", all_read(TEXT)).remove(0).is_ok()
    });
    assert_eq!(answers, [true, true]);
    let told = town.take_told();
    assert!(told.iter().filter(|line| line.starts_with("a stranger")).count() <= 1, "{told:?}");
}

#[test]
fn neutral_the_joint_key_is_the_same_for_every_text() {
    let mut town = Town::new(&["ana", "ben"]).unwrap();
    let first = sign_each(&town, &["ana", "ben"], "first", all_read("one"))[0].clone().unwrap();
    town.take_new_ports().unwrap();
    let second = sign_each(&town, &["ana", "ben"], "second", all_read("two"))[0].clone().unwrap();
    assert_eq!(bytes_of(&first, ".public"), bytes_of(&second, ".public"));
    assert_ne!(bytes_of(&first, ".signature"), bytes_of(&second, ".signature"));
}

#[test]
fn inverse_neither_of_the_two_signed_alone() {
    let town = Town::new(&["ana", "ben"]).unwrap();
    let result = sign_each(&town, &["ana", "ben"], "agreed", all_read(TEXT))[0].clone().unwrap();
    for person in &town.members().unwrap().people {
        let signature = with_ending(&result, ".signature");
        assert!(check(&person.key, &text_to_sign(TEXT), &signature).is_err(), "{}", person.name);
    }
    assert!(verified(&result, "we disagree").is_err());
}

/// What the page shows, attack by attack.
#[test]
fn derived_the_demonstration_refuses_every_attack() {
    let expected = "\
Ana and Ben sign:         a good signature
somebody listens:         a good signature, and they read nothing
they say it all again:    nobody comes in. Ana learns: ben did not come
they change one bit:      no signature. Ana learns: ben did not come. Ben learns: ana did not come
they cut the last word:   a good signature, once the line is back
it never comes back:      Ana has a good signature. Ben learns: ana did not come back. You gave your part: ana may have the signature, and you do not. Count this text as signed, and run this again to get it
they stand in the middle: Ben learns: ana: this is not ana: another program answers here, or somebody stands in the middle
they call with their key: not let in, and a good signature
Ben reads another price:  ben has another text: Ana sells the boat to Ben for 900 euros";
    assert_eq!(demonstration::run().unwrap(), expected);
}

/// The temporary folder of a server is that of all its accounts. Somebody made the folder that comes next, with a link in it: the demonstration wrote
/// over the file that this link shows.
#[cfg(unix)]
#[test]
fn breaking_a_demonstration_writes_in_no_folder_of_somebody_else() {
    let mine = std::env::temp_dir().join(format!("mine-{}", std::process::id()));
    fs::write(&mine, "what I wrote for a year").unwrap();
    let next = |number| std::env::temp_dir().join(format!("town-{}-{number}", std::process::id()));
    for number in 0..300 {
        fs::create_dir_all(next(number).join("of-ana")).unwrap();
        std::os::unix::fs::symlink(&mine, next(number).join("of-ana/addresses")).ok();
    }
    let town = Town::new(&["ana", "ben"]).unwrap();
    let rights =
        std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&town.folder).unwrap().permissions());
    for number in 0..300 {
        fs::remove_dir_all(next(number)).ok();
    }
    let left = fs::read_to_string(&mine).unwrap();
    fs::remove_file(mine).unwrap();
    assert_eq!((left.as_str(), rights & 0o777), ("what I wrote for a year", 0o700));
}
