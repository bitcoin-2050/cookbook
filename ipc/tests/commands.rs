//! The programs as they are called: what they leave behind, and what they write in a log that others write too.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixDatagram;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

#[path = "../shared/test_folder.rs"]
mod test_folder;
use test_folder::make_folder_of_ours;

const FEW_AT_A_TIME: &str = env!("CARGO_BIN_EXE_few-at-a-time");
const ASK_TABLE: &str = env!("CARGO_BIN_EXE_ask-table");

/// A folder of its own for each test, removed at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(test: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("ipc-{}-{test}", std::process::id()));
        make_folder_of_ours(&folder);
        Self(folder)
    }

    fn call(&self, program: &str, words: &[&str]) -> Output {
        Command::new(program).args(words).current_dir(&self.0).output().unwrap()
    }

    fn names(&self) -> Vec<String> {
        let names = fs::read_dir(&self.0).unwrap();
        names.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn said(output: &Output) -> &str {
    assert_eq!(output.status.code(), Some(1));
    std::str::from_utf8(&output.stderr).unwrap()
}

/// A word written wrong, a file that is not there: whoever corrects it and starts again finds the folder as it was.
#[test]
fn breaking_a_service_that_does_not_start_leaves_nothing_behind() {
    let folder = Folder::new("nothing");
    let refused = folder.call(FEW_AT_A_TIME, &["serve", "places.sock", "video=0"]);
    assert_eq!(said(&refused), "few-at-a-time: video=0: say it as video=3\n");
    let refused = folder.call(ASK_TABLE, &["serve", "table.sock", "nothing.csv"]);
    let expected = "ask-table: nothing.csv: No such file or directory (os error 2)\n";
    assert_eq!(said(&refused), expected);
    assert_eq!(folder.names(), [""; 0]);
}

/// The log of a shop is read again every ten seconds, all day long: if it was there twice each time, the memory would be the double for ever.
#[test]
fn derived_a_log_that_gets_longer_is_in_memory_once() {
    let folder = Folder::new("memory");
    let log = folder.0.join("shop.log");
    let line = |number: usize| format!("{number:09} {}\n", "GET /products/76 ".repeat(8));
    fs::write(&log, (0..300_000).map(line).collect::<String>()).unwrap(); // 44 MB
    let mut command = Command::new(ASK_TABLE);
    command.args(["serve", "table.sock", "shop.log"]).current_dir(&folder.0);
    let mut table = Running(command.stdout(Stdio::piped()).spawn().unwrap());
    let mut said = BufReader::new(table.0.stdout.take().unwrap()).lines();
    assert_eq!(said.next().unwrap().unwrap(), "shop.log: 300000 lines in memory");
    let at_rest = kilobytes_of(&table.0);
    for more in 1..=2 {
        let mut file = fs::File::options().append(true).open(&log).unwrap();
        file.write_all(line(more).as_bytes()).unwrap();
        assert_eq!(said.next().unwrap().unwrap(), format!("read again: {} lines", 300_000 + more));
    }
    let now = kilobytes_of(&table.0);
    assert!(now < at_rest * 3 / 2, "{at_rest} KB, then {now} KB");
}

/// Stopped when this goes.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill().and_then(|()| self.0.wait()); // it may have ended by itself
    }
}

fn kilobytes_of(program: &Child) -> u64 {
    let asked = Command::new("ps").args(["-o", "rss=", "-p", &program.id().to_string()]).output();
    String::from_utf8(asked.unwrap().stdout).unwrap().trim().parse().unwrap()
}

/// Ten programs write their trouble in `/srv/films/log`. Each line is written in one piece, so none is in the middle of another.
#[test]
fn derived_a_trouble_is_written_in_one_piece() {
    let folder = Folder::new("one-piece");
    let (log, written) = UnixDatagram::pair().unwrap(); // it keeps each piece apart
    let mut command = Command::new(FEW_AT_A_TIME);
    command.args(["serve", "places.sock", "video=0"]).current_dir(Path::new(&folder.0));
    command.stderr(Stdio::from(OwnedFd::from(written)));
    assert_eq!(command.status().unwrap().code(), Some(1));
    let mut piece = [0; 200];
    let length = log.recv(&mut piece).unwrap();
    assert_eq!(&piece[..length], b"few-at-a-time: video=0: say it as video=3\n");
}
