use std::fs;
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpListener};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use bitcoin2050_private_line::{KnownPeer, Person};

use super::*;
use crate::transfer::{PATIENCE, at_work};

#[cfg(unix)]
#[path = "../../zstd/shared/starting.rs"]
mod starting;

/// Ben has an inbox; Ana and Carl are his friends. The folder goes away at the end.
struct Homes(PathBuf);

impl Homes {
    fn new(test: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("send-file-{}-{test}", std::process::id()));
        fs::create_dir_all(folder.join("friends")).unwrap();
        for name in ["ben", "friends/ana", "friends/carl"] {
            new_key_files(folder.join(name)).unwrap();
        }
        Self(folder)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        fs::write(self.0.join(name), bytes).unwrap();
        self.0.join(name)
    }

    fn inbox(&self, name: &str) -> PathBuf {
        self.0.join("inbox").join(name)
    }

    /// Takes the files of `count` calls, one after the other.
    fn receive(&self, count: usize) -> (SocketAddr, JoinHandle<Vec<Result<Received, String>>>) {
        let (sender, outcomes) = std::sync::mpsc::channel();
        let inbox = self.0.join("inbox");
        let address = self.answer(move |mut friend| {
            let received = receive(&mut friend, &inbox).map_err(|error| error.to_string());
            let _ = friend.hang_up(); // they may have left
            let _ = sender.send(received); // the test may be over
        });
        (address, thread::spawn(move || outcomes.iter().take(count).collect()))
    }

    /// Somebody who has the key of Ben, and does with each caller what the test wants.
    fn answer(&self, act: impl Fn(KnownPeer) + Send + Sync + 'static) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let friends = PeopleInFolder::new(self.0.join("friends")).unwrap();
        let door =
            Door::new(PURPOSE, OwnKey::from_file(self.0.join("ben.secret")).unwrap(), friends)
                .unwrap();
        thread::spawn(move || {
            serve(&listener, &Arc::new(door), move |_, friend| act(friend.unwrap()))
        });
        address
    }

    fn call(&self, address: SocketAddr, name: &str) -> KnownPeer {
        let caller = Caller::new(
            PURPOSE,
            OwnKey::from_file(self.0.join(format!("friends/{name}.secret"))).unwrap(),
        );
        let ben: Person = read_person(self.0.join("ben.public")).unwrap();
        caller.call(&address.to_string(), &ben).unwrap()
    }

    fn send(&self, address: SocketAddr, name: &str, file: &Path) -> Result<String, String> {
        send(self.call(address, name), file).map_err(|error| error.to_string())
    }
}

impl Drop for Homes {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn pattern(bytes: usize) -> Vec<u8> {
    (0..=250).cycle().take(bytes).collect()
}

fn offer(size: u64, name: &str) -> Vec<u8> {
    [&size.to_le_bytes(), name.as_bytes()].concat()
}

#[test]
fn passing_files_of_every_size_arrive_whole() {
    let homes = Homes::new("passing");
    let sizes = [0, 1, 64 * 1024, 3_000_005];
    let (address, received) = homes.receive(sizes.len());
    for size in sizes {
        let name = format!("{size} bytes.bin");
        let file = homes.file(&name, &pattern(size));
        assert_eq!(homes.send(address, "ana", &file), Ok(name));
    }
    let paths = received.join().unwrap();
    for (size, path) in sizes.into_iter().zip(paths) {
        let expected = homes.inbox(&format!("ana/{size} bytes.bin"));
        assert_eq!(path, Ok(Received::Now(expected.clone())));
        assert!(fs::read(expected).unwrap() == pattern(size));
    }
    assert_eq!(fs::read_dir(homes.inbox("ana")).unwrap().count(), sizes.len());
}

/// Each has a folder of their own, and nobody waits for the other.
#[test]
fn passing_two_friends_send_the_same_name_at_the_same_time() {
    let homes = Homes::new("two");
    let (address, received) = homes.receive(2);
    let mut slow = homes.call(address, "carl");
    slow.say("file", &offer(3, "a.bin")).unwrap();
    slow.hear("have").unwrap();
    let file = homes.file("a.bin", &pattern(2_000_000));
    assert_eq!(homes.send(address, "ana", &file), Ok("a.bin".to_owned()));
    slow.say("from", &0_u64.to_le_bytes()).unwrap();
    slow.say("piece", b"abc").unwrap();
    slow.say("end", &bitcoin2050_primitives::Sha256::digest(b"abc")).unwrap();
    slow.hear("arrived").unwrap();
    slow.hear("kept").unwrap();
    drop(slow);
    assert!(received.join().unwrap().iter().all(Result::is_ok));
    assert!(fs::read(homes.inbox("ana/a.bin")).unwrap() == pattern(2_000_000));
    assert_eq!(fs::read(homes.inbox("carl/a.bin")).unwrap(), b"abc");
}

#[test]
fn breaking_a_name_that_leaves_the_folder_is_refused() {
    let homes = Homes::new("name");
    let elsewhere = "/, \\ and : lead to another place";
    let changes = "it ends the line, or turns its letters around";
    let long = "a".repeat(201);
    let names = [
        ("../escaped", "it starts with a point, and would be hidden"),
        ("a/../b", elsewhere),
        ("a\\b", elsewhere),
        ("c:d", elsewhere),
        ("", "it is empty"),
        (".hidden", "it starts with a point, and would be hidden"),
        ("a\nb", changes),
        ("invoice\u{202e}fdp.exe", changes),
        ("a\u{2029}b", changes),
        ("x.unfinished", "a file that is on its way ends so"),
        (&long, "it is longer than 200 bytes"),
    ];
    let (address, received) = homes.receive(names.len());
    for (name, fault) in names {
        let mut ana = homes.call(address, "ana");
        ana.say("file", &offer(1, name)).unwrap();
        let refusal = ana.hear("have").unwrap_err().to_string();
        let words = format!("{name:?} is not a name for a file: {fault}");
        assert_eq!(refusal, format!("the other end says no: {words}"));
        assert!(!refusal.contains(['\n', '\u{202e}', '\u{2029}']));
    }
    received.join().unwrap();
    assert!(!homes.0.join("inbox").exists());
}

/// The same names, on the side that sends: whoever gives one learns it with what to do, and nobody is called.
#[test]
fn inverse_a_name_that_they_would_refuse_is_not_offered() {
    let homes = Homes::new("offer");
    let named = |name: &str| homes.0.join(name).to_string_lossy().into_owned();
    let (own_key, ben) = (named("friends/ana.secret"), named("ben.public"));
    // Windows has no file with a `:` in its name, nor a backslash.
    let long = "é".repeat(101);
    let names: &[(&str, &str)] = &[
        (".profile", "it starts with a point, and would be hidden"),
        ("photo\u{202e}gpj.exe", "it ends the line, or turns its letters around"),
        (&long, "it is longer than 200 bytes"),
        ("10:22.tar", "/, \\ and : lead to another place"),
        ("a\\b", "/, \\ and : lead to another place"),
    ];
    for (name, fault) in &names[..if cfg!(windows) { 3 } else { 5 }] {
        let file = homes.file(name, b"mine").to_string_lossy().into_owned();
        let refusal = run(&["send", "127.0.0.1:1", &own_key, &ben, &file]).unwrap_err();
        let reason = format!("{name:?} is not a name for a file: {fault}: give it another one");
        assert_eq!(refusal.to_string(), format!("{file}: {reason}"));
    }
}

/// The longest name that is taken has its place on the disk while the file comes, and when it is there twice.
#[test]
fn neutral_the_longest_name_arrives() {
    let homes = Homes::new("longest");
    let (address, received) = homes.receive(1);
    let name = format!("{}.pdf", "é".repeat(98));
    assert_eq!(name.len(), 200);
    assert_eq!(homes.send(address, "ana", &homes.file(&name, b"mine")), Ok(name.clone()));
    let path = homes.inbox("ana").join(name);
    assert_eq!(received.join().unwrap(), [Ok(Received::Now(path))]);
}

/// The line fell once the file was whole, and before Ana heard it. She sends it again, as she was told to: it is there, and she hears it.
#[test]
fn neutral_a_file_sent_again_because_the_answer_was_lost_is_there() {
    let homes = Homes::new("answer-lost");
    let bytes = pattern(100_000);
    let file = homes.file("pay.bin", &bytes);
    let (address, received) = homes.receive(4);
    let mut ana = homes.call(address, "ana");
    ana.say("file", &offer(100_000, "pay.bin")).unwrap();
    ana.hear("have").unwrap();
    ana.say("from", &0_u64.to_le_bytes()).unwrap();
    ana.say("piece", &bytes).unwrap();
    ana.hear("arrived").unwrap();
    ana.say("end", &bitcoin2050_primitives::Sha256::digest(&bytes)).unwrap();
    drop(ana);
    let path = homes.inbox("ana/pay.bin");
    let started = Instant::now();
    while !path.exists() {
        assert!(started.elapsed() < Duration::from_secs(20));
    }

    assert_eq!(homes.send(address, "ana", &file), Ok("pay.bin".to_owned()));
    // Another file of the same name, and of the same size, stays outside.
    let mut another = bytes.clone();
    another[50_000] ^= 1;
    for other in [another, pattern(99_999)] {
        let refusal = homes.send(address, "ana", &homes.file("pay.bin", &other)).unwrap_err();
        let words = "pay.bin is there already, and it is another file";
        assert_eq!(refusal, format!("the other end says no: {words}"));
    }
    assert!(fs::read(&path).unwrap() == bytes);
    assert_eq!(fs::read_dir(homes.inbox("ana")).unwrap().count(), 1);
    assert_eq!(received.join().unwrap()[1], Ok(Received::Before(path)));
}

/// Ben has said that he has it, and his computer goes off before the goodbye: nothing was lost.
#[test]
fn neutral_a_line_that_falls_during_the_goodbye_takes_nothing_away() {
    let homes = Homes::new("goodbye");
    let address = homes.answer(|mut ana| {
        ana.hear("file").unwrap();
        let nothing = bitcoin2050_primitives::Sha256::digest(b"");
        ana.say("have", &[&0_u64.to_le_bytes()[..], &nothing].concat()).unwrap();
        for word in ["from", "piece"] {
            ana.hear(word).unwrap();
        }
        ana.say("arrived", &4_u64.to_le_bytes()).unwrap();
        ana.hear("end").unwrap();
        ana.say("kept", b"plan\x1b[2J\xe2\x80\xaetxt").unwrap();
        // Dropped here, without a goodbye.
    });
    let sent = homes.send(address, "ana", &homes.file("plan.txt", b"plan"));
    assert_eq!(sent, Ok("plan [2J txt".to_owned()));
}

/// The radio of Ben falls at the worst moment, when he has a long work to do. Nobody waits for him longer than for a word.
#[test]
fn breaking_a_line_that_dies_is_noticed_at_every_step() {
    let homes = Homes::new("dead-line");
    let (sender, silent) = std::sync::mpsc::channel();
    let step = std::sync::atomic::AtomicUsize::new(0);
    let address = homes.answer(move |mut ana| {
        ana.hear("file").unwrap();
        if step.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 1 {
            let nothing = bitcoin2050_primitives::Sha256::digest(b"");
            ana.say("have", &[&0_u64.to_le_bytes()[..], &nothing].concat()).unwrap();
            for word in ["from", "piece"] {
                ana.hear(word).unwrap();
            }
            ana.say("arrived", &4_u64.to_le_bytes()).unwrap();
            ana.hear("end").unwrap();
        }
        sender.send(ana).unwrap(); // the line stays open, and says nothing
    });
    let file = homes.file("plan.txt", b"plan");
    for _step in ["the offer", "the end"] {
        let started = Instant::now();
        let sent = homes.send(address, "ana", &file);
        assert_eq!(sent, Err("the other end says nothing any more".to_owned()));
        assert!(started.elapsed() < 3 * PATIENCE);
    }
    drop(silent);
}

/// He reads the first half of 90 GB again: he says that he is at work, and she waits for him as long as it takes.
#[test]
fn derived_a_long_work_is_no_silence() {
    let homes = Homes::new("long-work");
    let address = homes.answer(|mut ana| {
        ana.hear("file").unwrap();
        let work = PATIENCE + Duration::from_secs(2);
        let nothing = at_work(&mut ana, || {
            thread::sleep(work);
            bitcoin2050_primitives::Sha256::digest(b"")
        });
        ana.say("have", &[&0_u64.to_le_bytes()[..], &nothing.unwrap()].concat()).unwrap();
        ana.hear("from").unwrap();
        ana.decline("that was enough").unwrap();
        ana.hang_up().unwrap();
    });
    let started = Instant::now();
    let sent = homes.send(address, "ana", &homes.file("film.bin", b""));
    assert_eq!(sent, Err("the other end says no: that was enough".to_owned()));
    assert!(started.elapsed() > PATIENCE);
}

/// Payslips: the other accounts of the computer of Ben do not read them, while they come or after.
#[cfg(unix)]
#[test]
fn derived_what_arrives_is_for_the_account_of_ben_alone() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: PathBuf| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let homes = Homes::new("mode");
    let (address, _received) = homes.receive(3);
    homes.send(address, "ana", &homes.file("pay.txt", b"salaries")).unwrap();
    assert_eq!(
        ["", "ana", "ana/pay.txt"].map(|name| mode(homes.inbox(name))),
        [0o700, 0o700, 0o600]
    );

    let mut cut = homes.call(address, "ana");
    cut.say("file", &offer(9, "next.txt")).unwrap();
    cut.hear("have").unwrap();
    assert_eq!(mode(homes.inbox("ana/next.txt.unfinished")), 0o600);
    // A folder that Ben has made keeps the rights that he gave it, and the file has its own.
    fs::create_dir(homes.inbox("carl")).unwrap();
    fs::set_permissions(homes.inbox("carl"), fs::Permissions::from_mode(0o750)).unwrap();
    fs::write(homes.inbox("carl/pay.txt.unfinished"), "sal").unwrap(); // begun by an older version
    homes.send(address, "carl", &homes.file("pay.txt", b"salaries")).unwrap();
    assert_eq!(["carl", "carl/pay.txt"].map(|name| mode(homes.inbox(name))), [0o750, 0o600]);
}

/// Two calls of the same person, for the same name: the second is told to wait.
#[test]
fn breaking_the_same_file_twice_at_once_does_not_mix_them() {
    let homes = Homes::new("twice");
    let (address, _received) = homes.receive(2);
    let mut first = homes.call(address, "ana");
    first.say("file", &offer(8, "a.bin")).unwrap();
    first.hear("have").unwrap();
    let refusal = homes.send(address, "ana", &homes.file("a.bin", b"another!")).unwrap_err();
    let advice = "another call is still sending a.bin: try again in a minute";
    assert_eq!(refusal, format!("the other end says no: {advice}"));
}

/// A watchdog sends the file again while the first call still runs. When that one ends, the second heard "No such file or directory".
#[test]
fn passing_the_same_file_sent_twice_at_once_is_there_for_both() {
    let homes = Homes::new("both");
    let (address, received) = homes.receive(2);
    let file = homes.file("race.csv", b"3 buses");
    let mut first = homes.call(address, "ana");
    first.say("file", &offer(7, "race.csv")).unwrap();
    first.hear("have").unwrap();
    let kept = thread::scope(|scope| {
        let second = scope.spawn(|| homes.send(address, "ana", &file));
        thread::sleep(Duration::from_millis(300)); // it waits for the first one now
        first.say("from", &0_u64.to_le_bytes()).unwrap();
        first.say("piece", b"3 buses").unwrap();
        first.say("end", &bitcoin2050_primitives::Sha256::digest(b"3 buses")).unwrap();
        first.hear("arrived").unwrap();
        first.hear("kept").unwrap();
        second.join().unwrap()
    });
    assert_eq!(kept, Ok("race.csv".to_owned()));
    let path = homes.inbox("ana/race.csv");
    let outcomes = received.join().unwrap();
    for outcome in [Received::Now(path.clone()), Received::Before(path.clone())] {
        assert!(outcomes.contains(&Ok(outcome)), "{outcomes:?}");
    }
    assert_eq!(fs::read(path).unwrap(), b"3 buses");
    assert_eq!(fs::read_dir(homes.inbox("ana")).unwrap().count(), 1);
}

/// Between the moment when we open it and the one when it is ours, the call that had it may have given it its own name.
#[test]
fn derived_who_holds_the_unfinished_file_finds_it_under_this_name() {
    let homes = Homes::new("holder");
    let half = homes.0.join("race.csv.unfinished");
    let hold_and_end = || match transfer::open_for_us_alone(&half, "race.csv") {
        Ok(_held) => fs::remove_file(&half).map_err(|error| error.to_string()),
        // On a busy computer, the three others may have it by turns for as long as we try.
        Err(error) if error.to_string().starts_with("another call is still sending") => Ok(()),
        Err(error) => Err(error.to_string()),
    };
    let outcomes: Vec<_> = thread::scope(|scope| {
        let calls: Vec<_> =
            (0..4).map(|_| scope.spawn(|| (0..500).try_for_each(|_| hold_and_end()))).collect();
        calls.into_iter().map(|call| call.join().unwrap()).collect()
    });
    assert_eq!(outcomes, vec![Ok(()); 4]);
}

/// What stays refused is told, and is not taken for a file that goes away.
#[test]
fn breaking_a_folder_in_the_place_of_the_unfinished_file_is_told() {
    let homes = Homes::new("folder-in-its-place");
    let half = homes.0.join("race.csv.unfinished");
    fs::create_dir(&half).unwrap();
    let refused = transfer::open_for_us_alone(&half, "race.csv").unwrap_err();
    let kind = refused.downcast::<std::io::Error>().unwrap().kind();
    // Each system has its word for it.
    assert!(matches!(kind, ErrorKind::PermissionDenied | ErrorKind::IsADirectory), "{kind:?}");
}

#[test]
fn breaking_a_file_that_is_not_the_one_offered_is_not_kept() {
    let homes = Homes::new("hash");
    let (address, received) = homes.receive(2);
    for piece in [&b"abc"[..], b"abcd"] {
        let mut ana = homes.call(address, "ana");
        ana.say("file", &offer(3, "a.bin")).unwrap();
        ana.hear("have").unwrap();
        ana.say("from", &0_u64.to_le_bytes()).unwrap();
        ana.say("piece", piece).unwrap();
        ana.say("end", &[7; 32]).unwrap();
        while ana.hear("arrived").is_ok() {}
    }
    let refusals = received.join().unwrap().into_iter().map(Result::unwrap_err);
    let expected =
        ["what came is not the file: send it again", "this is not the file that was offered"];
    assert_eq!(refusals.collect::<Vec<_>>(), expected);
    assert!(!homes.inbox("ana/a.bin").exists());
}

/// The disk of Ben is full: both are told, with the name of the file. The program that plays this may write 50 KB in a file, and no more.
#[cfg(unix)]
#[test]
fn breaking_a_full_disk_names_the_file_that_had_no_room() {
    const ALONE: &str = "SEND_FILE_WITH_LITTLE_ROOM";
    if std::env::var_os(ALONE).is_none() {
        let words = "trap '' XFSZ; ulimit -f 100; exec \"$0\" --exact \"$1\"";
        let name = "tests::breaking_a_full_disk_names_the_file_that_had_no_room";
        let mut shell = std::process::Command::new("sh");
        shell.args(["-c", words]).arg(std::env::current_exe().unwrap()).arg(name);
        let played = shell.env(ALONE, "yes").output().unwrap();
        let said = String::from_utf8_lossy(&played.stdout);
        assert!(played.status.success() && said.contains("1 passed"), "{said}");
        return;
    }
    let homes = Homes::new("full-disk");
    let (address, receiver) = homes.receive(1);
    let mut ana = homes.call(address, "ana");
    ana.say("file", &offer(200_000, "plan.txt")).unwrap();
    ana.hear("have").unwrap();
    ana.say("from", &0_u64.to_le_bytes()).unwrap();
    ana.say("piece", &pattern(200_000)).unwrap();
    ana.say("end", &[0; 32]).unwrap();
    let told = loop {
        if let Err(error) = ana.hear("arrived") {
            break error.to_string();
        }
    };
    drop(ana); // or Ben waits for her goodbye
    let written = receiver.join().unwrap().remove(0).unwrap_err();
    assert!(written.starts_with("plan.txt: "), "{written}");
    assert!(told.contains(&written), "{told}");
    // The half that came would keep the disk full for ever.
    assert_eq!(fs::read_dir(homes.inbox("ana")).unwrap().count(), 0);
}

#[test]
fn neutral_a_file_that_is_there_already_is_kept() {
    let homes = Homes::new("neutral");
    fs::create_dir_all(homes.inbox("ana")).unwrap();
    fs::write(homes.inbox("ana/plan.txt"), b"the old plan").unwrap();
    let (address, _received) = homes.receive(2);
    let refusal = homes.send(address, "ana", &homes.file("plan.txt", b"the new plan"));
    let words = "plan.txt is there already, and it is another file";
    assert_eq!(refusal, Err(format!("the other end says no: {words}")));
    assert_eq!(fs::read(homes.inbox("ana/plan.txt")).unwrap(), b"the old plan");
    assert_eq!(fs::read_dir(homes.inbox("ana")).unwrap().count(), 1);
}

/// Ben saves his own notes under that name while the file is on its way.
#[test]
fn neutral_a_file_that_appears_meanwhile_is_kept_too() {
    let homes = Homes::new("meanwhile");
    let (address, received) = homes.receive(1);
    let mut ana = homes.call(address, "ana");
    ana.say("file", &offer(3, "plan.txt")).unwrap();
    ana.hear("have").unwrap();
    for (name, text) in [("plan.txt", "notes of ben"), ("plan-2.txt", "more notes")] {
        fs::write(homes.inbox("ana").join(name), text).unwrap();
    }
    ana.say("from", &0_u64.to_le_bytes()).unwrap();
    ana.say("piece", b"abc").unwrap();
    ana.say("end", &bitcoin2050_primitives::Sha256::digest(b"abc")).unwrap();
    ana.hear("arrived").unwrap();
    assert_eq!(ana.hear("kept").unwrap(), b"plan-3.txt");
    drop(ana);
    received.join().unwrap();
    assert_eq!(fs::read(homes.inbox("ana/plan.txt")).unwrap(), b"notes of ben");
    assert_eq!(fs::read(homes.inbox("ana/plan-2.txt")).unwrap(), b"more notes");
    assert_eq!(fs::read(homes.inbox("ana/plan-3.txt")).unwrap(), b"abc");
}

/// Whoever may write in the inbox leads what comes over a file of Ben: by a link, or by a second name of this file.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_inbox_is_not_followed() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let homes = Homes::new("link");
    fs::create_dir_all(homes.inbox("ana")).unwrap();
    let thesis = homes.file("thesis", b"years of work");
    symlink(&thesis, homes.inbox("ana/one.txt.unfinished")).unwrap();
    fs::hard_link(&thesis, homes.inbox("ana/two.txt.unfinished")).unwrap();
    symlink(homes.0.join("nowhere"), homes.inbox("ana/three.txt.unfinished")).unwrap();
    for name in ["one.txt", "two.txt", "three.txt"] {
        let (address, received) = homes.receive(1);
        let sent = homes.send(address, "ana", &homes.file(name, b"the plan"));
        assert_eq!(sent, Ok(name.to_owned()));
        received.join().unwrap();
        assert_eq!(fs::read(homes.inbox("ana").join(name)).unwrap(), b"the plan");
    }
    assert_eq!(fs::read(&thesis).unwrap(), b"years of work");
    assert_eq!(fs::metadata(&thesis).unwrap().permissions().mode() & 0o044, 0o044);
    assert!(!homes.0.join("nowhere").exists());
}

/// A file that nobody may write in, not even Ben: the second name goes away all the same.
#[cfg(unix)]
#[test]
fn breaking_a_second_name_of_a_closed_file_keeps_nothing_out() {
    use std::os::unix::fs::PermissionsExt;
    let homes = Homes::new("closed");
    let (thesis, half) = (homes.file("thesis", b"years of work"), homes.0.join("a.txt.unfinished"));
    fs::set_permissions(&thesis, PermissionsExt::from_mode(0o400)).unwrap();
    fs::hard_link(&thesis, &half).unwrap();
    let file = transfer::open_for_us_alone(&half, "a.txt").unwrap();
    assert_eq!(file.metadata().unwrap().len(), 0);
    assert_eq!(fs::read(&thesis).unwrap(), b"years of work");
}

/// For an instant, a file that came whole has two names: its own, and the one that it had on its way. The next call took the second one away at this moment,
/// and both heard "No such file or directory".
#[test]
fn breaking_a_file_that_is_given_its_name_is_left_to_its_call() {
    let homes = Homes::new("two-names");
    let half = homes.0.join("race.csv.unfinished");
    let first = transfer::open_for_us_alone(&half, "race.csv").unwrap();
    fs::hard_link(&half, homes.0.join("race.csv")).unwrap();
    thread::scope(|scope| {
        let second = scope.spawn(|| transfer::open_for_us_alone(&half, "race.csv").unwrap());
        thread::sleep(Duration::from_millis(200));
        fs::remove_file(&half).unwrap(); // the first call ends: this name is still there
        drop(first);
        assert_eq!(second.join().unwrap().metadata().unwrap().len(), 0);
    });
    assert!(half.exists());
}

/// The same without a link, which Windows lets nobody make but an administrator: a second name asks for nothing there.
#[test]
fn breaking_a_second_name_in_the_inbox_is_not_written_in() {
    let homes = Homes::new("second-name");
    fs::create_dir_all(homes.inbox("ana")).unwrap();
    let thesis = homes.file("thesis", b"years of work");
    fs::hard_link(&thesis, homes.inbox("ana/two.txt.unfinished")).unwrap();
    let (address, received) = homes.receive(1);
    let sent = homes.send(address, "ana", &homes.file("two.txt", b"the plan"));
    assert_eq!(sent, Ok("two.txt".to_owned()));
    received.join().unwrap();
    assert_eq!(fs::read(homes.inbox("ana/two.txt")).unwrap(), b"the plan");
    assert_eq!(fs::read(&thesis).unwrap(), b"years of work");
}

/// The line is cut in the middle, and the second call sends the rest alone; unless the file is another one by then.
#[test]
fn inverse_a_file_that_was_cut_goes_on_from_there() {
    for same_file in [true, false] {
        let homes = Homes::new(if same_file { "cut" } else { "cut-other" });
        let (address, received) = homes.receive(2);
        let bytes = pattern(500_000);
        let mut ana = homes.call(address, "ana");
        ana.say("file", &offer(500_000, "film.bin")).unwrap();
        ana.hear("have").unwrap();
        ana.say("from", &0_u64.to_le_bytes()).unwrap();
        ana.say("piece", &bytes[..300_000]).unwrap();
        ana.hear("arrived").unwrap();
        drop(ana);
        let unfinished = homes.inbox("ana/film.bin.unfinished");
        let started = Instant::now();
        while fs::metadata(&unfinished).unwrap().len() < 300_000 {
            assert!(started.elapsed() < Duration::from_secs(20));
        }
        assert!(!homes.inbox("ana/film.bin").exists());

        let mut again = bytes.clone();
        again[0] ^= u8::from(!same_file);
        // The door may still be busy with the call that was cut.
        let mut call = homes.call(address, "ana");
        call.say("file", &offer(500_000, "film.bin")).unwrap();
        let have = call.hear("have").unwrap();
        assert_eq!(have[..8], 300_000_u64.to_le_bytes());
        drop(call);
        let (address, last) = homes.receive(1);
        assert_eq!(
            homes.send(address, "ana", &homes.file("film.bin", &again)),
            Ok("film.bin".into())
        );
        assert!(fs::read(homes.inbox("ana/film.bin")).unwrap() == again);
        assert!(!unfinished.exists());
        last.join().unwrap();
        received.join().unwrap();
    }
}

/// A log grows while it is sent, or somebody saves another version of it: what arrived is not the file. Ana is told, nothing has its name in the
/// inbox, and once nobody writes any more, she sends it again and the whole of it is there.
#[test]
fn breaking_a_file_that_changes_while_it_is_sent_is_not_said_to_have_arrived() {
    let changes: [fn(&mut Vec<u8>); 3] = [
        |calls| calls.extend_from_slice(b"one more call\n"),
        |calls| calls[0] ^= 1,
        |calls| calls.truncate(1_000),
    ];
    for (number, change) in changes.into_iter().enumerate() {
        let homes = Homes::new(&format!("changes-{number}"));
        let mut calls = pattern(100_000);
        let file = homes.file("calls.log", &calls);
        change(&mut calls);
        let (log, written, inbox) = (file.clone(), calls.clone(), homes.0.join("inbox"));
        let (sender, outcome) = std::sync::mpsc::channel();
        let address = homes.answer(move |mut ana| {
            // Ana has offered it, and sends nothing before she is answered.
            let offered = ana.hear("file").unwrap();
            thread::sleep(Duration::from_millis(20)); // a disk may date a file to the hundredth of a second
            fs::write(&log, &written).unwrap();
            let folder = inbox.join("ana");
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("calls.log.unfinished"), "").unwrap();
            ana.say("have", &[&[0; 8][..], &bitcoin2050_primitives::Sha256::digest(b"")].concat())
                .unwrap();
            ana.hear("from").unwrap();
            let size = u64::from_le_bytes(offered[..8].try_into().unwrap());
            let mut arrived = 0;
            let last = loop {
                match ana.hear_any() {
                    Ok((word, piece)) if word == "piece" => {
                        arrived += piece.len() as u64;
                        ana.say("arrived", &arrived.to_le_bytes()).unwrap();
                    }
                    last => break last,
                }
            };
            sender.send((arrived <= size, last.map(|(word, _)| word))).unwrap();
        });
        let told = homes.send(address, "ana", &file).unwrap_err();
        assert!(told.starts_with("it changed while it was sent: "), "{told}");
        // The word that gives it its name was not said.
        assert!(matches!(outcome.recv().unwrap(), (true, Err(_))), "{number}");

        let (address, received) = homes.receive(1);
        assert_eq!(homes.send(address, "ana", &file), Ok("calls.log".to_owned()));
        received.join().unwrap().remove(0).unwrap();
        assert!(fs::read(homes.inbox("ana/calls.log")).unwrap() == calls);
    }
}

/// A line of 200 KB a second: more than a second passes between a piece and the word that it came.
#[test]
fn derived_a_slow_line_is_slow_and_nothing_else() {
    let homes = Homes::new("slow");
    let (address, received) = homes.receive(1);
    let line = TcpListener::bind("127.0.0.1:0").unwrap();
    let on_the_way = line.local_addr().unwrap();
    thread::spawn(move || {
        let (caller, _) = line.accept().unwrap();
        let target = std::net::TcpStream::connect(address).unwrap();
        let (mut back, mut answers) = (caller.try_clone().unwrap(), target.try_clone().unwrap());
        thread::spawn(move || std::io::copy(&mut answers, &mut back));
        let (mut caller, mut target, mut piece) = (caller, target, [0; 10_000]);
        while let Ok(count @ 1..) = std::io::Read::read(&mut caller, &mut piece) {
            thread::sleep(Duration::from_millis(count as u64 / 200));
            std::io::Write::write_all(&mut target, &piece[..count]).unwrap();
        }
    });
    let file = homes.file("slow.bin", &pattern(400_000));
    let started = Instant::now();
    assert_eq!(homes.send(on_the_way, "ana", &file), Ok("slow.bin".to_owned()));
    assert!(started.elapsed() > Duration::from_secs(1));
    received.join().unwrap().remove(0).unwrap();
}

#[test]
fn derived_what_is_no_file_is_refused_before_anything_leaves() {
    let homes = Homes::new("folder");
    let (address, _received) = homes.receive(1);
    let refusal = homes.send(address, "ana", &homes.0).unwrap_err();
    assert_eq!(refusal, "this is not a file: put a folder in an archive first");
    assert!(run(&["send"]).is_err());
}

/// `send-file send … <(tar c folder)` gives a pipe: to open one waits until somebody writes in it, for ever.
#[cfg(unix)]
#[test]
fn breaking_a_pipe_is_refused_at_once_and_nobody_is_called() {
    let homes = Homes::new("pipe");
    let pipe = homes.0.join("pipe");
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    let named = |name: &str| homes.0.join(name).to_string_lossy().into_owned();
    let (own_key, ben, file) = (named("friends/ana.secret"), named("ben.public"), named("pipe"));
    let (sender, outcome) = std::sync::mpsc::channel();
    thread::spawn(move || {
        // Nobody listens there: a call would have another outcome.
        let ended = run(&["send", "127.0.0.1:1", &own_key, &ben, &file]);
        sender.send(ended.unwrap_err().to_string()).unwrap();
    });
    let refusal = outcome.recv_timeout(Duration::from_secs(5)).unwrap();
    let reason = "this is no file on a disk: write what comes out of it in a file first";
    assert_eq!(refusal, format!("{}: {reason}", pipe.display()));
}

/// The other end takes everything, and says nothing of it: there is never more on the way than what a slow line carries in time.
#[test]
fn derived_no_more_than_a_little_is_on_its_way() {
    let homes = Homes::new("window");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let own_key = homes.0.join("ben.secret");
    let door = Door::new(
        PURPOSE,
        OwnKey::from_file(&own_key).unwrap(),
        PeopleInFolder::new(homes.0.join("friends")).unwrap(),
    )
    .unwrap();
    let (sender, came) = std::sync::mpsc::channel();
    let ben = thread::spawn(move || {
        serve(&listener, &Arc::new(door), move |_, friend| {
            let mut ana = friend.unwrap();
            ana.hear("file").unwrap();
            let nothing = bitcoin2050_primitives::Sha256::digest(b"");
            ana.say("have", &[&0_u64.to_le_bytes()[..], &nothing].concat()).unwrap();
            ana.hear("from").unwrap();
            let mut bytes = 0;
            while let Some((_, piece)) = ana.hear_within(Duration::from_secs(1)).unwrap() {
                bytes += piece.len();
            }
            sender.send(bytes).unwrap();
        })
    });
    let file = homes.file("large.bin", &pattern(5_000_000));
    assert!(homes.send(address, "ana", &file).is_err());
    let bytes = came.recv_timeout(Duration::from_secs(20)).unwrap();
    assert_eq!(bytes, 3 * 64 * 1024);
    drop(ben);
}

#[test]
fn derived_what_is_on_its_way_follows_the_line() {
    let piece = 64 * 1024;
    let mut window = transfer::Window::from(0);
    let mut end = 0;
    let mut one_more = |window: &mut transfer::Window, seconds: u64| {
        end += piece;
        window.has_left_at(end, Instant::now().checked_sub(Duration::from_secs(seconds)).unwrap());
        window.has_arrived(end);
        window.bytes / piece
    };
    assert_eq!([0; 4].map(|seconds| one_more(&mut window, seconds)), [3, 4, 5, 6]);
    assert_eq!((0..100).map(|_| one_more(&mut window, 0)).last(), Some(32));
    assert_eq!([2; 6].map(|seconds| one_more(&mut window, seconds)), [16, 8, 4, 2, 2, 2]);
}

/// The line falls, and they call again at once. A program that starts meanwhile has a copy of our lock for an instant: they were told that another call was
/// still sending.
#[cfg(unix)]
#[test]
fn neutral_a_file_that_was_cut_goes_on_while_programs_start() {
    let half = std::env::temp_dir().join(format!("send-file-{}-half", std::process::id()));
    let refusals: Vec<String> = starting::while_programs_start(|| {
        let opened = (0..2_000).map(|_| transfer::open_for_us_alone(&half, "film.mp4"));
        opened.filter_map(|file| Some(file.err()?.to_string())).collect()
    });
    fs::remove_file(&half).unwrap();
    assert_eq!(refusals, Vec::<String>::new());
}
