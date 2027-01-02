use std::fs::{self, File};
use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_zstd::stream::decode_all;

use super::*;
use test_folder::{TestFolder, refusal};

#[path = "../shared/new_file_tests.rs"]
mod new_file_tests;
#[path = "../shared/test_folder.rs"]
mod test_folder;

const LONG_ENOUGH: Duration = Duration::from_secs(5);

fn report() -> Vec<u8> {
    (0..200_000).flat_map(|line| format!("line {line} of the report\n").into_bytes()).collect()
}

fn level(level: i32) -> CompressionLevel {
    CompressionLevel::new(level).unwrap()
}

#[test]
fn passing_a_file_becomes_smaller_and_comes_back() {
    let folder = TestFolder::new("pack-passing");
    let path = folder.write("report.txt", &report());
    let packed = pack(&path, CompressionLevel::DEFAULT).unwrap();
    assert!(packed.ends_with("report.txt.zst"));
    assert!(fs::metadata(&packed).unwrap().len() < report().len() as u64 / 5);

    fs::remove_file(&path).unwrap();
    assert_eq!(open(&packed).unwrap(), path);
    assert!(fs::read(&path).unwrap() == report());
}

#[test]
fn breaking_a_damaged_file_leaves_nothing_behind() {
    let folder = TestFolder::new("pack-breaking");
    let path = folder.write("report.txt", &report());
    let packed = pack(&path, CompressionLevel::DEFAULT).unwrap();
    fs::remove_file(&path).unwrap();

    let whole = fs::read(&packed).unwrap();
    fs::write(&packed, &whole[..whole.len() - 1]).unwrap();
    let cut = refusal(open(&packed));
    assert!(cut.starts_with(&format!("{}: the input is cut", packed.display())), "{cut}");
    assert_eq!(folder.names(), ["report.txt.zst"]);
}

#[test]
fn breaking_what_is_not_a_file_to_pack_or_to_open_is_said() {
    let folder = TestFolder::new("pack-not-a-file");
    let picture = folder.write("picture.png", b"not compressed");
    let refused = format!("{}: the name does not end in .zst", picture.display());
    assert_eq!(refusal(open(&picture)), refused);
    let refused = format!("{}: this is a folder", folder.display());
    assert_eq!(refusal(pack(&folder, CompressionLevel::DEFAULT)), refused);
    assert_eq!(refusal(level_of("nine")), "nine: a level is a number, such as 9");
    assert!(refusal(level_of("23")).contains("23"));
}

/// It waited for ever for somebody to write in it, and `kill` was the only way out.
#[cfg(unix)]
#[test]
fn breaking_a_pipe_is_refused_at_once() {
    let folder = TestFolder::new("pack-pipe");
    let refused =
        |path: &Path| format!("{}: this is a pipe or a device, and not a file", path.display());
    let pipes = ["pipe", "pipe.zst"].map(|name| folder.join(name));
    for pipe in &pipes {
        assert!(std::process::Command::new("mkfifo").arg(pipe).status().unwrap().success());
    }
    assert_eq!(refusal(pack(&pipes[0], CompressionLevel::DEFAULT)), refused(&pipes[0]));
    assert_eq!(refusal(open(&pipes[1])), refused(&pipes[1]));
}

/// A busy computer may leave the server aside until the packing is over: the log is packed then, with all that it had, and this is tried again.
fn refusal_while_it_grows(log: &Path) -> io::Result<String> {
    let started = Instant::now();
    loop {
        let bytes_before = fs::metadata(log)?.len();
        let packed = match files::pack(log, level(3)) {
            Ok(packed) if started.elapsed() < LONG_ENOUGH => packed,
            outcome => return Ok(refusal(outcome)),
        };
        let copy = decode_all(fs::read(&packed)?.as_slice())?;
        if (copy.len() as u64) < bytes_before {
            return Ok("the copy lacks lines".to_owned());
        }
        fs::remove_file(packed)?;
    }
}

/// A log that a server writes: the refusal counted bytes and frames.
#[test]
fn breaking_a_file_that_grows_is_refused_in_plain_words() {
    let folder = TestFolder::new("compress-grows");
    let path = folder.write("shop.log", &report());
    let is_over = AtomicBool::new(false);
    let (says, has_written) = channel();
    let refused = thread::scope(|scope| {
        let (path, is_over) = (&path, &is_over);
        // It takes `says` with it: when it fails before its first line, the test does not wait for ever.
        scope.spawn(move || {
            let mut log = File::options().append(true).open(path).unwrap();
            log.write_all(b"one more line\n").unwrap();
            says.send(()).unwrap();
            while !is_over.load(Ordering::Relaxed) {
                log.write_all(b"one more line\n").unwrap();
            }
        });
        has_written.recv().expect("the server could not write");
        let refused = refusal_while_it_grows(path);
        is_over.store(true, Ordering::Relaxed);
        refused.unwrap()
    });
    assert!(refused.ends_with("shop.log: it changed while it was packed"), "{refused}");
    assert_eq!(folder.names(), ["shop.log"]);
}

#[test]
fn neutral_a_file_already_there_is_not_touched() {
    let folder = TestFolder::new("pack-neutral");
    let path = folder.write("report.txt", &report());
    let packed = pack(&path, CompressionLevel::DEFAULT).unwrap();
    let before = fs::read(&packed).unwrap();
    folder.write("report.txt", b"changed since");

    let there =
        |path: &Path| format!("{}: there is something of this name already", path.display());
    assert_eq!(refusal(open(&packed)), there(&path));
    assert_eq!(refusal(pack(&path, CompressionLevel::DEFAULT)), there(&packed));
    assert_eq!(fs::read(&path).unwrap(), b"changed since");
    assert!(fs::read(&packed).unwrap() == before);
}

/// The slow one ends after the fast one, whose file stays, whole.
#[test]
fn neutral_two_at_once_on_the_same_file_do_not_mix() {
    let folder = TestFolder::new("pack-at-once");
    let path = folder.write("report.txt", &report());
    let packed: Vec<_> = thread::scope(|scope| {
        let programs = [19, 1, 3, -5].map(|number| {
            let path = &path;
            scope.spawn(move || pack(path, level(number)))
        });
        programs.into_iter().map(|program| program.join().unwrap()).collect()
    });
    assert_eq!(packed.iter().filter(|outcome| outcome.is_ok()).count(), 1);
    assert_eq!(folder.names(), ["report.txt", "report.txt.zst"]);
    fs::remove_file(&path).unwrap();
    open(&folder.join("report.txt.zst")).unwrap();
    assert!(fs::read(&path).unwrap() == report());
}

#[test]
fn inverse_an_empty_file_comes_back_empty() {
    let folder = TestFolder::new("pack-inverse");
    let path = folder.write("empty", b"");
    let packed = pack(&path, CompressionLevel::DEFAULT).unwrap();
    fs::remove_file(&path).unwrap();
    open(&packed).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"");
}

#[test]
fn derived_a_higher_level_makes_a_smaller_file() {
    let folder = TestFolder::new("pack-derived");
    let size_at = |number: i32| {
        let path = folder.write(&format!("level-{number}"), &report());
        fs::metadata(pack(&path, level(number)).unwrap()).unwrap().len()
    };
    let (smallest, usual, fastest) = (size_at(12), size_at(3), size_at(-5));
    assert!(smallest < usual && usual < fastest, "{smallest} {usual} {fastest}");
}
