use std::fs;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use super::test_folder::TestFolder;
use super::*;

const SNAPSHOT: &[u8] = include_bytes!("../../sample/utxo.dat");

fn answer() -> NodeAnswer {
    NodeAnswer::from_json(include_str!("../../sample/utxo.json")).unwrap()
}

fn received(folder: &TestFolder, file: impl Read) -> Result<Kept, String> {
    receive(file, Some(&answer()), &folder.0).map_err(|error| error.to_string())
}

/// All of them but the lock, which is empty.
fn files_in(folder: &TestFolder) -> usize {
    let lock = folder.0.join(receive::LOCK);
    assert_eq!(fs::metadata(lock).map_or(0, |lock| lock.len()), 0);
    let files = fs::read_dir(&folder.0).unwrap();
    files.filter(|file| file.as_ref().unwrap().file_name() != receive::LOCK).count()
}

/// Gives a few bytes at a time, as a slow line does.
struct Slow(&'static [u8]);

impl Read for Slow {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let most = buffer.len().min(7);
        self.0.read(&mut buffer[..most])
    }
}

#[test]
fn passing_a_true_file_is_kept_under_the_name_of_its_block() {
    let folder = TestFolder::new("passing");
    let kept = received(&folder, Slow(SNAPSHOT)).unwrap();
    assert_eq!((kept.coin_count, name_of(kept.network)), (126, "regtest"));
    assert_eq!(kept.path, folder.0.join("utxo-122.dat"));
    assert_eq!(fs::read(&kept.path).unwrap(), SNAPSHOT);
}

/// Any byte, and every length: nothing is kept, not even a part.
#[test]
fn breaking_a_false_or_cut_file_leaves_nothing() {
    let folder = TestFolder::new("breaking");
    for position in (0..SNAPSHOT.len()).step_by(97) {
        let mut changed = SNAPSHOT.to_vec();
        changed[position] ^= 1;
        received(&folder, changed.as_slice()).unwrap_err();
        received(&folder, &SNAPSHOT[..position]).unwrap_err();
        assert_eq!(files_in(&folder), 0, "byte {position}");
    }
    let short = received(&folder, &SNAPSHOT[..50]).unwrap_err();
    assert_eq!(short, "this is too short for a snapshot");
}

/// Ben would look for a cut file, and it is the line that somebody touched.
#[test]
fn breaking_a_line_that_fails_is_told_as_it_is() {
    struct Touched;
    impl Read for Touched {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("a piece was changed on the way"))
        }
    }
    let folder = TestFolder::new("touched");
    for place in [0, 50, trusted::METADATA_BYTES, 5_000] {
        let error = received(&folder, SNAPSHOT[..place].chain(Touched)).unwrap_err();
        assert!(error.ends_with("a piece was changed on the way"), "{place}: {error}");
        assert_eq!(files_in(&folder), 0);
    }
}

/// It is refused at the first byte too many, and not when the disk is full.
#[test]
fn breaking_a_file_that_does_not_end_is_stopped() {
    let folder = TestFolder::new("endless");
    let error = received(&folder, SNAPSHOT.chain(io::repeat(0))).unwrap_err();
    assert_eq!(error, "snapshot, byte 8995: bytes after the last coin");
    assert_eq!(files_in(&folder), 0);
}

/// The right start, then zeros for ever: a transaction without a coin, and another. They would fill the disk.
#[test]
fn breaking_zeros_after_a_true_start_are_stopped() {
    let folder = TestFolder::new("zeros");
    let error =
        received(&folder, SNAPSHOT[..trusted::METADATA_BYTES].chain(io::repeat(0))).unwrap_err();
    let expected =
        "snapshot, byte 4209: more transactions without a coin than the 126 coins announced";
    assert_eq!(error, expected);
    assert_eq!(files_in(&folder), 0);
}

/// What the page says of how much is downloaded for nothing: 51 bytes for the snapshot of another day, a part of a file that is damaged, and all of
/// it when one amount alone is false.
#[test]
fn derived_each_fault_is_seen_where_the_page_says() {
    let folder = TestFolder::new("where");
    let read_of = |file: &'static [u8]| {
        let mut left = Slow(file);
        received(&folder, &mut left).unwrap_err();
        file.len() - left.0.len()
    };
    let of_another_day = include_bytes!("../what-moved/block-112.dat");
    assert_eq!(read_of(of_another_day), trusted::METADATA_BYTES);
    let richer = demonstration::with_one_richer_coin().unwrap().leak();
    assert_eq!(read_of(richer), richer.len());
    // Zeros in the middle, as a bad disk gives them: they are read as transactions without a coin.
    let mut damaged = SNAPSHOT.to_vec();
    damaged[1_000..].fill(0);
    let read = read_of(damaged.leak());
    assert!(read < SNAPSHOT.len() * 3 / 4, "{read} bytes");
}

/// Nothing arrives. "Try again later" would be said for ever.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_place_of_the_lock_is_not_another_file_that_arrives() {
    let folder = TestFolder::new("link");
    let (lock, elsewhere) = (folder.0.join(receive::LOCK), folder.0.join("elsewhere"));
    std::os::unix::fs::symlink(&elsewhere, &lock).unwrap();
    let expected = "a link, or a folder, is in the place of our file";
    let refusal = received(&folder, SNAPSHOT).unwrap_err();
    assert_eq!(refusal, format!("{}: {expected}", lock.display()));
    assert!(!elsewhere.exists());
}

#[test]
fn breaking_two_that_arrive_together_do_not_mix() {
    /// Half of a file, then a word from another one that arrives meanwhile.
    struct Interrupted<'test>(io::Take<&'static [u8]>, &'test TestFolder, Option<String>);
    impl Read for Interrupted<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if self.0.limit() == 0 && self.2.is_none() {
                self.2 = Some(received(self.1, SNAPSHOT).unwrap_err());
                self.0.set_limit(u64::MAX);
            }
            self.0.read(buffer)
        }
    }
    let folder = TestFolder::new("together");
    let mut first = Interrupted(SNAPSHOT.take(5_000), &folder, None);
    received(&folder, &mut first).unwrap();
    assert_eq!(first.2.unwrap(), "another one is arriving: try again later");
    let again = received(&folder, SNAPSHOT).unwrap_err();
    assert!(again.ends_with("utxo-122.dat: it is here already"), "{again}");
}

/// Two people send at the same moment, and one of them lies. Whatever the order in which they are served, the file that has the name is the one that was
/// checked, and it is the true one that is told to be true.
#[test]
fn breaking_a_false_file_never_takes_the_name_of_the_true_one() {
    let folder = TestFolder::new("race");
    let richer = demonstration::with_one_richer_coin().unwrap();
    for round in 0..60 {
        let is_kept = AtomicBool::new(false);
        let send_until_told = |file: &[u8]| loop {
            match received(&folder, file) {
                Err(refusal) if refusal.ends_with("try again later") => {}
                Err(refusal) if refusal.starts_with("one coin") && !is_kept.load(SeqCst) => {}
                told => break told,
            }
        };
        std::thread::scope(|scope| {
            for _ in 0..2 {
                scope.spawn(|| send_until_told(&richer).unwrap_err());
            }
            let told = send_until_told(SNAPSHOT);
            is_kept.store(true, SeqCst);
            assert_eq!(told.map(|kept| kept.coin_count), Ok(126), "round {round}");
        });
        let kept = folder.0.join("utxo-122.dat");
        assert!(fs::read(&kept).unwrap() == SNAPSHOT, "round {round}: a false file has the name");
        fs::remove_file(kept).unwrap();
    }
}

/// The power went off while the snapshot of last month came: 9 GB, that nobody will ever finish.
#[test]
fn derived_what_was_left_of_another_block_goes_away() {
    let folder = TestFolder::new("left");
    fs::write(folder.0.join("utxo-110.dat.0123456789abcdef.unfinished"), "left").unwrap();
    received(&folder, SNAPSHOT).unwrap();
    assert_eq!(files_in(&folder), 1);
}

/// What the demonstration shows is what the page says.
#[test]
fn breaking_false_files_and_strangers_leave_nothing_behind() {
    let lines = demonstration::run().unwrap();
    let ends = [
        ("one coin at least is false: ", ""),
        ("the other end says no: one coin at least is false: ", ""),
        ("the other end says no: it announces", "and 126 are expected"),
        ("the other end says no: snapshot, byte ", "bytes after the last coin"),
        ("the other end does not let us in", ""),
        ("another key answers", ""),
        ("0 kept", ""),
        ("126 coins, all true", ""),
        ("1 kept", ""),
    ];
    assert_eq!(lines.len(), ends.len(), "{lines:#?}");
    for (line, (start, end)) in lines.iter().zip(ends) {
        assert!(line[42..].starts_with(start) && line.ends_with(end), "{line}");
    }
}

/// The temporary folder of a server is that of all its accounts. Somebody made the folder that comes next, with a link in it: the snapshot of the
/// demonstration went where this link leads.
#[cfg(unix)]
#[test]
fn breaking_a_demonstration_writes_in_no_folder_of_somebody_else() {
    let theirs = TestFolder::new("theirs");
    let next = std::env::temp_dir().join(format!("receive-snapshot-{}", std::process::id()));
    fs::create_dir(&next).unwrap();
    std::os::unix::fs::symlink(&theirs.0, next.join("snapshots")).unwrap();
    let played = demonstration::run().is_ok();
    let is_still_there = next.exists();
    fs::remove_dir_all(&next).ok();
    assert!(played && is_still_there);
    assert_eq!(fs::read_dir(&theirs.0).unwrap().count(), 0);
}

/// What a cut of power left there is written over.
#[test]
fn neutral_an_unfinished_file_disturbs_nobody() {
    let folder = TestFolder::new("neutral");
    let left = folder.0.join("utxo-122.dat.0123456789abcdef.unfinished");
    fs::write(&left, "left".repeat(5_000)).unwrap();
    let kept = received(&folder, SNAPSHOT).unwrap();
    assert_eq!(fs::read(kept.path).unwrap(), SNAPSHOT);
    assert!(!left.exists());
}

/// Larger than a piece: what goes through the line is what comes out.
#[test]
fn inverse_what_is_sent_is_what_is_kept() {
    let folder = TestFolder::new("inverse");
    for name in ["server", "ben"] {
        new_key_files(folder.0.join(name)).unwrap();
    }
    let key_of = |name: &str| Caller::new(PURPOSE, OwnKey::from_file(folder.0.join(name)).unwrap());
    let door = Door::new(
        PURPOSE,
        OwnKey::from_file(folder.0.join("server.secret")).unwrap(),
        PeopleInFolder::new(&folder.0).unwrap(),
    )
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let snapshots = folder.0.join("snapshots");
    let into = snapshots.clone();
    let taken = std::thread::spawn(move || {
        let (sender, _) = listener.accept().unwrap();
        take(door.let_in(sender).unwrap(), Some(&answer()), &into)
            .map_err(|error| error.to_string())
    });
    let server = read_person(folder.0.join("server.public")).unwrap();
    let told = send(&address, &key_of("ben.secret"), &server, SNAPSHOT).unwrap();
    assert_eq!(told, "126 coins, all true");
    let kept = taken.join().unwrap().unwrap();
    assert_eq!((kept.path, kept.coin_count), (snapshots.join("utxo-122.dat"), 126));
    assert_eq!(fs::read(snapshots.join("utxo-122.dat")).unwrap(), SNAPSHOT);
}

/// Without an answer, a block that only its own node knows is refused at the first bytes.
#[test]
fn derived_what_every_node_knows_is_enough_or_an_answer_is_asked() {
    let folder = TestFolder::new("derived");
    let start = &SNAPSHOT[..60];
    let error = receive(start, None, &folder.0).unwrap_err().to_string();
    assert!(error.contains("give the answer of a node that you trust"), "{error}");
}
