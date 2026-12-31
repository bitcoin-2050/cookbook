use std::collections::BTreeMap;
use std::fs;
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use super::*;
use giver::Summary;
use helper::run as run_command;
use intruder::shares::own_share_of;
use intruder::{Intruder, Moment, Stage, at_each_moment, one_line_too_many};
use link::Line;

const PATIENCE: Duration = Duration::from_secs(20);

fn quiet() -> Line {
    Line { longest_silence: Duration::from_secs(1), ..giver::line(Arc::new(|_| {})) }
}

struct Desk {
    stage: Stage,
    address: String,
    giving: JoinHandle<Summary>,
}

/// Shares files of one line, each with its name in it.
fn desk(helpers: &[&str], files: &[&str]) -> Desk {
    let stage = Stage::with_keys_of(helpers).unwrap();
    fs::create_dir(stage.file("files")).unwrap();
    for name in files {
        fs::write(stage.file("files").join(name), format!("this is {name}\n")).unwrap();
    }
    desk_on(stage)
}

/// Shares the files that are on this stage.
fn desk_on(stage: Stage) -> Desk {
    let folder = folder_of(&stage).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let keys = stage.keys();
    let giving = thread::spawn(move || share(&quiet(), listener, &keys, folder).unwrap());
    Desk { stage, address, giving }
}

fn folder_of(stage: &Stage) -> Result<Folder, Box<dyn Error>> {
    Folder::open(&stage.file("files"), &stage.file("results"), "txt")
}

impl Desk {
    fn help(&self, name: &str, command: &[&str]) -> Result<usize, String> {
        let work = |input: &Path, output: &Path| run_command(command, input, output);
        self.help_with(name, &self.address, work)
    }

    fn help_with(
        &self,
        name: &str,
        address: &str,
        work: impl Fn(&Path, &Path) -> Result<(), String> + Sync,
    ) -> Result<usize, String> {
        let folder = self.stage.file(&format!("place-of-{name}"));
        fs::create_dir_all(&folder).unwrap();
        let key = self.stage.key_of(name);
        help(&quiet(), address, &key, &folder, work).map_err(|error| error.to_string())
    }

    fn result(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.stage.file("results").join(name)).ok()
    }
}

/// `tr`, that every Unix has, with files in the place of its two pipes.
const IN_CAPITALS: [&str; 3] = ["sh", "-c", r#"tr a-z A-Z < "IN" > "OUT""#];

#[test]
fn passing_every_file_is_worked_on_once() {
    let desk = desk(&["laptop", "tower"], &["a.jpg", "b.jpg", "c.png", "no-ending"]);
    let done: usize = thread::scope(|scope| {
        let helping = ["laptop", "tower"].map(|name| scope.spawn(|| desk.help(name, &IN_CAPITALS)));
        helping.into_iter().map(|helping| helping.join().unwrap().unwrap()).sum()
    });
    assert_eq!(done, 4);
    for name in ["a.jpg", "b.jpg", "c.png", "no-ending"] {
        let expected = format!("this is {name}\n").to_uppercase();
        assert_eq!(desk.result(&format!("{name}.txt")), Some(expected));
    }
    assert_eq!(desk.giving.join().unwrap(), Summary { done: 4, failed: BTreeMap::new() });
}

/// The whole demonstration, that the page shows.
#[test]
fn breaking_somebody_on_the_cable_reads_nothing_and_changes_nothing() {
    let changed = "a message was changed on the way, or is not from the other end";
    assert_eq!(
        demo::play().unwrap(),
        [
            "laptop: beach.jpg is done",
            "somebody holds the cable, and looks for \"the beach\": nothing",
            &format!("they change a message: the line ends, {changed}"),
            "they send one twice: the line ends, a message came twice",
            "they take one away: the line ends, a message was taken on the way",
            &format!("they send one of their own: the line ends, {changed}"),
            "they call with a key of their own: not let in, this is not the key of laptop",
            "the laptop called again each time, and did 5 photos: all are right",
        ]
    );
}

/// The notes of the giver are there too, and are no result.
fn results_on(stage: &Stage) -> usize {
    let names = fs::read_dir(stage.file("results")).unwrap().map(|file| file.unwrap().file_name());
    names.filter(|name| !name.to_string_lossy().starts_with('.')).count()
}

/// In capitals, without a program of the system.
fn in_capitals(input: &Path, output: &Path) -> Result<(), String> {
    let bytes = fs::read(input).map_err(|error| error.to_string())?;
    fs::write(output, bytes.to_ascii_uppercase()).map_err(|error| error.to_string())
}

/// Three pieces, each of another letter: one that is missing, or not in its place, shows.
fn film() -> Vec<u8> {
    let piece = |letter: u8| std::iter::repeat_n(letter, giver::PIECE_BYTES);
    [piece(b'a'), piece(b'b'), piece(b'c')].into_iter().flatten().chain(*b"end").collect()
}

/// Somebody strikes at each moment. Every result is whole, or it is not there: nothing in between is called done. And no work is done
/// twice for a line that was cut.
#[test]
fn breaking_no_moment_is_good_to_spoil_a_film() {
    let story = |moment: Moment| {
        let stage = Stage::with_keys_of(&["laptop"]).unwrap();
        fs::create_dir(stage.file("files")).unwrap();
        fs::write(stage.file("files/film.mov"), film()).unwrap();
        fs::write(stage.file("files/short.mov"), "short").unwrap();
        let desk = desk_on(stage);
        let intruder = Intruder::who_waits_for(desk.address.parse().unwrap(), moment).unwrap();
        let works = AtomicUsize::new(0);
        let work = |input: &Path, output: &Path| {
            works.fetch_add(1, Ordering::Relaxed);
            in_capitals(input, output)
        };
        match desk.help_with("laptop", &intruder.address, work) {
            Ok(done) => assert_eq!((done, works.into_inner()), (2, 2), "{moment:?}"),
            // Struck at the first door: the helper is told at once, and starts again.
            Err(_) => assert_eq!(desk.help_with("laptop", &desk.address, in_capitals), Ok(2)),
        }
        assert_eq!(desk.result("film.mov.txt").unwrap().as_bytes(), film().to_ascii_uppercase());
        assert_eq!(desk.result("short.mov.txt").unwrap(), "SHORT");
        assert_eq!(desk.giving.join().unwrap().done, 2, "{moment:?}");
        // At the end, and not before: what was half received when the line was cut may take a moment to go.
        assert_eq!(results_on(&desk.stage), 2, "{moment:?}");
    };
    at_each_moment(30, story);
}

#[test]
fn breaking_a_file_that_fails_everywhere_is_told_and_the_others_are_done() {
    let desk = desk(&["laptop"], &["bad.jpg", "good.jpg"]);
    let command = ["sh", "-c", r#"grep -q good "IN" && cp "IN" "OUT""#];
    assert_eq!(desk.help("laptop", &command), Ok(1));
    let summary = desk.giving.join().unwrap();
    let one = std::process::Command::new("sh").args(["-c", "exit 1"]).status().unwrap();
    let reason = format!("sh: {one}");
    assert_eq!(summary.failed, BTreeMap::from([("bad.jpg".to_owned(), reason)]));
    assert_eq!(summary.done, 1);
    assert_eq!(results_on(&desk.stage), 1);
}

#[test]
fn breaking_a_command_that_is_not_there_or_writes_nothing_is_a_failure() {
    for (command, reason) in [
        (["no-such-program", "IN", "OUT"], "no-such-program: "),
        (["true", "IN", "OUT"], "no result was written: "),
    ] {
        let desk = desk(&["laptop"], &["a.jpg"]);
        assert_eq!(desk.help("laptop", &command), Ok(0));
        let failed = desk.giving.join().unwrap().failed;
        assert!(failed["a.jpg"].starts_with(reason), "{failed:?}");
    }
}

/// One file that nobody can read, one whose result has a name too long for the disk: both are told, and the good one is done.
#[cfg(unix)]
#[test]
fn breaking_a_file_that_cannot_be_done_here_holds_nobody() {
    use std::os::unix::fs::PermissionsExt;
    let long_name = "n".repeat(240);
    let stage = Stage::with_keys_of(&["laptop"]).unwrap();
    fs::create_dir(stage.file("files")).unwrap();
    for name in ["a-secret.jpg", "good.jpg", &long_name] {
        fs::write(stage.file("files").join(name), "x").unwrap();
    }
    let closed = fs::Permissions::from_mode(0o000);
    fs::set_permissions(stage.file("files/a-secret.jpg"), closed).unwrap();
    let is_root = fs::read(stage.file("files/a-secret.jpg")).is_ok();
    let desk = desk_on(stage);
    let done = desk.help_with("laptop", &desk.address, in_capitals).unwrap();
    let Summary { done: all, failed } = desk.giving.join().unwrap();
    assert_eq!((done, all), if is_root { (2, 2) } else { (1, 1) });
    assert!(is_root || failed["a-secret.jpg"].contains("a-secret.jpg: Permission denied"));
    assert!(failed[&long_name].contains("File name too long"), "{failed:?}");
}

/// The disk of the desk is full, or the result is refused there for another reason: the helper goes on with the next one.
#[test]
fn breaking_a_result_that_cannot_be_written_fails_and_the_line_goes_on() {
    let stage = Stage::with_keys_of(&["laptop"]).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let (keys, nowhere) = (stage.keys(), stage.file("no-folder").join("result"));
    let (sender, received) = std::sync::mpsc::channel();
    let small = stage.file("small");
    thread::spawn(move || {
        quiet().serve(&listener, &keys, move |_name, link| {
            for (path, most_bytes) in [(&nowhere, 100), (&small, 4), (&small, 5)] {
                sender.send(giver::receive_file(link, path, most_bytes)?)?;
            }
            Ok(())
        })
    });
    let link = quiet().call(&address, &stage.key_of("laptop")).unwrap();
    for _ in 0..3 {
        link.say(&[b"piece", b"small"]).unwrap();
        link.say(&[b"end"]).unwrap();
    }
    let next = || received.recv_timeout(PATIENCE).unwrap();
    assert!(next().unwrap_err().contains("no-folder"));
    assert_eq!(next(), Err("this file is too large".to_owned()));
    assert_eq!(next(), Ok(()));
}

/// The files of a friend are in the common folder of the machine for a while.
#[cfg(unix)]
#[test]
fn breaking_the_other_accounts_do_not_see_the_files() {
    use std::os::unix::fs::PermissionsExt;
    let stage = Stage::with_keys_of(&[]).unwrap();
    let folder = OwnFolder::new(&stage.folder).unwrap();
    let mode = fs::metadata(&folder.path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}

/// `Ctrl-C` in the middle of a film: the next helper of this machine removes it. That of a helper which still works stays, and what only
/// looks like ours too.
#[test]
fn neutral_what_a_stopped_helper_left_goes_away_with_the_next_one() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    let left = |name: &str| {
        let folder = stage.file(name);
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("in.mov"), "a film").unwrap();
        fs::File::create_new(folder.join("in-use")).unwrap()
    };
    drop(left("share-work-1"));
    let still_at_work = left("share-work-2");
    still_at_work.lock().unwrap();
    drop(left("share-work-notes"));
    let own = OwnFolder::new(&stage.folder).unwrap();
    let is_there = |id: &str| stage.file(&format!("share-work-{id}")).exists();
    assert_eq!(["1", "2", "notes"].map(is_there), [false, true, true]);
    let path = own.path.clone();
    fs::write(path.join("in.mov"), "another film").unwrap();
    drop(own);
    assert!(!path.exists());
}

/// `grep -v INFO` lost its `INFO`: the result was wrong, and nothing said so.
#[test]
fn neutral_the_names_of_the_two_files_are_words_of_their_own() {
    for (argument, expected) in [
        ("grep -v INFO IN > OUT; true", "grep -v INFO /a/in > /a/out; true"),
        ("awk 'BEGIN{print}' IN>OUT", "awk 'BEGIN{print}' /a/in>/a/out"),
        ("/home/MARTIN/shrink", "/home/MARTIN/shrink"),
        ("OUT.part", "/a/out.part"),
        ("if=IN", "if=/a/in"),
        ("IN", "/a/in"),
        ("MY_OUT", "MY_OUT"),
        ("", ""),
    ] {
        assert_eq!(with_the_files(argument, "/a/in", "/a/out"), expected);
    }
}

/// The temporary folder is often in that of a person, `C:/Users/Ana Lee`: a shell cuts it in two where there are no quotes.
#[test]
fn breaking_a_folder_with_a_space_in_its_name() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    let place = stage.file("Ana Lee");
    fs::create_dir(&place).unwrap();
    let (input, output) = (place.join("in.txt"), place.join("out.txt"));
    fs::write(&input, "photo").unwrap();
    assert_eq!(run_command(&IN_CAPITALS, &input, &output), Ok(()));
    assert_eq!(fs::read_to_string(&output).unwrap(), "PHOTO");
    let refused = run_command(&["sh", "-c", "cat IN > OUT"], &input, &output).unwrap_err();
    let advice = ": a path has a space here, write \"IN\" and \"OUT\" between quotes";
    assert!(refused.ends_with(advice), "{refused}");
    // A program that is called without a shell gets the whole path, and its own error is told alone.
    let refused = run_command(&["false", "IN", "OUT"], &input, &output).unwrap_err();
    assert!(!refused.contains("quotes"), "{refused}");
}

/// Seventeen helpers under one key: the last one takes the place of the first, and does not wait long for it.
#[test]
fn derived_a_helper_too_many_takes_the_place_of_the_oldest_one() {
    if own_share_of(1).is_none() {
        return;
    }
    // The tower has the only file, and does not finish it: the others wait.
    let desk = desk(&["laptop", "tower"], &["a.jpg"]);
    let mut tower = quiet().call(&desk.address, &desk.stage.key_of("tower")).unwrap();
    tower.say(&[b"next"]).unwrap();
    tower.hear().unwrap();
    let key = desk.stage.key_of("laptop");
    let took = one_line_too_many(&quiet(), &desk.address, &key, |helper| helper.say(&[b"next"]));
    assert!(took.as_ref().is_ok_and(|took| *took < Duration::from_secs(3)), "{took:?}");
}

#[test]
fn breaking_an_ending_that_leaves_the_folder_is_refused() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    let place = stage.file("files");
    let refused = Folder::open(&place, &place, "../x").err().unwrap();
    assert_eq!(refused.to_string(), "\"../x\": an ending has letters and digits");
    let refused = Folder::open(&place, &place.join("../files"), "txt").err().unwrap().to_string();
    assert!(refused.ends_with(": the results go in another folder"), "{refused}");
}

/// A helper takes a file and is switched off.
#[test]
fn neutral_the_file_of_a_helper_that_leaves_goes_to_another() {
    let desk = desk(&["laptop", "tower"], &["a.jpg"]);
    let mut laptop = quiet().call(&desk.address, &desk.stage.key_of("laptop")).unwrap();
    laptop.say(&[b"next"]).unwrap();
    for _ in 0..3 {
        laptop.hear().unwrap().unwrap(); // its kind, the file, its end
    }
    drop(laptop);
    assert_eq!(desk.help("tower", &IN_CAPITALS), Ok(1));
    assert_eq!(desk.giving.join().unwrap().done, 1);
}

/// The laptop is on a slow line. The tower brings the same result, all is done, and the desk has said so when the laptop ends.
#[test]
fn neutral_a_second_result_that_comes_after_the_end_harms_nothing() {
    let desk = desk(&["laptop", "tower"], &["a.jpg"]);
    let call = |name| quiet().call(&desk.address, &desk.stage.key_of(name)).unwrap();
    let mut laptop = call("laptop");
    laptop.say(&[b"next"]).unwrap();
    let id = laptop.hear().unwrap().unwrap().swap_remove(1);
    for _ in 0..2 {
        laptop.hear().unwrap().unwrap(); // the file, its end
    }
    let mut tower = call("tower");
    for helper in [&mut laptop, &mut tower] {
        helper.say(&[b"result", &id]).unwrap();
        assert_eq!(helper.hear().unwrap().unwrap(), [b"send it"]);
        helper.say(&[b"piece", b"worked on"]).unwrap();
    }
    tower.say(&[b"end"]).unwrap();
    assert_eq!(tower.hear().unwrap().unwrap(), [b"thanks"]);
    tower.hang_up().unwrap();
    while !desk.giving.is_finished() {
        laptop.say(&[b"piece", b"!"]).unwrap();
        thread::sleep(Duration::from_millis(100));
    }
    laptop.say(&[b"end"]).unwrap();
    assert_eq!(laptop.hear().unwrap().unwrap(), [b"thanks"]);
    assert_eq!(desk.giving.join().unwrap(), Summary { done: 1, failed: BTreeMap::new() });
}

/// The desk was started again while the laptop worked. The laptop finds it, and its result is not lost.
#[test]
fn inverse_a_result_finds_a_giver_that_was_started_again() {
    let first = desk(&["laptop"], &["a.jpg"]);
    let mut laptop = quiet().call(&first.address, &first.stage.key_of("laptop")).unwrap();
    laptop.say(&[b"next"]).unwrap();
    let id = laptop.hear().unwrap().unwrap().swap_remove(1);
    let second = desk_on(Stage { folder: first.stage.folder.clone() });
    let mut laptop = quiet().call(&second.address, &second.stage.key_of("laptop")).unwrap();
    for expected in ["send it", "thanks"] {
        laptop.say(&[b"result", &id]).unwrap();
        assert_eq!(laptop.hear().unwrap().unwrap(), [expected.as_bytes()]);
        if expected == "send it" {
            laptop.say(&[b"piece", b"worked on"]).unwrap();
            laptop.say(&[b"end"]).unwrap();
            assert_eq!(laptop.hear().unwrap().unwrap(), [b"thanks"]);
        }
    }
    laptop.hang_up().unwrap();
    assert_eq!(second.giving.join().unwrap().done, 1);
    assert_eq!(first.result("a.jpg.txt"), Some("worked on".to_owned()));
}

/// A file whose name starts with a dot is left where it is, and whoever shares the folder reads its name.
#[test]
fn neutral_hidden_files_are_left_aside_and_named() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    fs::create_dir(stage.file("files")).unwrap();
    for name in [".htaccess", "seen", ".DS_Store"] {
        fs::write(stage.file("files").join(name), "x").unwrap();
    }
    let folder = folder_of(&stage).unwrap();
    assert_eq!(
        (folder.left().unwrap(), folder.hidden.join(", ").as_str()),
        (1, ".DS_Store, .htaccess")
    );
    assert!(folder.aside.is_empty());
}

/// The photo was corrected since: its small one shows the old one.
#[test]
fn inverse_a_file_that_changed_after_its_result_is_done_again() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    fs::create_dir(stage.file("files")).unwrap();
    fs::create_dir(stage.file("results")).unwrap();
    for name in ["files/a.jpg", "files/b.jpg", "results/a.jpg.txt", "results/b.jpg.txt"] {
        fs::write(stage.file(name), "x").unwrap();
    }
    fs::create_dir(stage.file("files/album")).unwrap();
    let folder = folder_of(&stage).unwrap();
    assert_eq!((folder.left().unwrap(), folder.aside.as_slice()), (0, &["album".to_owned()][..]));
    let changed = fs::File::options().write(true).open(stage.file("files/b.jpg")).unwrap();
    changed.set_modified(std::time::SystemTime::now() + Duration::from_secs(5)).unwrap();
    assert_eq!(folder_of(&stage).unwrap().left().unwrap(), 1);
}

/// The dates say nothing here: a photo of last year takes the place of the one of today, and it kept the small one of the other.
#[test]
fn breaking_an_older_file_in_the_place_of_the_first_is_done_again() {
    let first = desk(&["laptop"], &["a.jpg", "b.jpg"]);
    first.help("laptop", &IN_CAPITALS).unwrap();
    let Desk { stage, giving, .. } = first;
    assert_eq!(giving.join().unwrap().done, 2);
    // Somebody has cropped this result by hand: it stays.
    fs::write(stage.file("results/b.jpg.txt"), "cropped").unwrap();
    let old_photo = stage.file("files/a.jpg");
    fs::write(&old_photo, "another photo\n").unwrap();
    let last_year = std::time::SystemTime::now() - Duration::from_secs(365 * 86_400);
    fs::File::options().write(true).open(&old_photo).unwrap().set_modified(last_year).unwrap();
    let second = desk_on(stage);
    second.help("laptop", &IN_CAPITALS).unwrap();
    assert_eq!(second.result("a.jpg.txt").unwrap(), "ANOTHER PHOTO\n");
    assert_eq!(second.result("b.jpg.txt").unwrap(), "cropped");
    assert_eq!(second.giving.join().unwrap().done, 1);
}

/// It was corrected while the laptop worked on it, and the result was that of the photo of before.
#[test]
fn breaking_a_file_that_changes_during_the_work_is_done_once_more() {
    let desk = desk(&["laptop"], &["a.jpg"]);
    let photo = desk.stage.file("files/a.jpg");
    let work = |input: &Path, output: &Path| {
        in_capitals(input, output)?;
        fs::write(&photo, "corrected, and longer\n").map_err(|error| error.to_string())
    };
    desk.help_with("laptop", &desk.address, work).unwrap();
    assert_eq!(desk.result("a.jpg.txt").unwrap(), "CORRECTED, AND LONGER\n");
}

#[test]
fn inverse_what_has_a_result_already_is_not_done_again() {
    let stage = Stage::with_keys_of(&[]).unwrap();
    fs::create_dir(stage.file("files")).unwrap();
    fs::create_dir(stage.file("results")).unwrap();
    let left_over = "results/b.jpg.txt.0f3c5a7e9b1d2468.unfinished";
    let not_ours = "results/novel.0f3c5a7e9b1d2468.unfinished";
    for name in
        ["files/a.jpg", "files/b.jpg", "files/.hidden", "results/a.jpg.txt", left_over, not_ours]
    {
        fs::write(stage.file(name), "x").unwrap();
    }
    assert_eq!(folder_of(&stage).unwrap().left().unwrap(), 1);
    // What a giver that was stopped left there is gone, and nothing else.
    assert_eq!([left_over, not_ours].map(|name| stage.file(name).exists()), [false, true]);
}

/// Somebody who may write in the folder of the results put links there, under names that a program could take. The results come, and the file that
/// these links lead to is as it was.
#[test]
#[cfg(unix)]
fn breaking_a_link_among_the_results_leads_to_no_other_file() {
    let stage = Stage::with_keys_of(&["laptop"]).unwrap();
    for folder in ["files", "results"] {
        fs::create_dir(stage.file(folder)).unwrap();
    }
    fs::write(stage.file("files/a.jpg"), "the photo").unwrap();
    let precious = stage.file("precious");
    fs::write(&precious, "the only copy").unwrap();
    for turn in 1..5 {
        let link = stage.file("results").join(format!("a.jpg.txt.{turn}.unfinished"));
        std::os::unix::fs::symlink(&precious, link).unwrap();
    }
    let desk = desk_on(stage);
    assert_eq!(desk.help("laptop", &["cp", "IN", "OUT"]), Ok(1));
    assert_eq!(desk.giving.join().unwrap().done, 1);
    assert_eq!(fs::read_to_string(desk.stage.file("results/a.jpg.txt")).unwrap(), "the photo");
    assert_eq!(fs::read_to_string(desk.stage.file("precious")).unwrap(), "the only copy");
}

/// Several pieces each way, an odd number of bytes, and nothing left on the machine of the helper.
#[test]
fn derived_a_large_file_comes_back_byte_for_byte() {
    let stage = Stage::with_keys_of(&["laptop"]).unwrap();
    fs::create_dir(stage.file("files")).unwrap();
    let film: Vec<u8> =
        (0..2_000_003_u32).map(|number| (number.wrapping_mul(97) >> 7) as u8).collect();
    fs::write(stage.file("files/film.mov"), &film).unwrap();
    fs::write(stage.file("files/empty.mov"), "").unwrap();
    let desk = desk_on(stage);
    assert_eq!(desk.help("laptop", &["cp", "IN", "OUT"]), Ok(2));
    assert_eq!(desk.giving.join().unwrap().done, 2);
    assert!(fs::read(desk.stage.file("results/film.mov.txt")).unwrap() == film);
    assert_eq!(fs::read(desk.stage.file("results/empty.mov.txt")).unwrap(), b"");
    assert_eq!(fs::read_dir(desk.stage.file("place-of-laptop")).unwrap().count(), 0);
}

/// The page promises the reason at the end. The names alone were there, and each reason was thousands of lines above.
#[test]
fn derived_the_end_says_why_each_file_failed() {
    let failed = [("a.jpg", "sh: exit status: 3"), ("b.jpg", "it gave no result")];
    let failed = failed.map(|(file, reason)| (file.to_owned(), reason.to_owned()));
    let told = told_at_the_end(&BTreeMap::from(failed));
    let expected =
        "no result for a.jpg: sh: exit status: 3\nno result for b.jpg: it gave no result";
    assert_eq!(told, expected);
}
