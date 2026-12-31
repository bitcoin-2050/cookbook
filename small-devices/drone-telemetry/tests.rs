use super::*;
use sealed::Refusal;
use station::NotLearned;

const START: Duration = Duration::from_secs(3_600);

/// A drone in flight, and its ground station.
fn in_flight() -> (Drone, Ground) {
    let (mut drone, mut ground) = paired(&pairing_key().unwrap()).unwrap();
    take_off(&mut drone, &mut ground, START).unwrap();
    (drone, ground)
}

fn stranger_of(key: &PairingKey) -> Ground {
    paired(key).unwrap().1
}

fn call(drone: &mut Drone) -> Vec<u8> {
    drone.call(Random::new(random_bytes().unwrap()).unwrap()).unwrap()
}

fn answer_to(ground: &mut Ground, call: &[u8]) -> Vec<u8> {
    match ground.receive(call, START).unwrap() {
        Received::Call { answer } => answer,
        other => panic!("{other:?}"),
    }
}

fn error_of(ground: &mut Ground, packet: &[u8]) -> String {
    ground.receive(packet, START).unwrap_err().to_string()
}

/// Whether the ground refuses it for its seal.
fn is_refused(ground: &mut Ground, packet: &[u8]) -> bool {
    let error = ground.receive(packet, START).unwrap_err();
    error.downcast_ref() == Some(&Refusal::WrongSeal)
}

#[test]
fn passing_every_message_is_opened_and_every_order_obeyed() {
    let (mut drone, mut ground) = in_flight();
    let (mut message_bytes, mut packet_bytes) = (0, 0);
    for message in messages_of_a_flight(2, 500) {
        let packet = drone.say(message.as_bytes()).unwrap();
        message_bytes += message.len();
        packet_bytes += packet.len();
        assert_eq!(
            ground.receive(&packet, START).unwrap(),
            Received::Message(message.into_bytes())
        );
        for order in [Order::Hold, Order::ReturnHome, Order::Land] {
            let packet = ground.order(DRONE, order, START).unwrap();
            assert_eq!(drone.hear(&packet, START), Ok(Heard::Order(order)));
        }
    }
    assert!(packet_bytes * 2 < message_bytes, "{packet_bytes} of {message_bytes}");
    assert_eq!(ground.lost(DRONE), 0);
}

#[test]
fn breaking_an_order_changed_anywhere_is_refused() {
    let (mut drone, mut ground) = in_flight();
    let order = ground.order(DRONE, Order::Hold, START).unwrap();
    for place in 0..order.len() {
        let mut changed = order.clone();
        changed[place] ^= 1;
        let ignored = drone.hear(&changed, START).unwrap_err();
        let is_expected = match place {
            0 => ignored == Ignored::ForAnotherDrone,
            1..5 => matches!(ignored, Ignored::Refused(_)),
            _ => ignored == Ignored::Refused(Refusal::WrongSeal),
        };
        assert!(is_expected, "byte {place}: {ignored:?}");
    }
    assert_eq!(drone.hear(&order, START), Ok(Heard::Order(Order::Hold)));
}

#[test]
fn breaking_a_true_order_recorded_is_refused_now_and_in_the_next_flight() {
    let (mut drone, mut ground) = in_flight();
    let order = ground.order(DRONE, Order::ReturnHome, START).unwrap();
    assert_eq!(drone.hear(&order, START), Ok(Heard::Order(Order::ReturnHome)));
    assert_eq!(drone.hear(&order, START), Err(Ignored::Refused(Refusal::AlreadySeen)));

    take_off(&mut drone, &mut ground, START).unwrap();
    assert_eq!(drone.hear(&order, START), Err(Ignored::Refused(Refusal::WrongSeal)));
}

#[test]
fn breaking_an_order_kept_back_is_too_late() {
    let (mut drone, mut ground) = in_flight();
    let orders = [Order::Hold, Order::Land].map(|order| ground.order(DRONE, order, START).unwrap());
    let five_seconds_later = START + Duration::from_secs(5);
    assert_eq!(drone.hear(&orders[0], five_seconds_later), Ok(Heard::Order(Order::Hold)));
    let and_a_moment = five_seconds_later + Duration::from_millis(1);
    assert_eq!(drone.hear(&orders[1], and_a_moment), Err(Ignored::TooLate));
}

/// Somebody drowns the ground in noise: it hears nothing, and still commands. An hour later too.
#[test]
fn passing_a_ground_that_hears_nothing_is_obeyed() {
    let (mut drone, mut ground) = in_flight();
    for minutes in [1, 60] {
        let now = START + Duration::from_secs(60 * minutes);
        for _ in 0..600 {
            drone.say(b"on my way").unwrap();
        }
        let order = ground.order(DRONE, Order::ReturnHome, now).unwrap();
        assert_eq!(drone.hear(&order, now), Ok(Heard::Order(Order::ReturnHome)));
    }
}

/// Somebody keeps back the first message of the drone, or the word of the ground, so that the clocks differ and every order seems old: the
/// drone does not take off with that.
#[test]
fn breaking_a_slow_beginning_leaves_the_drone_on_the_grass() {
    for (first_comes, word_comes, is_ready) in
        [(0, 1_000, true), (0, 1_001, false), (900, 1_000, true), (900, 1_901, false)]
    {
        let (mut drone, mut ground) = paired(&pairing_key().unwrap()).unwrap();
        let answer = answer_to(&mut ground, &call(&mut drone));
        assert_eq!(drone.hear(&answer, START), Ok(Heard::Answered));
        let later = |milliseconds| START + Duration::from_millis(milliseconds);
        let first = drone.say(b"here").unwrap();
        let Received::First { answer, .. } = ground.receive(&first, later(first_comes)).unwrap()
        else {
            panic!("no first message")
        };
        let expected = if is_ready { Ok(Heard::Ready) } else { Err(Ignored::TooLate) };
        assert_eq!(drone.hear(&answer, later(word_comes)), expected);
    }
}

/// The call of yesterday, that somebody recorded without any key, comes between the answer and the first message. Then the call of today, a
/// second time, by a repeater.
#[test]
fn neutral_an_old_call_does_not_take_the_place_of_the_true_one() {
    let (mut drone, mut ground) = in_flight();
    let old_call = call(&mut drone);
    take_off(&mut drone, &mut ground, START).unwrap();
    let packet = call(&mut drone);
    let answer = answer_to(&mut ground, &packet);
    answer_to(&mut ground, &old_call);
    assert_eq!(answer_to(&mut ground, &packet), answer);
    assert_eq!(drone.hear(&answer, START), Ok(Heard::Answered));
    let Received::First { message, answer } =
        ground.receive(&drone.say(b"here").unwrap(), START).unwrap()
    else {
        panic!("no first message")
    };
    assert_eq!((message, drone.hear(&answer, START)), (b"here".to_vec(), Ok(Heard::Ready)));
    let order = ground.order(DRONE, Order::ReturnHome, START).unwrap();
    assert_eq!(drone.hear(&order, START), Ok(Heard::Order(Order::ReturnHome)));
}

/// Enough old calls drive the true one out: the drone gets its answer, and never the word of the ground. It stays on the grass, and calls again.
#[test]
fn breaking_a_drone_whose_call_was_driven_out_does_not_take_off() {
    let (mut drone, mut ground) = paired(&pairing_key().unwrap()).unwrap();
    let old_calls: Vec<Vec<u8>> = (0..4).map(|_| call(&mut drone)).collect();
    let answer = answer_to(&mut ground, &call(&mut drone));
    for old_call in &old_calls {
        answer_to(&mut ground, old_call);
    }
    assert_eq!(drone.hear(&answer, START), Ok(Heard::Answered));
    let first = drone.say(b"here").unwrap();
    assert_eq!(error_of(&mut ground, &first), Refusal::WrongSeal.to_string());
    take_off(&mut drone, &mut ground, START).unwrap();
}

/// The computer of the ground stops, and starts again. The drone hears no `GoOn` any more, calls from the air, and obeys.
#[test]
fn inverse_a_ground_that_started_again_finds_its_drone_in_the_air() {
    let key = pairing_key().unwrap();
    let (mut drone, mut ground) = paired(&key).unwrap();
    take_off(&mut drone, &mut ground, START).unwrap();
    let (_, mut ground) = paired(&key).unwrap();
    assert!(ground.receive(&drone.say(b"here").unwrap(), START).is_err());
    let error = ground.order(DRONE, Order::Land, START).unwrap_err();
    assert_eq!(error.to_string(), "this drone is not in flight");
    take_off(&mut drone, &mut ground, START).unwrap();
    let order = ground.order(DRONE, Order::Land, START).unwrap();
    assert_eq!(drone.hear(&order, START), Ok(Heard::Order(Order::Land)));
}

/// The dictionary was learned again from newer flights, under the same number, and copied to the ground alone. One packet out of a thousand was
/// read as something else.
#[test]
fn breaking_a_drone_with_another_dictionary_does_not_take_off() {
    let dictionary = |seed, version| {
        let messages = messages_of_a_flight(seed, 1_500);
        let messages: Vec<&[u8]> = messages.iter().map(String::as_bytes).collect();
        learn(&messages, NonZeroU8::new(version).unwrap()).unwrap()
    };
    let key = pairing_key().unwrap();
    let mut ground = Ground::new(&dictionary(1, 1)).unwrap();
    ground.pair(DRONE, key.clone());
    for (seed, version) in [(7, 1), (7, 2)] {
        let mut drone = Drone::new(DRONE, key.clone(), &dictionary(seed, version)).unwrap();
        let packet = call(&mut drone);
        assert_eq!(error_of(&mut ground, &packet), "this drone holds another dictionary");
        assert_eq!(drone.say(b"here"), Err(NotSaid::NoSession));
        let error = take_off(&mut drone, &mut ground, START).unwrap_err();
        assert_eq!(error.to_string(), "this drone holds another dictionary");
    }
    // The same one, on both sides.
    let mut drone = Drone::new(DRONE, key, &dictionary(1, 1)).unwrap();
    take_off(&mut drone, &mut ground, START).unwrap();
}

#[test]
fn breaking_a_dictionary_is_never_written_over_and_little_is_said_to_be_little() {
    let folder = std::env::temp_dir().join(format!("drone-telemetry-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let path = |name: &str| folder.join(name).to_str().unwrap().to_owned();
    let (flights, dictionary) = (path("flights.txt"), path("flight.dictionary"));
    let learn = |count: usize, dictionary: &str| {
        fs::write(&flights, messages_of_a_flight(1, count).join("\n") + "\n").unwrap();
        learn_from_file(&flights, NonZeroU8::MIN, dictionary)
    };
    let told = learn(1_000, &dictionary).unwrap();
    assert_eq!(told, [format!("{dictionary}: 1024 bytes, version 1, from 1000 messages")]);
    let learned = fs::read(&dictionary).unwrap();
    let error = learn(1_200, &dictionary).unwrap_err().to_string();
    let expected = "there is one already, that your drones may hold: give another name";
    assert_eq!(error, format!("{dictionary}: {expected}"));
    assert_eq!(fs::read(&dictionary).unwrap(), learned);
    let told = learn(20, &path("other")).unwrap();
    assert!(told[0].ends_with("version 1, from 20 messages"), "{told:?}");
    assert_eq!(told[1], "it is little: 1000 messages or more teach it what comes back");
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn breaking_messages_too_short_teach_nothing() {
    let refused = learn(&[b"GPS,1".as_slice(), b"GPS,12", b""], NonZeroU8::MIN);
    assert_eq!(refused, Err(NotLearned::TooShort { longest: 6 }));
}

#[test]
fn breaking_without_its_ground_a_drone_neither_speaks_nor_obeys() {
    let key = pairing_key().unwrap();
    let (mut drone, _) = paired(&key).unwrap();
    assert_eq!(drone.say(b"here"), Err(NotSaid::NoSession));
    assert_eq!(drone.hear(&[DRONE; 60], START), Err(Ignored::Refused(Refusal::WrongSeal)));
    assert!(drone.memory().is_none());

    // Another ground hears the call, and does not have the key.
    let (_, mut stranger) = paired(&pairing_key().unwrap()).unwrap();
    let packet = call(&mut drone);
    assert!(is_refused(&mut stranger, &packet));
    let other_key = pairing_key().unwrap();
    let (mut other_drone, _) = paired(&other_key).unwrap();
    let false_answer = answer_to(&mut stranger_of(&other_key), &call(&mut other_drone));
    assert_eq!(drone.hear(&false_answer, START), Err(Ignored::Refused(Refusal::WrongSeal)));
    assert_eq!(drone.say(b"here"), Err(NotSaid::NoSession));
}

#[test]
fn breaking_the_words_of_a_drone_are_not_an_order_nor_those_of_another_one() {
    let (mut drone, mut ground) = in_flight();
    drone.say(b"here").unwrap(); // a number that the drone did not hear yet
    let said = drone.say(b"here").unwrap();
    assert_eq!(drone.hear(&said, START), Err(Ignored::Refused(Refusal::WrongSeal)));

    let (mut other_drone, _) = in_flight();
    let packet = other_drone.say(b"here").unwrap();
    ground.receive(&said, START).unwrap();
    ground.receive(&drone.say(b"here").unwrap(), START).unwrap();
    let mut newer = packet.clone();
    newer[4] = 200; // a number that the ground did not see yet
    assert!(is_refused(&mut ground, &newer));
    let mut other_number = said;
    other_number[0] = 9;
    assert_eq!(error_of(&mut ground, &other_number), "a drone that is not ours");
}

/// The memory of a drone that fell opens what was said under the last key, and nothing before.
#[test]
fn breaking_a_drone_that_fell_does_not_open_its_flight() {
    let (mut drone, _) = in_flight();
    let recorded: Vec<Vec<u8>> = (0..600).map(|_| drone.say(b"here").unwrap()).collect();
    let mut thief = Archive::new(drone.memory().unwrap().clone());
    let opened: Vec<u32> = recorded
        .iter()
        .filter_map(|packet| thief.open(&packet[1..]).ok())
        .map(|(number, _)| number)
        .collect();
    assert_eq!(opened, (448..=600).collect::<Vec<u32>>());
}

#[test]
fn breaking_a_forgotten_drone_does_not_pass_any_more() {
    let (mut drone, mut ground) = in_flight();
    ground.forget(DRONE);
    let packet = drone.say(b"here").unwrap();
    assert_eq!(error_of(&mut ground, &packet), "a drone that is not ours");
    assert_eq!(error_of(&mut ground, &call(&mut drone)), "a drone that is not ours");
    let error = ground.order(DRONE, Order::Land, START).unwrap_err();
    assert_eq!(error.to_string(), "a drone that is not ours");
}

#[test]
fn neutral_a_lost_packet_changes_nothing_for_the_others() {
    let (mut drone, mut ground) = in_flight();
    let mut late = Vec::new();
    for (number, message) in messages_of_a_flight(2, 30).into_iter().enumerate() {
        let packet = drone.say(message.as_bytes()).unwrap();
        if number % 10 == 4 {
            late.push(packet);
        } else {
            let received = ground.receive(&packet, START).unwrap();
            assert_eq!(received, Received::Message(message.into_bytes()));
        }
    }
    assert_eq!(ground.lost(DRONE), 3);
    ground.receive(&late[1], START).unwrap();
    assert_eq!(ground.lost(DRONE), 2);
}

/// Somebody sends an old call again, then the one of this flight: the flight goes on.
#[test]
fn neutral_an_old_call_does_not_end_the_flight() {
    let (mut drone, mut ground) = paired(&pairing_key().unwrap()).unwrap();
    let old_call = call(&mut drone);
    let packet = call(&mut drone);
    let answer = answer_to(&mut ground, &packet);
    assert_eq!(drone.hear(&answer, START), Ok(Heard::Answered));
    ground.receive(&drone.say(b"here").unwrap(), START).unwrap();

    answer_to(&mut ground, &old_call);
    assert_eq!(error_of(&mut ground, &packet), Refusal::AlreadySeen.to_string());
    let received = ground.receive(&drone.say(b"still here").unwrap(), START).unwrap();
    assert_eq!(received, Received::Message(b"still here".to_vec()));
    let order = ground.order(DRONE, Order::Land, START).unwrap();
    assert_eq!(drone.hear(&order, START), Ok(Heard::Order(Order::Land)));
}

#[test]
fn inverse_after_a_cut_of_power_in_flight_the_drone_calls_again() {
    let (drone, mut ground) = in_flight();
    drop(drone);
    let (mut drone, _) = paired(&pairing_key().unwrap()).unwrap();
    assert!(is_refused(&mut ground, &call(&mut drone)));

    let key = pairing_key().unwrap();
    let (mut drone, mut ground) = paired(&key).unwrap();
    take_off(&mut drone, &mut ground, START).unwrap();
    ground.receive(&drone.say(b"here").unwrap(), START).unwrap();
    let (mut restarted, _) = paired(&key).unwrap();
    take_off(&mut restarted, &mut ground, START).unwrap();
    let received = ground.receive(&restarted.say(b"back").unwrap(), START).unwrap();
    assert_eq!(received, Received::Message(b"back".to_vec()));
    assert_eq!(ground.lost(DRONE), 0);

    // The first messages of a flight may be lost too: they are counted from its start, and not from the flight before.
    let packet = call(&mut restarted);
    let answer = answer_to(&mut ground, &packet);
    restarted.hear(&answer, START).unwrap();
    let packets: Vec<Vec<u8>> = (0..10).map(|_| restarted.say(b"back").unwrap()).collect();
    ground.receive(&packets[9], START).unwrap();
    assert_eq!(ground.lost(DRONE), 9);
}

#[test]
fn derived_the_dictionary_fits_and_names_its_version() {
    let messages = messages_of_a_flight(1, 1_500);
    let messages: Vec<&[u8]> = messages.iter().map(String::as_bytes).collect();
    let dictionary = learn(&messages, NonZeroU8::new(7).unwrap()).unwrap();
    assert!(dictionary.len() <= 1024);
    assert_eq!(bitcoin2050_zstd::Dictionary::parse(&dictionary).unwrap().identifier(), 7);
}

#[test]
fn derived_a_board_has_the_dictionary_that_the_earlier_flights_teach() {
    let earlier = messages_of_a_flight(1, 2_000);
    let earlier: Vec<&[u8]> = earlier.iter().map(String::as_bytes).collect();
    let learned = learn(&earlier, NonZeroU8::MIN).unwrap();
    assert_eq!(learned, on_a_board::DICTIONARY);
}

const EXPECTED_OF_A_BOARD: [&str; 7] = [
    "before the call: the ground did not answer yet",
    "a message: 165 bytes of JSON, 70 on the radio, sealed",
    "600 messages: 566 opened, 34 lost",
    "a stranger changes an order: refused, changed on the way, or not from the other end",
    "the ground says to return home: obeyed, ReturnHome",
    "a stranger sends it again: refused, it came already",
    "an order kept back for ten seconds: refused, too late",
];

/// What the emulators do on the processor of a chip.
#[test]
fn inverse_the_program_of_a_board_says_the_same_as_the_computer() {
    let port = board_in_a_thread::board(1, None, |cable, flash| {
        firmware::run(cable, on_board::ByCable, flash, 0, |bytes| getrandom::fill(bytes).unwrap())
    });
    let told = on_a_board::fly(&port).unwrap();
    assert_eq!(told, EXPECTED_OF_A_BOARD, "{}", told.join("\n"));
}
