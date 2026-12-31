//! What this page tells you to type, played with the programs themselves, and its form with its own script.
#![cfg(unix)]

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;

#[path = "../../zstd/shared/test_folder.rs"]
mod test_folder;
use test_folder::nobody_reads;

/// What the page says when nobody it knows answers.
const NO_ANSWER: &str = "the server does not answer: your message is still here, try again";
/// A date as a transaction writes it.
const IN_2061: &str = "007e5aab";

/// A folder of its own for each test, removed at the end.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let name = format!("consensus-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `form-guard serve`, stopped at the end of the test. Its address is the one that it prints.
struct Form {
    program: Child,
    address: String,
}

impl Form {
    /// `before` is what the shell does before it starts the program: a limit, for example.
    fn start(before: &str, folder: &Path) -> Self {
        let commands = format!("{before} exec \"$0\" serve 0 \"$1\"");
        let mut shell = Command::new("sh");
        shell.args(["-c", &commands, env!("CARGO_BIN_EXE_form-guard")]).arg(folder);
        let mut program = shell.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let mut line = String::new();
        BufReader::new(program.stdout.take().unwrap()).read_line(&mut line).unwrap();
        let address = line.trim().strip_prefix("open ").unwrap().to_owned();
        Self { program, address }
    }
}

impl Drop for Form {
    fn drop(&mut self) {
        self.program.kill().unwrap();
        self.program.wait().unwrap();
    }
}

/// `dated-payment … | head -1 && <send it>`: with a 0, a rent of 2061 would be sent today.
#[test]
fn breaking_a_payment_that_is_too_early_stays_so_when_nobody_reads_it() {
    let place = Place::new("too-early");
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample");
    let mut transaction = fs::read_to_string(sample.join("transaction.hex")).unwrap();
    transaction.truncate(transaction.trim_end().len() - "70000000".len()); // the date is at the end
    let dated = place.0.join("rent.hex");
    fs::write(&dated, transaction + IN_2061).unwrap();
    for output in [Stdio::null(), nobody_reads()] {
        let mut payment = Command::new(env!("CARGO_BIN_EXE_dated-payment"));
        payment.arg("regtest").arg(sample.join("headers.hex")).arg(&dated);
        let ended = payment.stdout(output).stderr(Stdio::piped()).spawn().unwrap();
        assert_eq!(ended.wait_with_output().unwrap().status.code(), Some(1));
    }
}

/// Node.js plays the script of the page, from the version 18 on: the ones before have no `fetch`.
fn has_node() -> bool {
    let asked = Command::new("node").args(["-e", "fetch"]).output();
    let is_here = asked.is_ok_and(|answer| answer.status.success());
    if !is_here {
        eprintln!("Node.js 18 is not here: the script of the page was not played");
    }
    is_here
}

/// What a customer reads after a click on Send, and what is left in the box.
fn customer(address: &str, message: &str) -> (String, String) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut node = Command::new("node");
    node.arg(folder.join("tests/customer.mjs")).arg(folder.join("form-guard/page.html"));
    let played = node.args([address, message]).output().unwrap();
    assert!(played.status.success(), "{}", String::from_utf8_lossy(&played.stderr));
    let printed = String::from_utf8(played.stdout).unwrap();
    let (said, left) = printed.split_once('\n').unwrap();
    (said.to_owned(), left.trim_end().to_owned())
}

fn read(said: &str, left: &str) -> (String, String) {
    (said.to_owned(), left.to_owned())
}

/// A web server whose form is stopped: it has an error of its own to show, in code.
fn nginx_without_its_form() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/", listener.local_addr().unwrap());
    thread::spawn(move || {
        for client in listener.incoming() {
            let mut client = client.unwrap();
            let page = "<html>\r\n<head><title>502 Bad Gateway</title></head>\r\n</html>\r\n";
            let length = page.len();
            write!(client, "HTTP/1.1 502 Bad Gateway\r\nContent-Type: text/html\r\n").unwrap();
            write!(client, "Content-Length: {length}\r\nConnection: close\r\n\r\n{page}").unwrap();
            client.shutdown(Shutdown::Write).unwrap();
            client.read_to_end(&mut Vec::new()).ok(); // it may leave without a word
        }
    });
    address
}

#[test]
fn breaking_a_customer_reads_a_sentence_whatever_goes_wrong() {
    if !has_node() {
        return;
    }
    assert_eq!(customer(&nginx_without_its_form(), "hello"), read(NO_ANSWER, "hello"));

    let place = Place::new("sentence");
    let messages = place.0.join("messages");
    let form = Form::start("", &messages);
    fs::remove_dir_all(&messages).unwrap();
    let not_kept = "your message could not be kept here: try again in a few minutes";
    assert_eq!(customer(&form.address, "hello"), read(not_kept, "hello"));
    let address = form.address.clone();
    drop(form);
    assert_eq!(customer(&address, "hello"), read(NO_ANSWER, "hello"));
}

/// Once it is sent, the box is empty: a second click does not send it again.
#[test]
fn passing_a_customer_writes_and_the_message_is_a_file() {
    if !has_node() {
        return;
    }
    let place = Place::new("sent");
    let form = Form::start("", &place.0);
    let told = customer(&form.address, "Are you open on Sunday?");
    assert_eq!(told, read("thank you, it is sent", ""));
    assert_eq!(customer(&form.address, " \t "), read("write something first", ""));
    let kept: Vec<PathBuf> =
        fs::read_dir(&place.0).unwrap().map(|file| file.unwrap().path()).collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(fs::read_to_string(&kept[0]).unwrap(), "Are you open on Sunday?");
}

/// The system refuses a file larger than a few kilobytes here, as a full disk does. A short message passes, a long one is told, and leaves
/// nothing.
#[test]
fn breaking_a_full_disk_keeps_no_half_of_a_message() {
    let place = Place::new("full");
    let form = Form::start("trap '' XFSZ; ulimit -f 4;", &place.0);
    let server = form.address.trim_start_matches("http://").trim_end_matches('/').to_owned();
    let send = |message: &str| {
        let mut program = Command::new(env!("CARGO_BIN_EXE_form-guard"));
        let ended = program.args(["send", &server, message]).output().unwrap();
        (ended.status.code(), String::from_utf8(ended.stderr).unwrap())
    };
    let words = "form-guard: your message could not be kept here: try again in a few minutes\n";
    assert_eq!(send(&"a".repeat(9_000)), (Some(1), words.to_owned()));
    assert_eq!(fs::read_dir(&place.0).unwrap().count(), 0);
    assert_eq!(send("short").0, Some(0));
    assert_eq!(fs::read_dir(&place.0).unwrap().count(), 1);
}

/// The commands of the page, one after the other, then those of somebody who shows the same payment again.
#[test]
fn breaking_the_same_payment_is_not_received_twice() {
    let place = Place::new("paid");
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample");
    let sample = |name: &str| sample.join(name).to_str().unwrap().to_owned();
    let played = |words: &[&str]| {
        let mut program = Command::new(env!("CARGO_BIN_EXE_was-i-paid"));
        let ended = program.args(words).current_dir(&place.0).output().unwrap();
        let said = String::from_utf8([ended.stdout, ended.stderr].concat()).unwrap();
        (ended.status.code(), said)
    };
    let txid = fs::read_to_string(sample("transaction.txid")).unwrap();
    let blocks = sample("blocks.hex");
    let proved = played(&["prove", &blocks, txid.trim(), "proof.json"]);
    assert_eq!(proved, (Some(0), format!("proof.json proves {}\n", txid.trim())));
    let again = played(&["prove", &blocks, txid.trim(), "proof.json"]);
    assert_eq!(again, (Some(1), "was-i-paid: proof.json: it is there already\n".to_owned()));

    let (headers, transaction) = (sample("headers.hex"), sample("transaction.hex"));
    let address = "bcrt1qjy4eldg62rj0sdh42sykakh0hw9u06wcdycesa";
    let check = ["check", "regtest", &headers, &transaction, "proof.json", address, "counted.txt"];
    // For a car: too early, and nothing is counted.
    let early = played(&[check.as_slice(), &["11"]].concat());
    let words =
        "was-i-paid: 1.25000000 under 10 blocks: not counted yet, look again when it is under 11\n";
    assert_eq!(early, (Some(1), words.to_owned()));
    assert!(!place.0.join("counted.txt").exists());
    let received = format!("{address} received 1.25000000 under 10 blocks\n");
    assert_eq!(played(&[check.as_slice(), &["10"]].concat()), (Some(0), received));
    let words = "was-i-paid: counted.txt, line 1: this payment was counted already\n";
    assert_eq!(played(&check), (Some(1), words.to_owned()));
}
