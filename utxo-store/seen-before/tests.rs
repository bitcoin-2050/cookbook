use std::fs;
use std::io::Write;
use std::sync::mpsc::channel;
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use super::seen::Memory::{OnlyLook, Remember};
use super::test_folder::{TestFolder, lose_the_last_steps, see_each_damage};
use super::things::{NotDone, key_of};
use super::*;

/// One run of the program: what it prints for these lines.
fn run_on(folder: &TestFolder, lines: &str, memory: Memory) -> String {
    let mut printed = Vec::new();
    let mut seen = Seen::open_or_make(&folder.0).unwrap();
    seen.pass_new_lines(lines.as_bytes(), &mut printed, memory).unwrap();
    String::from_utf8(printed).unwrap()
}

/// Takes the lines, and cannot give them on: whoever read us is gone.
struct Closed;

impl Write for Closed {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Err(io::ErrorKind::BrokenPipe.into())
    }
}

const MONDAY: &str = include_str!("monday.txt");
const TUESDAY: &str = include_str!("tuesday.txt");

#[test]
fn passing_a_line_comes_out_once_in_the_order_it_came() {
    let folder = TestFolder::new("passing");
    let expected = "evt_1041 order.paid 1999\nevt_1042 order.paid 4500\nevt_1043 order.sent 1041\n";
    assert_eq!(run_on(&folder, MONDAY, Remember), expected);
    let expected = "evt_1044 order.refunded 4500\nevt_1045 order.paid 1250\n";
    assert_eq!(run_on(&folder, TUESDAY, Remember), expected);
}

/// The log went through Excel or Windows on its way: a mark at the start, and another end on each line. The events are the same.
#[test]
fn neutral_a_file_written_again_by_another_program_has_the_same_events() {
    let folder = TestFolder::new("rewritten");
    let of_windows = format!("\u{feff}{}", MONDAY.replace('\n', "\r\n"));
    let printed = run_on(&folder, &of_windows, OnlyLook);
    assert_eq!(printed.replace("\r\n", "\n"), run_on(&folder, MONDAY, OnlyLook));
    run_on(&folder, MONDAY, Remember);
    assert_eq!(run_on(&folder, &of_windows, Remember), "");
}

#[test]
fn passing_an_event_is_acted_on_once() {
    let folder = TestFolder::new("once");
    let mut seen = Seen::open_or_make(&folder.0).unwrap();
    let mut shipped = 0;
    for _ in 0..3 {
        seen.once(b"evt_1041", || -> Result<(), Box<dyn Error>> {
            shipped += 1;
            Ok(())
        })
        .unwrap();
    }
    assert_eq!(shipped, 1);
}

/// A parcel takes seven seconds to ship. The next event was refused meanwhile, `another program is using this folder`, and its parcel never left.
#[test]
fn breaking_an_act_that_lasts_keeps_no_other_event_out() {
    let folder = TestFolder::new("lasts");
    let turns = TestFolder::new("lasts.turns");
    let seen = || Ok(Box::new(open(&folder.0.to_string_lossy(), None)?));
    let act_on = |event: &str, act: &dyn Fn()| -> Result<bool, Box<dyn Error>> {
        once_in_turn(&turns.0, seen, event.as_bytes(), || {
            act();
            Ok(())
        })
    };
    thread::scope(|scope| {
        let ((has_begun, begun), (end, ending)) = (channel(), channel());
        let ending = Mutex::new(ending);
        let first = scope.spawn(move || {
            let ships = || {
                has_begun.send(()).unwrap();
                ending.lock().unwrap().recv().unwrap();
            };
            act_on("evt_1041", &ships).unwrap()
        });
        begun.recv().unwrap();
        let again = scope.spawn(move || act_on("evt_1041", &|| panic!("twice")).unwrap());
        let other = act_on("evt_1042", &|| ()).map_err(|error| error.to_string());
        // The same event waits: whether there is something left to do, only the end of the first act tells.
        thread::sleep(Duration::from_millis(200));
        let is_waiting = !again.is_finished();
        end.send(()).unwrap();
        assert_eq!(other, Ok(true));
        assert_eq!((first.join().unwrap(), is_waiting, again.join().unwrap()), (true, true, false));
    });
}

/// In a server, several threads have one `Seen`: each takes it for an instant.
#[test]
fn derived_twenty_threads_act_once_on_each_event() {
    let folder = TestFolder::new("threads");
    let turns = TestFolder::new("threads.turns");
    let seen = Mutex::new(Seen::open_or_make(&folder.0).unwrap());
    let shipped = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for number in 0..20 {
            let (seen, shipped, turns) = (&seen, &shipped, &turns.0);
            scope.spawn(move || {
                let event = format!("evt_{}", number % 5);
                let seen = || Ok(seen.lock().unwrap_or_else(PoisonError::into_inner));
                once_in_turn::<_, NotDone>(turns, seen, event.as_bytes(), || {
                    shipped.lock().unwrap().push(number % 5);
                    Ok(())
                })
                .unwrap();
            });
        }
    });
    let mut shipped = shipped.into_inner().unwrap();
    shipped.sort_unstable();
    assert_eq!(shipped, [0, 1, 2, 3, 4]);
}

/// One event in 256 waited for another one, for nothing. In the middle of the act of that one, it waited for itself, for ever.
#[test]
fn neutral_an_event_never_waits_for_another_one() {
    const PARCELS: [&str; 2] = ["parcel_234", "parcel_345"];
    let first_byte = |event: &str| key_of(event.as_bytes()).txid[0];
    assert_eq!(PARCELS.map(first_byte), [first_byte("order_1041"); 2]);
    let (tells, told) = channel();
    thread::spawn(move || {
        let folder = TestFolder::new("nested");
        let turns = TestFolder::new("nested.turns");
        let seen = || Ok(Box::new(open(&folder.0.to_string_lossy(), None)?));
        let act_on = |event: &str, act: &dyn Fn()| {
            once_in_turn::<_, Box<dyn Error>>(&turns.0, seen, event.as_bytes(), || {
                act();
                Ok(())
            })
        };
        let each_parcel = || {
            for parcel in PARCELS {
                act_on(parcel, &|| ()).unwrap();
            }
        };
        let is_first = act_on("order_1041", &each_parcel).map_err(|error| error.to_string());
        let left = fs::read_dir(&turns.0).unwrap().map(|file| file.unwrap().file_name());
        tells.send((is_first, left.collect::<Vec<_>>())).unwrap();
    });
    let (is_first, left) = told.recv_timeout(Duration::from_secs(60)).expect("it still waits");
    assert_eq!(is_first, Ok(true));
    assert_eq!(left, ["gate"], "a file for each event would fill the folder");
}

/// The act fails four times out of five, and ten programs try: two of them never act together, and it is done once.
#[test]
fn inverse_whoever_waits_for_an_act_that_fails_does_it_alone() {
    let folder = TestFolder::new("fails-in-turn");
    let turns = TestFolder::new("fails-in-turn.turns");
    let seen = || Ok(Box::new(open(&folder.0.to_string_lossy(), None)?));
    let (at_work, tries, done) = (Mutex::new(()), Mutex::new(0), Mutex::new(0));
    thread::scope(|scope| {
        for _ in 0..10 {
            scope.spawn(|| {
                let _: Result<bool, Box<dyn Error>> =
                    once_in_turn(&turns.0, seen, b"evt_1041", || {
                        let _alone = at_work.try_lock().expect("two at once");
                        *tries.lock().unwrap() += 1;
                        thread::sleep(Duration::from_millis(5));
                        if *tries.lock().unwrap() % 5 != 0 {
                            return Err("no parcel left".into());
                        }
                        *done.lock().unwrap() += 1;
                        Ok(())
                    });
            });
        }
    });
    assert_eq!((*tries.lock().unwrap(), *done.lock().unwrap()), (5, 1));
}

#[test]
fn breaking_an_act_that_fails_is_done_again_next_time() {
    let folder = TestFolder::new("fails");
    let mut seen = Seen::open_or_make(&folder.0).unwrap();
    let error = seen.once(b"evt_1041", || Err::<(), Box<dyn Error>>("no parcel left".into()));
    assert_eq!(error.unwrap_err().to_string(), "no parcel left");
    assert!(seen.once(b"evt_1041", || Ok::<(), Box<dyn Error>>(())).unwrap());
}

/// The second one would be dropped as if it had come before, and its parcel never leaves.
#[test]
fn breaking_an_event_without_a_number_is_not_acted_on() {
    let folder = TestFolder::new("no-number");
    let mut seen = Seen::open_or_make(&folder.0).unwrap();
    for event in [&b""[..], b" \n"] {
        let error = seen.once(event, || -> Result<(), NotDone> { panic!("it was acted on") });
        let expected = "this event has no number: nothing was done".to_owned();
        assert_eq!(error, Err(NotDone::Failed(expected)));
    }
    assert_eq!(seen.things.count(), 0);
}

#[test]
fn breaking_a_folder_with_other_files_is_refused_and_left_alone() {
    let folder = TestFolder::new("breaking");
    fs::create_dir_all(&folder.0).unwrap();
    fs::write(folder.0.join("letter.txt"), "dear").unwrap();
    assert_eq!(Seen::open_or_make(&folder.0).err(), Some(NotOpened::OtherFiles));
    assert_eq!(fs::read(folder.0.join("letter.txt")).unwrap(), b"dear");
}

#[test]
fn breaking_what_could_not_be_given_on_is_not_remembered() {
    let folder = TestFolder::new("closed");
    let mut seen = Seen::open_or_make(&folder.0).unwrap();
    // A pipe that is closed is no error for `command::end`: this one has to be, since nobody knows which lines were read.
    let error = seen.pass_new_lines(MONDAY.as_bytes(), &mut Closed, Remember).unwrap_err();
    assert!(error.downcast_ref::<io::Error>().is_none());
    let words =
        "the last 3 lines that came out may not be remembered, and would then come out again: ";
    assert!(error.to_string().starts_with(words), "{error}");
    // Nothing had to be remembered: whoever stops reading has all that they want.
    let error = seen.pass_new_lines(MONDAY.as_bytes(), &mut Closed, OnlyLook).unwrap_err();
    let error = error.downcast_ref::<io::Error>().unwrap();
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    drop(seen);
    assert_eq!(run_on(&folder, MONDAY, Remember).lines().count(), 3);
}

/// The disk is full: thousands of lines had come out, and nothing said that they would come out again.
#[cfg(unix)]
#[test]
fn breaking_lines_that_came_out_and_are_not_remembered_are_counted() {
    use std::os::unix::fs::PermissionsExt;
    let folder = TestFolder::new("full");
    let mut seen = Seen::open_or_make(&folder.0).unwrap();
    // No new file may be made: past 200,000 events, one is needed.
    fs::set_permissions(&folder.0, fs::Permissions::from_mode(0o500)).unwrap();
    if fs::write(folder.0.join("another"), "").is_ok() {
        return; // the account `root` writes everywhere
    }
    let lines: String = (0..250_000).map(|number| format!("event {number:06}\n")).collect();
    let mut printed = Vec::new();
    let refusal = seen.pass_new_lines(lines.as_bytes(), &mut printed, Remember).unwrap_err();
    fs::set_permissions(&folder.0, fs::Permissions::from_mode(0o700)).unwrap();
    drop(seen);
    // They go by a megabyte at a time.
    let last = (1_usize << 20).div_ceil("event 000000\n".len());
    let expected = format!(
        "the last {last} lines that came out may not be remembered, and would then come out again: "
    );
    assert!(refusal.to_string().starts_with(&expected), "{refusal}");
    let came_out = String::from_utf8(printed).unwrap().lines().count();
    let known = Seen::open_or_make(&folder.0).unwrap().things.count();
    assert!(known + last >= came_out, "{came_out} came out, {known} are known");
}

/// The lines of the steps that are lost come out a second time, and no other.
#[test]
fn breaking_a_damaged_folder_is_refused_then_goes_back() {
    let folder = TestFolder::new("damaged");
    let line = |number: usize| format!("event {number}\n");
    for number in 0..200 {
        run_on(&folder, &line(number), Remember);
    }
    lose_the_last_steps(&folder.0);
    let error = Seen::open_or_make(&folder.0).err().unwrap();
    assert!(matches!(error, NotOpened::Damaged { .. }), "{error:?}");
    assert!(what_to_do("events", &error).contains("`seen-before --go-back events`"));

    let known = Things::open_before_the_damage(&folder.0, KEPT).unwrap().count();
    let all: String = (0..200).map(line).collect();
    assert_eq!(run_on(&folder, &all, Remember), (known..200).map(line).collect::<String>());
}

/// `seen-before` makes its folder the first time: it does not take a folder that lost its list for a new one.
#[test]
fn breaking_each_file_that_is_damaged_is_told() {
    let folder = TestFolder::new("each-damage");
    run_on(&folder, "one\ntwo\nthree\n", Remember);
    see_each_damage(&folder.0, 3, &["Nothing was changed. Put back"], |copy| {
        let seen = Seen::open_or_make(copy).map_err(|error| what_to_do("events", &error))?;
        Ok(seen.things.count().try_into().unwrap())
    });
}

#[test]
fn neutral_the_same_lines_again_print_nothing_and_add_nothing() {
    let folder = TestFolder::new("neutral");
    run_on(&folder, MONDAY, Remember);
    assert_eq!(run_on(&folder, MONDAY, Remember), "");
    assert_eq!(run_on(&folder, "", Remember), "");
    assert_eq!(Seen::open_or_make(&folder.0).unwrap().things.count(), 3);
}

/// Each line once, those that come twice in the file included, and all of them again the next time.
#[test]
fn neutral_a_look_remembers_nothing() {
    let folder = TestFolder::new("look");
    let first = run_on(&folder, MONDAY, OnlyLook);
    assert_eq!(first.lines().count(), 3);
    assert_eq!(run_on(&folder, MONDAY, Remember), first);
}

#[test]
fn inverse_another_folder_knows_nothing_of_the_first() {
    let (first, second) = (TestFolder::new("first"), TestFolder::new("second"));
    run_on(&first, MONDAY, Remember);
    let line = "evt_1041 order.paid 1999\n";
    assert_eq!(run_on(&second, line, Remember), line);
}

/// Ten times the text of a batch: the memory holds one batch, and not the file.
#[test]
fn derived_a_long_file_is_remembered_piece_by_piece() {
    const BATCH_BYTES: usize = 1 << 20;
    let folder = TestFolder::new("derived");
    let line_count = 10 * BATCH_BYTES / "event 1000000\n".len();
    let lines: String = (0..line_count).map(|n| format!("event {}\n", 1_000_000 + n)).collect();
    assert_eq!(run_on(&folder, &lines, Remember), lines);
    let batches = Seen::open_or_make(&folder.0).unwrap().things.last_step();
    assert!((10..=12).contains(&batches), "{batches}");
}

/// Somebody copied the folder, and tries the numbers of all the meters of the town.
#[test]
fn breaking_a_number_is_not_found_in_a_folder_that_has_a_secret() {
    let (folder, secret) = (TestFolder::new("guessed"), TestFolder::new("guessed.secret"));
    let finds_it = |things: &Things| {
        let mut numbers = (0..100_000).map(|number| format!("meter {number:05}"));
        numbers.any(|number| things.get(&things::key_of(number.as_bytes())).unwrap().is_some())
    };
    let remember = |mut seen: Seen| {
        assert!(seen.once(b"meter 41041", || Ok::<(), NotDone>(())).unwrap());
        assert!(!seen.once(b"meter 41041", || Ok::<(), NotDone>(())).unwrap());
        finds_it(&seen.things)
    };
    let closed = remember(Seen::open_or_make_with_secret(&folder.0, &secret.0).unwrap());
    let open = remember(Seen::open_or_make(&TestFolder::new("without").0).unwrap());
    assert_eq!((closed, open), (false, true));
    fs::remove_file(&secret.0).unwrap();
}

/// With another secret, or with none, every event would come out again as if it were new.
#[test]
fn breaking_a_folder_is_not_opened_without_its_own_secret() {
    let place = TestFolder::new("secrets");
    fs::create_dir_all(&place.0).unwrap();
    let [folder, plain, first, second] =
        ["events", "plain", "first.secret", "second.secret"].map(|name| place.0.join(name));
    let open = |folder: &Path, file: &Path| match Seen::open_or_make_with_secret(folder, file) {
        Ok(seen) => Ok(seen::count_in(&seen.things).unwrap()),
        Err(error) => Err(what_to_do("events", &error)),
    };
    assert_eq!(open(&folder, &first), Ok(0));
    assert_eq!(open(&folder, &first), Ok(0));
    let refused = |reason: &str| Err(format!("events: {reason}"));
    let without = Seen::open_or_make(&folder).map(|_| 0);
    let without = without.map_err(|error| what_to_do("events", &error));
    assert_eq!(without, refused("this folder was made with a secret: give the file of it"));
    let other = place.0.join("other");
    assert_eq!(open(&other, &second), Ok(0));
    let not_its_own = format!("{} has the secret of another folder", second.display());
    assert_eq!(open(&folder, &second), refused(&not_its_own));
    Seen::open_or_make(&plain).unwrap().once(b"one", || Ok::<(), NotDone>(())).unwrap();
    let begun = "this folder was begun without a secret: give a new one";
    assert_eq!(open(&plain, &first), refused(begun));

    // The file is lost, and no new one takes its place: it would open nothing.
    fs::remove_file(&first).unwrap();
    assert!(open(&folder, &first).unwrap_err().contains("first.secret: "));
    assert!(!first.exists());
    fs::write(&first, "half of it").unwrap();
    let cut = "this is no secret, which has 64 letters and digits. Put your copy of it back";
    assert_eq!(open(&folder, &first), refused(&format!("{}: {cut}", first.display())));
}

#[test]
fn neutral_a_secret_changes_nothing_of_what_comes_out() {
    let (folder, secret) =
        (TestFolder::new("closed-lines"), TestFolder::new("closed-lines.secret"));
    let pass = |lines: &str| {
        let mut printed = Vec::new();
        let mut seen = Seen::open_or_make_with_secret(&folder.0, &secret.0).unwrap();
        seen.pass_new_lines(lines.as_bytes(), &mut printed, Remember).unwrap();
        String::from_utf8(printed).unwrap()
    };
    let plain = TestFolder::new("open-lines");
    for day in [MONDAY, TUESDAY, MONDAY] {
        assert_eq!(pass(day), run_on(&plain, day, Remember));
    }
    fs::remove_file(&secret.0).unwrap();
}

#[cfg(unix)]
#[test]
fn derived_the_secret_is_for_its_owner_alone() {
    use std::os::unix::fs::PermissionsExt;
    let (folder, secret) = (TestFolder::new("rights"), TestFolder::new("rights.secret"));
    Seen::open_or_make_with_secret(&folder.0, &secret.0).unwrap();
    assert_eq!(fs::metadata(&secret.0).unwrap().permissions().mode() & 0o777, 0o600);
    fs::remove_file(&secret.0).unwrap();
}
