//! What ends a link, in both directions, and what goes through.

use std::error::Error;
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_zmtp::{Ping, SocketType, encode_message, greeting, shake_hands};

use crate::intruder::shares::own_share_of;
use crate::intruder::{Intruder, Moment, Reader, Reports, Stage, Trick, at_each_moment};
use crate::key_files::read_key;
use crate::link::{
    Line, Link, LinkError, MOST_LINES_OF_ONE, Report, Reported, TIME_TO_COME_IN,
    TIME_TO_TAKE_TURNS, listen_on, new_key_for, place_of, who_gives_way,
};
use crate::sealed::Direction;
use crate::session::{Calling, Random};

const PATIENCE: Duration = Duration::from_secs(20);
/// For the lines that somebody cuts: each end sees it soon.
const SHORT_SILENCE: Duration = Duration::from_secs(1);
const CHANGED: &str = "a message was changed on the way, or is not from the other end";
const TWICE: &str = "a message came twice";
const MISSING: &str = "a message was taken on the way";
const CUT: &str = "the line was cut";
const SILENT: &str = "it no longer answers";

fn line(report: Report) -> Line {
    let (longest_silence, longest_delay) = (PATIENCE, PATIENCE);
    Line { purpose: "echo 1", largest_bytes: 1000, longest_silence, longest_delay, report }
}

fn quiet() -> Line {
    line(Arc::new(|_| {}))
}

fn soon_silent(line: Line) -> Line {
    Line { longest_silence: SHORT_SILENCE, ..line }
}

/// The temporary folder of a server is that of all its accounts. Somebody made the folders that come next, with a link in each: the keys of the
/// demonstration went where these links lead.
#[cfg(unix)]
#[test]
fn breaking_a_demonstration_writes_in_no_folder_of_somebody_else() {
    use std::fs;
    let theirs = Stage::with_keys_of(&[]).unwrap();
    let place = std::env::temp_dir();
    let next = |play| place.join(format!("cookbook-zmtp-{}-{play}", std::process::id()));
    for play in 0..300 {
        fs::create_dir_all(next(play)).unwrap();
        std::os::unix::fs::symlink(&theirs.folder, next(play).join("keys")).ok();
    }
    let made = Stage::with_keys_of(&["ana"]).map(|stage| stage.key_of("ana").exists());
    for play in 0..300 {
        fs::remove_dir_all(next(play)).ok();
    }
    assert_eq!(made.map_err(|error| error.to_string()), Ok(true));
    assert_eq!(fs::read_dir(&theirs.folder).unwrap().count(), 0);
}

type Message = Vec<Vec<u8>>;

/// A server that sends back what it hears, and says it in the channel.
struct Echo {
    stage: Stage,
    address: SocketAddr,
    reports: Reports,
    heard: Receiver<Message>,
}

fn echo() -> Echo {
    echo_on(|line| line)
}

fn echo_on(changed: impl Fn(Line) -> Line) -> Echo {
    let stage = Stage::with_keys_of(&["ana", "ben"]).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (report, reports) = Reports::new();
    let (sender, heard) = channel();
    let (keys, line) = (stage.keys(), changed(line(report)));
    thread::spawn(move || {
        line.serve(&listener, &keys, move |_name, link| {
            while let Some(message) = link.hear()? {
                let parts: Vec<&[u8]> = message.iter().map(Vec::as_slice).collect();
                link.say(&parts)?;
                sender.send(message)?;
            }
            Ok(())
        })
    });
    Echo { stage, address, reports, heard }
}

/// The link of ana, once a first message went to the server and came back.
fn call(echo: &Echo, address: &str) -> Link {
    call_on(&quiet(), echo, address)
}

fn call_on(line: &Line, echo: &Echo, address: &str) -> Link {
    let mut link = line.call(address, &echo.stage.key_of("ana")).unwrap();
    link.say(&[b"hello"]).unwrap();
    assert_eq!(link.hear().unwrap().unwrap(), [b"hello"]);
    assert_eq!(echo.heard.recv_timeout(PATIENCE).unwrap(), [b"hello"]);
    link
}

/// For a test that opens many lines: beside those of all the others, they would be more files than a program may open, 256 on some systems. False
/// in the program that started the other one, once it has passed.
fn has_its_own_program() -> bool {
    own_share_of(1).is_some()
}

fn error_of(link: Result<Link, LinkError>) -> String {
    link.err().unwrap().to_string()
}

#[test]
fn passing_messages_go_both_ways_with_their_parts() {
    let echo = echo();
    let mut link = call(&echo, &echo.address.to_string());
    let of_many_parts: Message = (0..200).map(|part| vec![part]).collect();
    for message in [
        vec![b"one".to_vec()],
        vec![b"two".to_vec(), Vec::new(), vec![0; 900]],
        of_many_parts,
        Vec::new(), // nothing in it, and it arrives like the others
    ] {
        let parts: Vec<&[u8]> = message.iter().map(Vec::as_slice).collect();
        link.say(&parts).unwrap();
        assert_eq!(link.hear().unwrap(), Some(message));
    }
}

/// Both ends know that all was said, and that all has come.
#[test]
fn passing_a_goodbye_ends_the_link_for_both() {
    let echo = echo();
    let mut link = call(&echo, &echo.address.to_string());
    link.say(&[b"the last word"]).unwrap();
    link.hang_up().unwrap();
    assert_eq!(echo.heard.recv_timeout(PATIENCE).unwrap(), [b"the last word"]);
    assert_eq!(link.say(&[b"one more"]).unwrap_err().to_string(), "it hung up");
    assert!(link.hear().unwrap().is_none());
}

/// A server may speak at once. Whoever calls hears first that they are let in, however busy the machine is.
#[test]
fn passing_a_server_that_speaks_first_is_heard() {
    let stage = Stage::with_keys_of(&["ana"]).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let keys = stage.keys();
    thread::spawn(move || {
        quiet().serve(&listener, &keys, |_name, link| Ok(link.say(&[b"welcome"])?))
    });
    for _ in 0..100 {
        let mut link = quiet().call(&address, &stage.key_of("ana")).unwrap();
        assert_eq!(link.hear().unwrap().unwrap(), [b"welcome"]);
        link.hang_up().unwrap();
    }
}

#[test]
fn breaking_whoever_has_no_key_or_another_one_is_not_let_in() {
    let echo = echo();
    let address = echo.address.to_string();
    let stranger = echo.stage.folder.join("strangers");
    new_key_for(stranger.to_str().unwrap(), "eve").unwrap();
    let not_let_in = |name| {
        format!(
            "it did not let us in: is {name}.key in its folder, the same as ours? The other end wrote why"
        )
    };
    assert_eq!(error_of(quiet().call(&address, &stranger.join("eve.key"))), not_let_in("eve"));
    assert_eq!(
        echo.reports.next_with("not let in").unwrap(),
        "not let in, nobody here is called \"eve\""
    );
    let false_key = echo.stage.false_key_of("ana").unwrap();
    assert_eq!(error_of(quiet().call(&address, &false_key)), not_let_in("ana"));
    assert_eq!(
        echo.reports.next_with("not let in").unwrap(),
        "not let in, this is not the key of ana"
    );
}

/// Somebody opens lines without end: a line of report for each would fill the disk, and hide what matters. The first one is told, then how many
/// they were, once a minute.
#[test]
fn breaking_a_stranger_who_calls_without_end_does_not_fill_the_reports() {
    let echo = echo();
    for _ in 0..30 {
        let mut stranger = TcpStream::connect(echo.address).unwrap();
        stranger.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        let _ = stranger.read_to_end(&mut Vec::new()); // until it is hung up on
    }
    // One of ours has a wrong key at the same time: it is told all the same.
    let false_key = echo.stage.false_key_of("ana").unwrap();
    assert!(matches!(
        quiet().call(&echo.address.to_string(), &false_key),
        Err(LinkError::NotLetIn(_))
    ));
    let mut told = Vec::new();
    while told.last().is_none_or(|line| line != "not let in, this is not the key of ana") {
        told.push(echo.reports.next_with("not let in").unwrap());
    }
    assert_eq!(told.len(), 2, "{told:?}");

    let (mut refusals, now) = (Reported::default(), Instant::now());
    let mut stranger = |name: &str, second: u64| {
        let error = LinkError::Stranger(name.to_owned());
        refusals.refusal(&error, now + Duration::from_secs(second))
    };
    assert_eq!(stranger("a", 0).unwrap(), "not let in, nobody here is called \"a\"");
    // Another name each time is still the same stranger.
    assert_eq!(["b", "c", "d"].map(|name| stranger(name, 59)), [None, None, None]);
    let words = "not let in, nobody here is called \"e\", and 3 others since the last report";
    assert_eq!(stranger("e", 60).unwrap(), words);
    assert_eq!(stranger("f", 120).unwrap(), "not let in, nobody here is called \"f\"");
}

/// The key is good, and nobody looks for a fault in it: both ends are told that the address is the wrong one.
#[test]
fn breaking_a_good_key_for_another_service_is_told_so() {
    let echo = echo();
    let other_service = Line { purpose: "vault 1", ..quiet() };
    let refused = other_service.call(&echo.address.to_string(), &echo.stage.key_of("ana"));
    let reason = "ana has the right key, and calls \"vault 1\", when this is \"echo 1\": is it the right address?";
    assert_eq!(error_of(refused), format!("the other end says no: {reason}"));
    assert_eq!(echo.reports.next_with("not let in").unwrap(), format!("not let in, {reason}"));
}

#[test]
fn breaking_a_false_server_is_seen_before_anything_is_said() {
    let (true_echo, false_echo) = (echo(), echo());
    // Both have a key called ana, and it is not the same.
    let called = quiet().call(&false_echo.address.to_string(), &true_echo.stage.key_of("ana"));
    assert!(matches!(called, Err(LinkError::NotLetIn(name)) if name == "ana"));
    // One that answers anything.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        shake_hands(&mut stream, SocketType::Router).unwrap();
        stream.write_all(&encode_message(&[&[7; 52]])).unwrap();
        let _ = stream.read(&mut [0; 1000]);
        let _ = stream.read(&mut [0; 1000]);
    });
    let called = quiet().call(&address, &true_echo.stage.key_of("ana"));
    assert_eq!(error_of(called), "who answers does not have our key");
}

/// What each trick gives at the end that reads the message.
const ENDS: [(Trick, &str); 8] = [
    (Trick::Change, CHANGED),
    (Trick::SendTwice, TWICE),
    (Trick::TakeAway, MISSING),
    (Trick::HoldBack, MISSING),
    (Trick::SlipOneIn, CHANGED),
    (Trick::CutBefore, CUT),
    (Trick::CutAfter, CUT),
    (Trick::KeepAll, SILENT),
];

#[test]
fn breaking_whatever_somebody_does_to_a_message_ends_the_link_at_the_server() {
    if !has_its_own_program() {
        return;
    }
    for (trick, reason) in ENDS {
        let echo = echo_on(soon_silent);
        let intruder = Intruder::in_front_of(echo.address).unwrap();
        let link = call_on(&soon_silent(quiet()), &echo, &intruder.address);
        intruder.play(trick, Reader::Server);
        for word in ["pay 10", "pay 20", "pay 30"] {
            link.say(&[word.as_bytes()]).ok(); // the line may be cut already
        }
        let reported = echo.reports.next_with("ana is gone").unwrap();
        assert_eq!(reported, format!("ana is gone: {reason}"), "{trick:?}");
        // What was taken is the start of what was said.
        let taken: Vec<Message> = echo.heard.try_iter().collect();
        let said = ["pay 10", "pay 20", "pay 30"].map(|word| vec![word.as_bytes().to_vec()]);
        assert!(said.starts_with(&taken), "{trick:?}: {taken:?}");
    }
}

#[test]
fn breaking_whatever_somebody_does_to_a_message_ends_the_link_at_the_caller() {
    if !has_its_own_program() {
        return;
    }
    for (trick, reason) in ENDS {
        let echo = echo_on(soon_silent);
        let intruder = Intruder::in_front_of(echo.address).unwrap();
        let mut link = call_on(&soon_silent(quiet()), &echo, &intruder.address);
        intruder.play(trick, Reader::Caller);
        for word in ["pay 10", "pay 20", "pay 30"] {
            link.say(&[word.as_bytes()]).ok();
        }
        let ended = loop {
            match link.hear() {
                Ok(message) => assert!(message.is_some(), "{trick:?}"),
                Err(error) => break error.to_string(),
            }
        };
        assert_eq!(ended, reason, "{trick:?}");
        // It is over for good: nothing that comes later is taken.
        assert_eq!(link.hear().unwrap_err().to_string(), CUT);
    }
}

/// The whole conversation, with somebody who strikes at each of its moments: the server never takes a part of it for the whole.
#[test]
fn breaking_a_conversation_that_somebody_touches_is_never_taken_for_a_whole_one() {
    let said: Vec<Message> = (0..5_u8).map(|number| vec![vec![number]]).collect();
    let story = |moment: Moment| {
        let stage = Stage::with_keys_of(&["ana"]).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = listener.local_addr().unwrap();
        let (sender, heard) = channel();
        let (keys, line) = (stage.keys(), soon_silent(quiet()));
        thread::spawn(move || {
            line.serve(&listener, &keys, move |_name, link| {
                let mut messages = Vec::new();
                let ended = loop {
                    match link.hear() {
                        Ok(Some(message)) => messages.push(message),
                        Ok(None) => break true,
                        Err(_) => break false,
                    }
                };
                Ok(sender.send((messages, ended))?)
            })
        });
        let intruder = Intruder::who_waits_for(server, moment).unwrap();
        let link = soon_silent(quiet()).call(&intruder.address, &stage.key_of("ana"));
        let Ok(mut link) = link else { return }; // they struck at the door, and nothing was said
        let all_left = said.iter().all(|message| link.say(&[&message[0]]).is_ok());
        let all_came = all_left && link.hang_up().is_ok();
        drop(link);
        let (messages, is_whole) = heard.recv_timeout(PATIENCE).unwrap();
        assert!(said.starts_with(&messages), "{moment:?}: {messages:?}");
        assert!(!(is_whole || all_came) || messages == said, "{moment:?}: {messages:?}");
    };
    at_each_moment(14, story);
}

#[test]
fn breaking_a_recorded_call_opens_nothing_the_second_time() {
    let echo = echo();
    let intruder = Intruder::in_front_of(echo.address).unwrap();
    let link = call(&echo, &intruder.address);
    link.say(&[b"open the door"]).unwrap();
    echo.heard.recv_timeout(PATIENCE).unwrap();
    // The name, the call and the first sign of life, sent again on a new connection.
    let mut stream = TcpStream::connect(echo.address).unwrap();
    shake_hands(&mut stream, SocketType::Dealer).unwrap();
    let seen = intruder.seen();
    let name = seen.iter().position(|frame| frame == b"ana").unwrap();
    stream.write_all(&encode_message(&[&seen[name], &seen[name + 1]])).unwrap();
    assert_ne!(stream.read(&mut [0; 1000]).unwrap(), 0);
    // After the call come the answer, and what ana said then.
    stream.write_all(&encode_message(&[&seen[name + 3]])).unwrap();
    assert_eq!(
        echo.reports.next_with("not let in").unwrap(),
        "not let in, somebody sends an old call of ana again"
    );
    assert!(matches!(echo.heard.try_recv(), Err(TryRecvError::Empty)));
}

#[test]
fn breaking_a_key_that_is_taken_away_ends_the_link_even_of_somebody_who_says_nothing() {
    let echo = echo_on(soon_silent);
    let mut ana = call_on(&soon_silent(quiet()), &echo, &echo.address.to_string());
    std::fs::remove_file(echo.stage.key_of("ana")).unwrap();
    assert_eq!(
        echo.reports.next_with("ana").unwrap(),
        "ana is gone: the key of ana was taken away"
    );
    assert_eq!(ana.hear().unwrap_err().to_string(), CUT);
}

/// A screen that shows what a server says: the thread that speaks sees first that the key is gone, and the reason is the right one all the same.
#[test]
fn derived_the_reason_is_the_key_when_the_server_was_speaking() {
    let stage = Stage::with_keys_of(&["hall"]).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let (address, keys) = (listener.local_addr().unwrap().to_string(), stage.keys());
    let (report, reports) = Reports::new();
    thread::spawn(move || {
        line(report).serve(&listener, &keys, |_name, link| {
            link.speaker().speak(|screen| {
                loop {
                    screen.say(&[b"21 degrees"])?;
                    thread::sleep(Duration::from_millis(5));
                }
            })?;
            while link.hear()?.is_some() {}
            Ok(())
        })
    });
    let mut screen = quiet().call(&address, &stage.key_of("hall")).unwrap();
    screen.hear().unwrap();
    std::fs::remove_file(stage.key_of("hall")).unwrap();
    let gone = reports.next_with("hall is gone").unwrap();
    assert_eq!(gone, "hall is gone: the key of hall was taken away");
}

/// The key was stolen, and a new one is made at once under the same name: the thief is still on the line, with the old one.
#[test]
fn breaking_a_new_key_in_the_place_of_the_old_one_ends_the_link_too() {
    let echo = echo_on(soon_silent);
    let mut thief = call_on(&soon_silent(quiet()), &echo, &echo.address.to_string());
    let key = echo.stage.key_of("ana");
    std::fs::remove_file(&key).unwrap();
    new_key_for(echo.stage.keys().to_str().unwrap(), "ana").unwrap();
    let reported = echo.reports.next_with("ana is gone").unwrap();
    assert_eq!(reported, "ana is gone: the key of ana was taken away");
    assert_eq!(thief.hear().unwrap_err().to_string(), CUT);
    let mut ana = call(&echo, &echo.address.to_string());
    ana.hang_up().unwrap();
}

/// Made so soon after the old one that its file has the same date.
#[test]
fn breaking_a_new_key_with_the_date_of_the_old_one_ends_the_link_too() {
    let echo = echo_on(soon_silent);
    let mut thief = call_on(&soon_silent(quiet()), &echo, &echo.address.to_string());
    let old_key = echo.stage.key_of("ana");
    let date = std::fs::metadata(&old_key).unwrap().modified().unwrap();
    let elsewhere = Stage::with_keys_of(&["ana"]).unwrap();
    let new_key = elsewhere.key_of("ana");
    std::fs::File::options().write(true).open(&new_key).unwrap().set_modified(date).unwrap();

    std::fs::rename(&new_key, &old_key).unwrap();

    let reported = echo.reports.next_with("ana is gone").unwrap();
    assert_eq!(reported, "ana is gone: the key of ana was taken away");
    assert_eq!(thief.hear().unwrap_err().to_string(), CUT);
}

#[test]
fn breaking_a_message_too_long_does_not_leave_and_the_link_goes_on() {
    let echo = echo();
    let mut link = call(&echo, &echo.address.to_string());
    let too_long = "a message of 1009 bytes, above the limit of 1000";
    assert_eq!(quiet().check(&[&[7; 1000]]).unwrap_err().to_string(), too_long);
    assert_eq!(link.say(&[&[7; 1000]]).unwrap_err().to_string(), too_long);
    link.say(&[&[7; 991]]).unwrap();
    assert_eq!(link.hear().unwrap(), Some(vec![vec![7; 991]]));
}

/// The one who called reads the reason, and not a line that was cut.
#[test]
fn breaking_what_the_server_does_not_understand_is_answered_with_a_reason() {
    let stage = Stage::with_keys_of(&["ana"]).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let keys = stage.keys();
    thread::spawn(move || {
        quiet().serve(&listener, &keys, |_name, link| {
            link.hear()?;
            Err("we do not sell sofas".into())
        })
    });
    let mut link = quiet().call(&address, &stage.key_of("ana")).unwrap();
    link.say(&[b"a sofa"]).unwrap();
    let ended = link.hear().unwrap_err().to_string();
    assert_eq!(ended, "the other end says no: we do not sell sofas");
    assert!(link.hear().unwrap().is_none());
}

/// The right key, under a name that leads out of the folder and back.
#[test]
fn breaking_a_name_that_is_a_path_is_not_let_in() {
    let echo = echo();
    let key = read_key(&echo.stage.key_of("ana")).unwrap();
    let mut calling = Calling::new(key, Direction::FromDevice);
    let random = Random::new(std::array::from_fn(|place| place as u8)).unwrap();
    let call = calling.call(random, b"echo 1");
    let mut stream = TcpStream::connect(echo.address).unwrap();
    shake_hands(&mut stream, SocketType::Dealer).unwrap();
    stream.write_all(&encode_message(&[b"../keys/ana", &call.unwrap()])).unwrap();
    let refused = echo.reports.next_with("not let in").unwrap();
    assert_eq!(refused, "not let in, nobody here is called \"../keys/ana\"");
}

/// They keep all that ana says, and make the connection look alive with questions that anybody can ask.
#[test]
fn breaking_questions_of_zeromq_do_not_stand_for_the_other_end() {
    let echo = echo_on(soon_silent);
    let intruder = Intruder::in_front_of(echo.address).unwrap();
    let _ana = call_on(&soon_silent(quiet()), &echo, &intruder.address);
    for reader in [Reader::Server, Reader::Caller] {
        intruder.play(Trick::KeepAll, reader);
    }
    thread::sleep(SHORT_SILENCE / 2); // both ends have said that they are there since
    let (over, is_over) = channel::<()>();
    let questions = Ping::new().encode().repeat(1_000);
    let asking = thread::spawn(move || {
        while is_over.try_recv() == Err(TryRecvError::Empty) {
            intruder.send_bytes(&questions).ok(); // until the server hangs up
        }
    });
    assert_eq!(echo.reports.next_with("ana").unwrap(), format!("ana is gone: {SILENT}"));
    drop(over);
    asking.join().unwrap();
}

/// A server that says a number every ten milliseconds, for ever.
fn counting() -> (Stage, SocketAddr) {
    let stage = Stage::with_keys_of(&["ana"]).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let (address, keys) = (listener.local_addr().unwrap(), stage.keys());
    thread::spawn(move || {
        quiet().serve(&listener, &keys, |_name, link| {
            for number in 0_u32.. {
                link.say(&[&number.to_le_bytes()])?;
                thread::sleep(Duration::from_millis(10));
            }
            Ok(())
        })
    });
    (stage, address)
}

/// Whoever holds the cable changes nothing and takes nothing away. Each message waits a little longer than the one before, and in the morning
/// the screen would show the evening.
#[test]
fn breaking_messages_that_come_later_and_later_end_the_link() {
    let (stage, server) = counting();
    let intruder = Intruder::who_keeps_back(server, Duration::from_millis(100)).unwrap();
    let line = Line { longest_delay: Duration::from_secs(1), ..quiet() };
    let mut link = line.call(&intruder.address, &stage.key_of("ana")).unwrap();
    let mut heard = 0;
    let error = loop {
        match link.hear() {
            Ok(message) => assert!(message.is_some() && heard < 1_000, "nothing is late"),
            Err(error) => break error,
        }
        heard += 1;
    };
    let late = "the messages come late: the line is slow, or somebody keeps them back";
    assert_eq!(error.to_string(), late);
    // Ninety milliseconds more for each of them: a second is there after twelve.
    assert!((2..40).contains(&heard), "{heard}");
}

/// What waits at our own door while we work is not late.
#[test]
fn neutral_a_program_that_was_busy_hears_all_that_waited() {
    let (stage, server) = counting();
    let line = Line { longest_delay: Duration::from_millis(500), ..quiet() };
    let mut link = line.call(&server.to_string(), &stage.key_of("ana")).unwrap();
    for expected in 0_u32..300 {
        if [0, 10].contains(&expected) {
            thread::sleep(Duration::from_secs(2));
        }
        assert_eq!(link.hear().unwrap().unwrap(), [expected.to_le_bytes()], "{expected}");
    }
}

/// Seventy who say nothing hold every place at the door. Those who have a key come in at once all the same.
#[test]
fn neutral_strangers_who_say_nothing_keep_nobody_out() {
    if !has_its_own_program() {
        return;
    }
    let echo = echo();
    let mut silent: Vec<TcpStream> =
        (0..70).map(|_| TcpStream::connect(echo.address).unwrap()).collect();
    for _ in 0..5 {
        let started = Instant::now();
        call(&echo, &echo.address.to_string());
        // A stranger who is not sent away for somebody else leaves after this time only.
        assert!(started.elapsed() < TIME_TO_COME_IN * 4 / 5);
    }
    // The first ones had to leave for the others, and the last ones are still at the door.
    let mut is_open = |place: usize| {
        let stranger = &mut silent[place];
        stranger.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
        let ended = stranger.read_exact(&mut [0; 200]).unwrap_err().kind();
        matches!(ended, ErrorKind::WouldBlock | ErrorKind::TimedOut) // each system has its own
    };
    assert_eq!([is_open(0), is_open(69)], [false, true]);
}

/// Somebody opens lines by hundreds from one address: they push out their own, and those who call from elsewhere keep their place.
#[test]
fn breaking_a_flood_from_one_address_pushes_out_its_own() {
    let place = |text: &str| place_of(text.parse().unwrap());
    let (flood, ana, ben) = (place("203.0.113.7"), place("198.51.100.1"), place("192.0.2.9"));
    assert_eq!(who_gives_way(&[ana, flood, ben, flood, flood]), 1);
    // One of them each: the first to come.
    assert_eq!(who_gives_way(&[ana, flood, ben]), 0);
    // The same line at home, whatever its last digits, and an IPv4 address written in the other way.
    let home = ["2001:db8:1:2::1", "2001:db8:1:2:ffff::9"].map(place);
    assert_eq!(who_gives_way(&[ana, home[0], ben, home[1]]), 1);
    assert_eq!(place("::ffff:203.0.113.7"), flood);
}

/// A system lets a program open 256 files, or 1,024, and a connection is one of them. This test starts itself again where 60 are allowed: both
/// ends of twenty links have to fit.
#[cfg(unix)]
#[test]
fn derived_each_end_of_a_link_is_one_open_file() {
    const IS_LIMITED: &str = "COOKBOOK_FEW_OPEN_FILES";
    if std::env::var_os(IS_LIMITED).is_some() {
        let echo = echo();
        let address = echo.address.to_string();
        let links: Vec<Link> = (0..20).map(|_| call(&echo, &address)).collect();
        return assert_eq!(links.len(), 20);
    }
    let again = r#"ulimit -n 60; exec "$0" --exact link_tests::derived_each_end_of_a_link_is_one_open_file"#;
    let mut program = std::process::Command::new("sh");
    program.args(["-c", again]).arg(std::env::current_exe().unwrap()).env(IS_LIMITED, "yes");
    let ended = program.output().unwrap();
    let said = String::from_utf8_lossy(&ended.stdout);
    assert!(ended.status.success() && said.contains("1 passed"), "{said}");
}

/// One key was stolen, and the thief opens lines with it until there are none left. The others still come in, and so does the machine whose key it is.
#[test]
fn breaking_one_stolen_key_does_not_take_the_lines_of_the_others() {
    if !has_its_own_program() {
        return;
    }
    let echo = echo();
    let address = echo.address.to_string();
    let key = echo.stage.key_of("ana");
    let mut held: Vec<Link> =
        (0..MOST_LINES_OF_ONE + 2).map(|_| quiet().call(&address, &key).unwrap()).collect();
    let reported = echo.reports.next_with("ana").unwrap();
    assert_eq!(reported, "ana has 16 lines open, and its oldest one ends");
    // The two oldest ones gave way, one after the other.
    for mut old in held.drain(..2) {
        assert_eq!(old.hear().unwrap_err().to_string(), CUT);
    }
    for link in &mut held {
        link.say(&[b"here"]).unwrap();
        assert_eq!(link.hear().unwrap().unwrap(), [b"here"]);
    }
    let started = Instant::now();
    let mut ben = quiet().call(&address, &echo.stage.key_of("ben")).unwrap();
    ben.hang_up().unwrap();
    assert!(started.elapsed() < TIME_TO_TAKE_TURNS, "ben waited for a line of ana");
}

/// A web site asks fifty things at the same moment, each on a line of its own. None of them loses its line for the others.
#[test]
fn neutral_many_short_calls_of_one_key_take_turns() {
    if !has_its_own_program() {
        return;
    }
    let echo = echo();
    let (address, key) = (echo.address.to_string(), echo.stage.key_of("ana"));
    let ask = || {
        let mut link = quiet().call(&address, &key)?;
        link.say(&[b"how many lamps?"])?;
        let answer = link.hear()?;
        thread::sleep(Duration::from_millis(50)); // the others are at the door meanwhile
        link.hang_up()?;
        Ok::<_, LinkError>(answer)
    };
    let answers: Vec<_> = thread::scope(|scope| {
        let asking: Vec<_> = (0..50).map(|_| scope.spawn(ask)).collect();
        asking.into_iter().map(|asked| asked.join().unwrap()).collect()
    });
    for answer in answers {
        assert_eq!(answer.unwrap().unwrap(), [b"how many lamps?"]);
    }
    assert_eq!(echo.reports.already_with("ana"), None);
}

/// Some disks give `ana.key` to whoever asks for `ANA.key`: a thief would have as many names as there are ways to write it.
#[test]
fn breaking_a_name_in_other_letters_is_not_let_in() {
    let echo = echo();
    let copy = echo.stage.folder.join("ANA.key");
    std::fs::copy(echo.stage.key_of("ana"), &copy).unwrap();
    let refused = quiet().call(&echo.address.to_string(), &copy);
    assert!(matches!(refused, Err(LinkError::NotLetIn(name)) if name == "ANA"));
    let reported = echo.reports.next_with("not let in").unwrap();
    assert_eq!(reported, "not let in, nobody here is called \"ANA\"");
}

/// Whoever comes and goes with a good key, a thousand times a minute, does not fill the disk either.
#[test]
fn breaking_a_line_that_ends_without_end_does_not_fill_the_reports() {
    let (mut reported, now) = (Reported::default(), Instant::now());
    let mut end_of = |name: &str, second: u64| {
        reported.end(name, &LinkError::Cut, now + Duration::from_secs(second))
    };
    for _ in 0..20 {
        assert_eq!(end_of("ana", 0).unwrap(), "ana is gone: the line was cut");
    }
    assert_eq!([0, 30, 59].map(|second| end_of("ana", second)), [None, None, None]);
    // Those of another key are told all the same.
    assert_eq!(end_of("ben", 59).unwrap(), "ben is gone: the line was cut");
    let words = "ana is gone: the line was cut, and 3 others since the last report";
    assert_eq!(end_of("ana", 60).unwrap(), words);
}

/// A path comes first in a reason, and what happened comes last.
#[test]
fn breaking_a_long_reason_is_read_to_its_end() {
    let stage = Stage::with_keys_of(&["ana"]).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let keys = stage.keys();
    thread::spawn(move || {
        quiet().serve(&listener, &keys, |_name, _link| {
            Err(format!("/shop/{}/prices.csv: No space left on device", "é".repeat(900)).into())
        })
    });
    let mut link = quiet().call(&address, &stage.key_of("ana")).unwrap();
    let reason = link.hear().unwrap_err().to_string();
    assert!(reason.starts_with("the other end says no: /shop/é"), "{reason}");
    assert!(reason.ends_with("é/prices.csv: No space left on device"), "{reason}");
}

/// The system gives no more files: nobody comes in, and whoever reads the reports knows why.
#[cfg(unix)]
#[test]
fn breaking_a_call_that_the_system_does_not_allow_is_reported() {
    const IS_LIMITED: &str = "COOKBOOK_NO_MORE_FILES";
    if std::env::var_os(IS_LIMITED).is_some() {
        let echo = echo();
        let own_program = std::env::current_exe().unwrap();
        let mut files: Vec<_> =
            std::iter::from_fn(|| std::fs::File::open(&own_program).ok()).collect();
        files.pop(); // one is left, for the end that calls
        let _caller = TcpStream::connect(echo.address).unwrap();
        let reported = echo.reports.next_with("a call").unwrap();
        assert!(reported.starts_with("a call could not be taken: Too many open files"));
        return;
    }
    let again = r#"ulimit -n 60; exec "$0" --exact link_tests::breaking_a_call_that_the_system_does_not_allow_is_reported"#;
    let mut program = std::process::Command::new("sh");
    program.args(["-c", again]).arg(std::env::current_exe().unwrap()).env(IS_LIMITED, "yes");
    let ended = program.output().unwrap();
    let said = String::from_utf8_lossy(&ended.stdout);
    assert!(ended.status.success() && said.contains("1 passed"), "{said}");
}

/// They are out after five seconds, however they use them, and those who have a key come in meanwhile.
#[test]
fn neutral_a_stranger_who_sends_a_letter_at_a_time_holds_nobody() {
    let echo = echo();
    let started = Instant::now();
    let mut slow = TcpStream::connect(echo.address).unwrap();
    let mut slow_hand = slow.try_clone().unwrap();
    thread::spawn(move || {
        for byte in greeting() {
            if slow_hand.write_all(&[byte]).is_err() {
                return;
            }
            thread::sleep(Duration::from_millis(500));
        }
    });
    call(&echo, &echo.address.to_string());
    assert!(started.elapsed() < Duration::from_secs(3));
    slow.read_to_end(&mut Vec::new()).ok(); // until the server hangs up
    assert!(started.elapsed() < Duration::from_secs(10));
}

/// Nobody has anything to say, for longer than the longest silence: each end says by itself that it is there.
#[test]
fn neutral_a_quiet_link_stays_open() {
    let echo = echo_on(soon_silent);
    let mut link = call_on(&soon_silent(quiet()), &echo, &echo.address.to_string());
    let silence = link.hear_within(2 * SHORT_SILENCE).unwrap_err();
    assert_eq!(silence.to_string(), "nothing came in time");
    link.say(&[b"again"]).unwrap();
    assert_eq!(link.hear().unwrap(), Some(vec![b"again".to_vec()]));
    assert_eq!(echo.reports.already_with("gone"), None);
}

/// Somebody who works for a long time, and then listens, finds what came meanwhile.
#[test]
fn inverse_who_listens_late_loses_nothing() {
    let echo = echo_on(soon_silent);
    let mut link = call_on(&soon_silent(quiet()), &echo, &echo.address.to_string());
    link.say(&[b"while we work"]).unwrap();
    assert!(matches!(link.hear_within(Duration::ZERO), Err(LinkError::NothingSaid) | Ok(Some(_))));
    link.say(&[b"and after"]).unwrap();
    thread::sleep(2 * SHORT_SILENCE);
    while link.hear().unwrap().unwrap() != [b"and after"] {}
}

/// A program that calls again has the hand of the old line in another thread: the server does not wait for a silence to see that it ended.
#[test]
fn inverse_a_line_ends_with_its_link_whoever_still_holds_a_hand() {
    let echo = echo();
    let link = call(&echo, &echo.address.to_string());
    let hand = link.speaker();
    drop(link);
    let reported = echo.reports.next_with("ana is gone").unwrap();
    assert_eq!(reported, "ana is gone: the line was cut");
    assert_eq!(hand.say(&[b"still me"]).unwrap_err().to_string(), CUT);
}

#[test]
fn derived_the_cable_shows_the_name_and_nothing_that_is_said() {
    let echo = echo();
    let intruder = Intruder::in_front_of(echo.address).unwrap();
    let mut link = call(&echo, &intruder.address);
    link.say(&[b"the code is 4921"]).unwrap();
    link.hear().unwrap();
    assert!(intruder.has_read("ana"));
    for secret in ["code", "4921", "echo 1"] {
        assert!(!intruder.has_read(secret), "{secret}");
    }
}

/// Programs made with libzmq ask with a PING, and leave without an answer.
#[test]
fn derived_a_heartbeat_of_zeromq_is_answered() {
    let echo = echo();
    let intruder = Intruder::in_front_of(echo.address).unwrap();
    let mut link = call(&echo, &intruder.address);
    intruder.send_bytes(&Ping::new().encode()).unwrap();
    link.say(&[b"after"]).unwrap();
    link.hear().unwrap();
    assert!(intruder.has_read("PONG"));
}

#[test]
fn derived_a_name_stays_in_the_folder_and_the_folder_must_be_there() -> Result<(), Box<dyn Error>> {
    let stage = Stage::with_keys_of(&["ana"])?;
    let keys = stage.keys();
    for name in ["../ana", "", "a b", "ana.key", "é"] {
        let refused = new_key_for(keys.to_str().unwrap(), name).unwrap_err().to_string();
        assert_eq!(refused, format!("{name:?}: a name takes letters, digits, - and _"));
    }
    let refused = new_key_for(keys.to_str().unwrap(), "ana").unwrap_err().to_string();
    assert!(refused.ends_with("ana.key: there is a key already, and it is never written over"));
    let nowhere = stage.folder.join("nowhere");
    let without_a_port = listen_on("127.0.0.1", &stage.folder).unwrap_err().to_string();
    assert_eq!(without_a_port, "127.0.0.1: give an address and a port, as in 0.0.0.0:7100");
    // Whoever calls again when a line is cut does not call such an address for ever.
    let nowhere_to_call = quiet().call("127.0.0.1", &keys.join("ana.key")).err().unwrap();
    assert!(!nowhere_to_call.may_pass(), "{nowhere_to_call}");
    let advice = "127.0.0.1: give an address and a port, as in 203.0.113.7:7100";
    assert_eq!(nowhere_to_call.to_string(), advice);
    let refused = listen_on("127.0.0.1:0", &nowhere).unwrap_err().to_string();
    assert_eq!(refused, format!("{}: no such folder: make a key first", nowhere.display()));
    Ok(())
}
