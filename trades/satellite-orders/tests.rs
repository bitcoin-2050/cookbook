use std::fs;
use std::path::PathBuf;

use clock::seconds_of;
use demonstration::{Ground, NAME, PASS, order, play};
use device::{NotObeyed, where_it_is};
use order::{Refusal, open};

use super::*;

const TEAM: [&str; 3] = ["ana", "ben", "chloe"];

/// The ground, a satellite that waits for its first order, and its radio key.
fn pass() -> (Ground, Device, [u8; 32], u64) {
    let ground = Ground::open(&TEAM).unwrap();
    let team = ground.team(TEAM).unwrap();
    let satellite = Device::make(&ground.stage.at("satellite"), NAME, team).unwrap();
    let radio_key = ground.radio_key("satellite").unwrap();
    (ground, satellite, radio_key, seconds_of(PASS).unwrap())
}

fn signal(ground: &Ground, order: Order, names: &[&str], radio_key: &[u8; 32]) -> Vec<u8> {
    let signed = ground.signed(order, &ground.team(TEAM).unwrap(), names).unwrap();
    seal(&signed.to_bytes(), radio_key).unwrap()
}

#[test]
fn passing_any_two_operators_are_obeyed_once() {
    let (ground, mut satellite, radio_key, now) = pass();
    for (number, names) in [(1, ["ana", "ben"]), (2, ["chloe", "ana"]), (7, ["ben", "chloe"])] {
        let heard = signal(&ground, order(number, "open the shutter").unwrap(), &names, &radio_key);
        assert_eq!(satellite.hear(&heard, now), Ok("open the shutter".to_owned()));
        let last_number = number;
        assert_eq!(satellite.hear(&heard, now), Err(NotObeyed::Behind { number, last_number }));
    }
    let said = where_it_is(&satellite.say_where_it_is().unwrap(), &radio_key).unwrap();
    assert_eq!(said, (NAME.to_owned(), 7));
}

#[test]
fn passing_the_commands_of_the_page() {
    let stage = stage::Stage::new("satellite-orders-commands").unwrap();
    let place = |name: &str| stage.at(name).display().to_string();
    let counts = stage.at("counts");
    let say = |words: &[&str]| {
        let words: Vec<OsString> = words.iter().map(OsString::from).collect();
        run(&words, || Ok(counts.clone())).map_err(|error| error.to_string())
    };
    let [first, second, third, new] = ["op-1", "op-2", "op-3", "op-4"].map(|name| {
        say(&["new-operator", &place(name)]).unwrap();
        place(name)
    });
    let (team, device, radio_key) =
        (place("team.keys"), place("swallow"), place("swallow/radio.key"));
    assert_eq!(
        say(&["team", &team, &first, &second, &first]).unwrap_err(),
        "one of these keys is there twice"
    );
    say(&["team", &team, &first, &second, &third]).unwrap();
    say(&["build", &device, "swallow-2", &team]).unwrap();
    let (order, heard) = (place("order-1"), place("signal-1"));
    say(&["write", &order, "swallow-2", "1", "12", "open the shutter for 40 s"]).unwrap();
    let signed = say(&["sign", &order, &team, &first]).unwrap();
    assert_eq!(
        signed,
        "operator 0 signs order 1: open the shutter for 40 s; 255 short signatures left"
    );
    let again = say(&["sign", &order, &team, &first]).unwrap_err();
    assert_eq!(again, "operator 0 has signed it already: another one is needed");
    say(&["sign", &order, &team, &third]).unwrap();
    let sent = say(&["send", &order, &radio_key, &heard]).unwrap();
    assert!(
        sent.ends_with("signal-1: 1237 bytes, 1.3 s at 9600 bauds, 10.4 s at 1200 bauds"),
        "{sent}"
    );
    assert_eq!(
        say(&["hear", &device, &heard]).unwrap(),
        "swallow-2 does order 1: open the shutter for 40 s"
    );
    assert_eq!(
        say(&["hear", &device, &heard]).unwrap_err(),
        "it is order 1, and the last one was 1"
    );

    let (change, heard) = (place("order-2"), place("signal-2"));
    say(&["change", &change, "swallow-2", "2", "12", "1", &new]).unwrap();
    for operator in [&first, &third] {
        say(&["sign", &change, &team, operator]).unwrap();
    }
    say(&["send", &change, &radio_key, &heard]).unwrap();
    assert!(
        say(&["hear", &device, &heard]).unwrap().starts_with("swallow-2 does order 2: new key 1 ")
    );
    assert_eq!(
        say(&["change", &place("x"), "swallow-2", "3", "12", "3", &new]).unwrap_err(),
        "a place is 0, 1 or 2"
    );
}

#[test]
fn breaking_who_may_not_order() {
    let (ground, mut satellite, radio_key, now) = pass();
    let one = || order(1, "turn the panels away").unwrap();
    let alone = signal(&ground, one(), &["ben"], &radio_key);
    let too_few = |signed| Err(NotObeyed::NotSigned(Refusal::TooFewOperators { signed }));
    assert_eq!(satellite.hear(&alone, now), too_few(1));
    // The same signature twice, then under the number of another operator.
    let bytes = open(&alone, &radio_key).unwrap();
    let signature = bytes[bytes.len() - 551..].to_vec();
    let twice = [bytes.clone(), signature.clone()].concat();
    assert_eq!(satellite.hear(&seal(&twice, &radio_key).unwrap(), now), too_few(1));
    let mut as_ana = signature;
    as_ana[0] = 0;
    let borrowed = [bytes, as_ana].concat();
    let bad = Err(NotObeyed::NotSigned(Refusal::BadSignature { operator: 0 }));
    assert_eq!(satellite.hear(&seal(&borrowed, &radio_key).unwrap(), now), bad);
    let twin = Order { device: "swallow-3".to_owned(), ..one() };
    let for_the_twin = signal(&ground, twin, &["ana", "ben"], &radio_key);
    assert_eq!(
        satellite.hear(&for_the_twin, now),
        Err(NotObeyed::ForAnotherDevice("swallow-3".to_owned()))
    );
    assert_eq!(satellite.last_number, 0);
}

#[test]
fn breaking_the_radio_changes_anything() {
    let (ground, mut satellite, radio_key, now) = pass();
    let heard = signal(&ground, order(1, "open the shutter").unwrap(), &["ana", "ben"], &radio_key);
    for place in (0..heard.len()).step_by(7) {
        let mut changed = heard.clone();
        changed[place] ^= 1;
        assert_eq!(satellite.hear(&changed, now), Err(NotObeyed::Noise), "{place}");
    }
    for length in [0, 10, 24, 40, heard.len() - 1] {
        assert_eq!(satellite.hear(&heard[..length], now), Err(NotObeyed::Noise), "{length}");
    }
    let other = signal(&ground, order(1, "open the shutter").unwrap(), &["ana", "ben"], &[7; 32]);
    assert_eq!(satellite.hear(&other, now), Err(NotObeyed::Noise));
    assert!(satellite.hear(&heard, now).is_ok());
}

#[test]
fn breaking_an_order_that_was_kept_for_later() {
    let (ground, mut satellite, radio_key, now) = pass();
    let kept = signal(&ground, order(1, "open the shutter").unwrap(), &["ana", "ben"], &radio_key);
    let until_seconds = seconds_of("2031-06-03 06:00").unwrap();
    assert_eq!(satellite.hear(&kept, until_seconds), Err(NotObeyed::Late { until_seconds }));
    // It was jammed, the ground sent the next one, and it comes at last, in time: it is behind.
    let next = signal(&ground, order(2, "close the shutter").unwrap(), &["ana", "ben"], &radio_key);
    satellite.hear(&next, now).unwrap();
    assert_eq!(satellite.hear(&kept, now), Err(NotObeyed::Behind { number: 1, last_number: 2 }));
}

#[test]
fn breaking_a_stolen_key_that_was_changed() {
    let (ground, mut satellite, radio_key, now) = pass();
    ground.new_operator("ben-2").unwrap();
    let text = Order::new_key(1, &ground.public("ben-2").unwrap());
    // The thief alone cannot change a key either.
    let alone = signal(&ground, order(1, &text).unwrap(), &["ben"], &radio_key);
    assert!(satellite.hear(&alone, now).is_err());
    satellite
        .hear(&signal(&ground, order(1, &text).unwrap(), &["ana", "chloe"], &radio_key), now)
        .unwrap();
    let mut satellite = Device::wake(&ground.stage.at("satellite")).unwrap();
    let by_the_thief = signal(&ground, order(2, "turn").unwrap(), &["ana", "ben"], &radio_key);
    let bad = Err(NotObeyed::NotSigned(Refusal::BadSignature { operator: 1 }));
    assert_eq!(satellite.hear(&by_the_thief, now), bad);
    let team = ground.team(["ana", "ben-2", "chloe"]).unwrap();
    let by_ben = ground.signed(order(2, "turn").unwrap(), &team, &["ben-2", "ana"]).unwrap();
    let by_ben = seal(&by_ben.to_bytes(), &radio_key).unwrap();
    assert_eq!(satellite.hear(&by_ben, now), Ok("turn".to_owned()));
}

/// Two receivers on board end their work on the same signal at the same instant, and each starts a program: both had read the same number, and the
/// shutter opened twice.
#[test]
fn breaking_two_programs_that_hear_the_same_signal_obey_it_once() {
    let (ground, mut first, radio_key, now) = pass();
    let folder = ground.stage.at("satellite");
    let mut second = Device::wake(&folder).unwrap();
    let heard = signal(&ground, order(1, "fire").unwrap(), &["ana", "ben"], &radio_key);
    assert_eq!(first.hear(&heard, now), Ok("fire".to_owned()));
    assert_eq!(second.hear(&heard, now), Err(NotObeyed::Behind { number: 1, last_number: 1 }));

    // An older order than the one that the other program did is behind too, and the number never goes back.
    let [older, newer] = [(2, "older"), (3, "newer")].map(|(number, text)| {
        signal(&ground, order(number, text).unwrap(), &["ana", "ben"], &radio_key)
    });
    assert_eq!(second.hear(&newer, now), Ok("newer".to_owned()));
    assert_eq!(first.hear(&older, now), Err(NotObeyed::Behind { number: 2, last_number: 3 }));
    assert_eq!(Device::wake(&folder).unwrap().last_number, 3);

    // While one is at work, another waits for its turn, then says so.
    let lock = files::open_lock(&folder.join("lock")).unwrap();
    lock.lock().unwrap();
    let why = named(&folder, &"another program hears for this device");
    let fourth = signal(&ground, order(4, "fourth").unwrap(), &["ana", "ben"], &radio_key);
    assert_eq!(first.hear(&fourth, now), Err(NotObeyed::Failed(why)));
    lock.unlock().unwrap();
    assert_eq!(first.hear(&fourth, now), Ok("fourth".to_owned()));
}

#[test]
fn breaking_an_order_that_cannot_be_written() {
    let long = "x".repeat(1_001);
    for text in ["", "two\nlines", &long] {
        let why = Signed::new(
            order(1, "x").map(|order| Order { text: text.to_owned(), ..order }).unwrap(),
        );
        assert!(why.unwrap_err().ends_with("one line of 1 to 1000 bytes is expected"));
    }
}

#[test]
fn neutral_a_refused_order_changes_nothing_on_board() {
    let (ground, mut satellite, radio_key, now) = pass();
    let memory = ground.stage.at("satellite/memory");
    let before = fs::read(&memory).unwrap();
    let alone = signal(&ground, order(9, "turn").unwrap(), &["ana"], &radio_key);
    satellite.hear(&alone, now).unwrap_err();
    satellite.hear(b"noise", now).unwrap_err();
    assert_eq!(fs::read(memory).unwrap(), before);
}

#[test]
fn inverse_an_order_is_read_as_it_was_written() {
    let (ground, ..) = pass();
    let team = ground.team(TEAM).unwrap();
    for names in [&[][..], &["ben"], &["chloe", "ana", "ben"]] {
        let signed = ground.signed(order(5, "point at 51.5 N").unwrap(), &team, names).unwrap();
        let bytes = signed.to_bytes();
        assert_eq!(Signed::from_bytes(&bytes), Some(signed));
        assert_eq!(Signed::from_bytes(&bytes[..bytes.len() - 1]), None);
        assert_eq!(Signed::from_bytes(&[&bytes[..], b"x"].concat()), None);
    }
}

#[test]
fn inverse_the_device_wakes_where_it_was_even_with_a_damaged_memory() {
    let (ground, mut satellite, radio_key, now) = pass();
    let heard = signal(&ground, order(41, "turn").unwrap(), &["ana", "ben"], &radio_key);
    satellite.hear(&heard, now).unwrap();
    let folder = ground.stage.at("satellite");
    let damage = |path: PathBuf| {
        let mut bytes = fs::read(&path).unwrap();
        bytes[15] ^= 1;
        fs::write(path, bytes).unwrap();
    };
    damage(folder.join("memory"));
    let mut satellite = Device::wake(&folder).unwrap();
    assert_eq!(satellite.last_number, 41);
    assert!(matches!(satellite.hear(&heard, now), Err(NotObeyed::Behind { .. })));
    damage(folder.join("memory.copy"));
    let why = Device::wake(&folder).err().unwrap();
    assert!(why.ends_with("both copies are damaged"), "{why}");
}

#[test]
fn derived_no_two_signals_look_alike_and_none_shows_its_words() {
    let (ground, _, radio_key, _) = pass();
    let signed = ground
        .signed(order(1, "open the shutter").unwrap(), &ground.team(TEAM).unwrap(), &["ana", "ben"])
        .unwrap();
    let signals: Vec<Vec<u8>> =
        (0..2).map(|_| seal(&signed.to_bytes(), &radio_key).unwrap()).collect();
    assert_ne!(signals[0], signals[1]);
    assert!(!signals[0].windows(7).any(|letters| letters == b"shutter"));
}

#[test]
fn derived_the_demonstration_says_what_the_page_shows() {
    let said = play().unwrap().join("\n");
    let page = include_str!("../README.md").replace("\r\n", "\n");
    assert!(page.contains(&said), "{said}");
}

/// Asking how to call it made a folder for the counts of this account on Windows.
#[test]
fn neutral_only_a_key_that_signs_asks_where_its_counts_are() {
    let nobody_counts = || Err("nothing is counted here".to_owned());
    assert_eq!(run(&["--help".into()], nobody_counts).unwrap_err().to_string(), USAGE);
}
