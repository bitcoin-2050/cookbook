use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_private_line::CallError;

use super::messages::{Answer, Request};
use super::test_folder::TestFolder;
use super::*;

fn get(name: &str) -> Request {
    Request::Get { name: name.to_owned() }
}

/// That of the requests that are written by hand here. `Client::set` draws its own.
const MARK: u64 = 7;

fn set(name: &str, value: &str, seen: u64) -> Request {
    Request::Set { name: name.to_owned(), value: value.to_owned(), seen, mark: MARK }
}

fn entry(name: &str, value: &str, change: u64) -> Entry {
    Entry { name: name.to_owned(), value: value.to_owned(), change, mark: MARK }
}

/// A server that answers, and the keys of two programs.
fn server_in(folder: &TestFolder) -> SocketAddr {
    fs::create_dir_all(folder.0.join("people")).unwrap();
    for name in ["server", "people/web-1"] {
        new_key_files(folder.0.join(name)).unwrap();
    }
    let own_key = folder.0.join("server.secret");
    let people = PeopleInFolder::new(folder.0.join("people")).unwrap();
    let list = Arc::new(Door::new(PURPOSE, OwnKey::from_file(&own_key).unwrap(), people).unwrap());
    let values = Mutex::new(Values::open(&folder.0.join("values")).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let own_list = Arc::clone(&list);
    thread::spawn(move || {
        serve(&listener, &list, move |_, line| {
            line.and_then(|line| answer_all(line, &own_list, &values, |_| ())).ok();
        })
    });
    address
}

fn client_of(folder: &TestFolder, address: SocketAddr) -> Client {
    let caller =
        Caller::new(PURPOSE, OwnKey::from_file(folder.0.join("people/web-1.secret")).unwrap());
    let server = read_person(folder.0.join("server.public")).unwrap();
    Client::new(&address.to_string(), caller, server)
}

/// The way between the programs and the server. When it is silent, what the server says is lost, and nobody is told: so does a server that is
/// frozen, or somebody who holds the cable.
struct Cable {
    address: SocketAddr,
    is_silent: Arc<AtomicBool>,
}

impl Cable {
    fn to(server: SocketAddr) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let is_silent = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&is_silent);
        thread::spawn(move || {
            for caller in listener.incoming() {
                let (mut caller, mut server) =
                    (caller.unwrap(), TcpStream::connect(server).unwrap());
                let (mut to_caller, mut from_server) =
                    (caller.try_clone().unwrap(), server.try_clone().unwrap());
                thread::spawn(move || std::io::copy(&mut caller, &mut server));
                let flag = Arc::clone(&flag);
                thread::spawn(move || {
                    let mut piece = [0; 4096];
                    while let Ok(count @ 1..) = from_server.read(&mut piece) {
                        if !flag.load(Ordering::SeqCst)
                            && to_caller.write_all(&piece[..count]).is_err()
                        {
                            return;
                        }
                    }
                });
            }
        });
        Self { address, is_silent }
    }

    fn be_silent(&self, is_silent: bool) {
        self.is_silent.store(is_silent, Ordering::SeqCst);
    }
}

/// How long it took, and what came of it.
fn timed<T>(work: impl FnOnce() -> T) -> (Duration, T) {
    let start = Instant::now();
    let outcome = work();
    (start.elapsed(), outcome)
}

/// The five seconds that the page promises, and what a computer with other things to do adds to them.
const LONGEST_OF_A_TEST: Duration = Duration::from_secs(8);
/// Many tests make their calls at once, on a slow machine too.
const LONG_ENOUGH_TO_CALL_AGAIN: Duration = Duration::from_secs(60);

#[test]
fn passing_two_programs_share_a_value() {
    let folder = TestFolder::new("passing");
    let address = server_in(&folder);
    let (mut one, mut other) = (client_of(&folder, address), client_of(&folder, address));
    assert_eq!(one.ask(&get("colour")).unwrap(), Answer::Nothing);
    assert_eq!(
        one.ask(&set("colour", "red", 0)).unwrap(),
        Answer::Value(entry("colour", "red", 1))
    );
    assert_eq!(other.ask(&get("colour")).unwrap(), Answer::Value(entry("colour", "red", 1)));
    assert_eq!(other.all().unwrap(), [entry("colour", "red", 1)]);
}

/// The show was cancelled, and its name goes. A web server that has not heard of it does not open it again, and one that has may.
#[test]
fn passing_a_value_that_was_removed_stays_away() {
    let folder = TestFolder::new("removed");
    let address = server_in(&folder);
    let (mut one, mut other) = (client_of(&folder, address), client_of(&folder, address));
    assert_eq!(one.set("show", "open", 0).unwrap().change, 1);
    let removed = other.remove("show", 1).unwrap();
    assert_eq!((removed.value.as_str(), removed.change), ("", 2));
    for seen in [0, 1] {
        let late = one.set("show", "open", seen).unwrap_err().to_string();
        assert_eq!(late, "somebody removed it meanwhile");
    }
    let known = one.get("show").unwrap().unwrap();
    assert!(!is_there(&known));
    assert_eq!(one.set("show", "again", known.change).unwrap().change, 3);
}

/// The answer was lost, and the same question comes again, on another line.
#[test]
fn neutral_the_same_question_twice_makes_one_change() {
    let folder = TestFolder::new("same");
    let address = server_in(&folder);
    let mut client = client_of(&folder, address);
    for _time in 0..2 {
        let answer = client.ask(&set("show", "full", 0)).unwrap();
        assert_eq!(answer, Answer::Value(entry("show", "full", 1)));
        client.line = None;
    }
    for _time in 0..2 {
        let answer = client.ask(&set("show", "", 1)).unwrap();
        assert_eq!(answer, Answer::Value(entry("show", "", 2)));
        client.line = None;
    }
}

/// Two servers sell the last seat at the same moment, and both write `full`: the second one was told that the seat was its own.
#[test]
fn breaking_the_same_word_from_two_programs_is_written_by_one_of_them() {
    let folder = TestFolder::new("same-word");
    let address = server_in(&folder);
    let (mut one, mut other) = (client_of(&folder, address), client_of(&folder, address));
    let open = one.set("show", "one seat left", 0).unwrap().change;
    let sold = one.set("show", "full", open).unwrap();
    let refused = other.set("show", "full", open).map_err(|error| error.to_string());
    assert_eq!(refused, Err("somebody wrote \"full\" meanwhile, and it stays".to_owned()));
    // Two who remove it, too.
    one.remove("show", sold.change).unwrap();
    let refused = other.remove("show", sold.change).map_err(|error| error.to_string());
    assert_eq!(refused, Err("somebody removed it meanwhile".to_owned()));
}

/// Twenty programs want the same seat. One of them has it, whoever comes first.
#[test]
fn derived_of_many_who_write_at_once_one_is_told_that_it_did() {
    let folder = TestFolder::new("many");
    let address = server_in(&folder);
    let mut clients: Vec<Client> = (0..20).map(|_| client_of(&folder, address)).collect();
    for client in &mut clients {
        client.longest_wait = LONG_ENOUGH_TO_CALL_AGAIN;
    }
    let sellers: Vec<_> = clients
        .into_iter()
        .map(|mut client| thread::spawn(move || client.set("seat 12", "sold", 0).is_ok()))
        .collect();
    let sold = sellers.into_iter().map(|seller| seller.join().unwrap());
    assert_eq!(sold.filter(|is_sold| *is_sold).count(), 1);
}

/// Twenty programs that signed at once left no time for the first question of another one: `the other end says nothing any more`.
#[test]
fn derived_the_keys_of_the_day_are_signed_before_the_first_question() {
    let folder = TestFolder::new("signed");
    let client = client_of(&folder, server_in(&folder));
    assert!(client.caller.file_of_the_day().unwrap().exists());
}

/// What the demonstration shows is what the page says.
#[test]
fn breaking_nobody_on_the_way_reads_or_writes_a_value() {
    let lines = demonstration::run().unwrap();
    let outcomes = [
        "full, change 1",
        "somebody wrote \"full\" meanwhile, and it stays",
        "full, change 1",
        "full, change 1, and they read nothing",
        "still full, change 1",
        "open, change 2",
        "another key answers, or a program of another name, or somebody stands in the middle",
        "the other end does not let us in: is our public key in its list, and are the two clocks right?",
    ];
    let shown: Vec<&str> = lines.iter().map(|line| &line[32..]).collect();
    assert_eq!(shown, outcomes);
}

/// The longest names and values that there are, two megabytes of them: the call was cut, and nobody was told why.
#[test]
fn passing_all_the_values_come_whatever_they_take_together() {
    let folder = TestFolder::new("all");
    let mut values = Values::open(&folder.0.join("values")).unwrap();
    let expected: Vec<Entry> = (0..205)
        .map(|number| entry(&format!("{number:0200}"), &"x".repeat(10_000), number + 1))
        .collect();
    for Entry { name, value, .. } in &expected {
        values.answer(set(name, value, 0)).unwrap();
    }
    drop(values);
    let mut client = client_of(&folder, server_in(&folder));
    assert!(client.all().unwrap() == expected);
}

/// `ask … all` printed the values as they came: this one erases the screen.
#[test]
fn breaking_a_value_does_nothing_to_a_terminal() {
    let shown = line_of(&entry("show\u{1b}[2J", "full\r\nopen", 7));
    assert_eq!(shown, "show [2J: full  open, change 7");
}

#[test]
fn breaking_messages_that_lie_are_refused() {
    let refusal = |message: &[u8]| Request::from_bytes(message).unwrap_err().to_string();
    assert_eq!(refusal(b""), "stream \"message\": 1 byte needed, 0 left");
    assert_eq!(refusal(b"\x02\x00"), "the other program speaks version 2, this one 4");
    assert_eq!(refusal(b"\x04\x09"), "no request has the number 9");
    // A name of nine bytes in a message that has two left.
    assert_eq!(refusal(b"\x04\x00\x09ab"), "stream \"message\": 9 bytes needed, 2 left");
    assert_eq!(refusal(b"\x04\x02more"), "stream \"message\": 4 bytes too many");
    let huge = [&b"\x04\x00\xff\xff\xff\xff\x0f"[..], b"ab"].concat();
    assert_eq!(refusal(&huge), "a text of 4294967295 bytes, 200 at most");
    // A billion entries, and not one of them.
    let answer = Answer::from_bytes(b"\x04\x02\x80\x94\xeb\xdc\x03").unwrap_err().to_string();
    assert!(answer.starts_with("stream \"message\": "), "{answer}");
}

/// The words of the server reach the program that asked.
#[test]
fn breaking_a_refusal_is_told_to_the_one_who_asks() {
    let folder = TestFolder::new("refusal");
    let mut client = client_of(&folder, server_in(&folder));
    let error = client.ask(&set(&"n".repeat(201), "red", 0)).unwrap_err().to_string();
    assert_eq!(error, "a text of 201 bytes, 200 at most");
    client.all().unwrap();
    let mut line = client.line.take().unwrap();
    line.say("ask", b"\x04\x09").unwrap();
    let reason = "no request has the number 9".to_owned();
    assert_eq!(line.hear("answer").unwrap_err(), CallError::Declined(reason));
}

/// The line of the stolen server is open already.
#[test]
fn breaking_a_program_whose_key_was_taken_away_is_kept_out_at_once() {
    let folder = TestFolder::new("stolen");
    let mut client = client_of(&folder, server_in(&folder));
    client.ask(&set("colour", "red", 0)).unwrap();
    fs::remove_file(folder.0.join("people/web-1.public")).unwrap();
    let refused = client.ask(&get("colour")).unwrap_err().to_string();
    assert_eq!(refused, "the other end says no: this program is no longer in the list");
}

/// The call had thirty seconds to begin, twice, and a whole page of a site waited for them.
#[test]
fn breaking_a_server_that_is_frozen_keeps_nobody_waiting() {
    let folder = TestFolder::new("frozen");
    let cable = Cable::to(server_in(&folder));
    let mut client = client_of(&folder, cable.address);
    let silence = "the other end says nothing any more";
    cable.be_silent(true);
    let (time, outcome) = timed(|| client.get("colour").map_err(|error| error.to_string()));
    assert_eq!(outcome, Err(silence.to_owned()));
    assert!(time < LONGEST_OF_A_TEST, "{time:?}");

    // On a line that is open, too.
    cable.be_silent(false);
    assert_eq!(client.get("colour").unwrap(), None);
    cable.be_silent(true);
    let (time, outcome) =
        timed(|| client.set("colour", "red", 0).map_err(|error| error.to_string()));
    let unknown = format!("{silence}. It was written, or not: read it before you write again");
    assert_eq!(outcome, Err(unknown));
    assert!(time < LONGEST_OF_A_TEST, "{time:?}");

    // And when the program leaves.
    cable.be_silent(false);
    client.get("colour").unwrap();
    cable.be_silent(true);
    let (time, ()) = timed(|| drop(client));
    assert!(time < Duration::from_secs(4), "{time:?}");
}

/// Web-1 writes, and the answer is lost on the way. Web-2 reads this value and writes another one. When web-1 asks again by itself, it does not
/// take away what web-2 wrote.
#[test]
fn breaking_a_lost_answer_never_costs_the_value_of_another() {
    let folder = TestFolder::new("lost");
    let server = server_in(&folder);
    let cable = Cable::to(server);
    let (mut web_1, mut web_2) = (client_of(&folder, cable.address), client_of(&folder, server));
    web_1.longest_wait = LONG_ENOUGH_TO_CALL_AGAIN;
    assert_eq!(web_1.get("show").unwrap(), None);
    cable.be_silent(true);
    let asking =
        thread::spawn(move || web_1.set("show", "full", 0).map_err(|error| error.to_string()));
    let seen = (0..200).find_map(|_| {
        thread::sleep(Duration::from_millis(5));
        web_2.get("show").unwrap()
    });
    let cancelled = web_2.set("show", "cancelled", seen.unwrap().change).unwrap();
    cable.be_silent(false);
    let told = asking.join().unwrap();
    assert_eq!(told, Err("somebody wrote \"cancelled\" meanwhile, and it stays".to_owned()));
    assert_eq!(web_2.get("show").unwrap(), Some(cancelled));
}

/// The same, when nobody wrote anything meanwhile: the second time changes nothing more.
#[test]
fn neutral_a_lost_answer_is_asked_again_and_one_change_was_made() {
    let folder = TestFolder::new("again");
    let server = server_in(&folder);
    let cable = Cable::to(server);
    let (mut web_1, mut web_2) = (client_of(&folder, cable.address), client_of(&folder, server));
    web_1.longest_wait = LONG_ENOUGH_TO_CALL_AGAIN;
    assert_eq!(web_1.get("show").unwrap(), None);
    cable.be_silent(true);
    let asking = thread::spawn(move || web_1.set("show", "full", 0).unwrap());
    while web_2.get("show").unwrap().is_none() {
        thread::sleep(Duration::from_millis(5));
    }
    cable.be_silent(false);
    let written = asking.join().unwrap();
    assert_eq!((written.value.as_str(), written.change), ("full", 1));
    assert_eq!(web_2.get("show").unwrap(), Some(written));
}

/// Two servers sell the last seat at the same moment: one of them learns that it was sold.
#[test]
fn breaking_who_read_an_older_value_does_not_write_over_the_newer_one() {
    let folder = TestFolder::new("older");
    let address = server_in(&folder);
    let (mut one, mut other) = (client_of(&folder, address), client_of(&folder, address));
    let open = one.set("seat 12", "free", 0).unwrap();
    assert_eq!(other.get("seat 12").unwrap(), Some(open.clone()));
    let sold = one.set("seat 12", "sold to Ana", open.change).unwrap();
    let refused = other.set("seat 12", "sold to Ben", open.change).unwrap_err().to_string();
    assert_eq!(refused, "somebody wrote \"sold to Ana\" meanwhile, and it stays");
    assert_eq!(other.get("seat 12").unwrap(), Some(sold));
    let refused = other.set("seat 13", "free", 7).unwrap_err().to_string();
    assert_eq!(refused, "this value is gone from the server");
}

/// Somebody who may write in this folder made the lock a link to the accounts of the shop: it was emptied once, and is not even opened now.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_place_of_the_lock_is_not_followed() {
    let folder = TestFolder::new("lock");
    fs::write(folder.0.join("accounts"), "the only copy").unwrap();
    std::os::unix::fs::symlink(folder.0.join("accounts"), folder.0.join("values.lock")).unwrap();
    let refusal = Values::open(&folder.0.join("values")).err().unwrap().to_string();
    let expected = "a link, or a folder, is in the place of our file";
    assert_eq!(refusal, format!("{}: {expected}", folder.0.join("values.lock").display()));
    assert_eq!(fs::read(folder.0.join("accounts")).unwrap(), b"the only copy");
}

/// The values are those of a shop. Whoever has given the file other rights keeps them.
#[cfg(unix)]
#[test]
fn derived_the_values_are_for_the_account_of_the_server_alone() {
    use std::os::unix::fs::PermissionsExt;
    let folder = TestFolder::new("rights");
    let file = folder.0.join("values");
    let mut values = Values::open(&file).unwrap();
    let rights = || fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    values.answer(set("colour", "red", 0)).unwrap();
    assert_eq!(rights(), 0o600);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
    values.answer(set("colour", "blue", 1)).unwrap();
    assert_eq!(rights(), 0o640);
}

#[test]
fn breaking_a_damaged_file_and_a_second_server_are_refused() {
    let folder = TestFolder::new("file");
    let file = folder.0.join("values");
    let mut values = Values::open(&file).unwrap();
    values.answer(set("colour", "red", 0)).unwrap();
    let refusal = || Values::open(&file).err().unwrap().to_string();
    assert!(refusal().ends_with("values: another server has it open"));
    drop(values);
    let whole = fs::read(&file).unwrap();
    for position in 0..whole.len() {
        let mut damaged = whole.clone();
        damaged[position] ^= 1;
        fs::write(&file, damaged).unwrap();
        assert!(refusal().ends_with("values: it is damaged, put your last copy back"));
    }
}

#[test]
fn neutral_a_question_changes_nothing() {
    let folder = TestFolder::new("neutral");
    let mut values = Values::open(&folder.0.join("values")).unwrap();
    values.answer(set("colour", "red", 0)).unwrap();
    let all = || Request::List { after: None };
    let before = values.answer(all()).unwrap();
    for request in [get("colour"), get("size"), all()] {
        values.answer(request).unwrap();
    }
    assert_eq!(values.answer(all()).unwrap(), before);
}

#[test]
fn inverse_messages_come_out_as_they_went_in() {
    let long = "x".repeat(10_000);
    let (first, next) =
        (Request::List { after: None }, Request::List { after: Some(String::new()) });
    for request in [get(""), get("é"), set("a", &long, u64::MAX), first, next] {
        assert_eq!(Request::from_bytes(&request.to_bytes().unwrap()).unwrap(), request);
    }
    let entries = vec![entry("a", &long, u64::MAX), entry("", "", 0)];
    for answer in [Answer::Nothing, Answer::Value(entries[0].clone()), Answer::List(entries)] {
        assert_eq!(Answer::from_bytes(&answer.to_bytes().unwrap()).unwrap(), answer);
    }
    assert_eq!(get("colour").to_bytes().unwrap().len(), 9);
}

/// The server stops as in a power cut and starts again: the values are there, and their numbers go on from the last one.
#[test]
fn derived_a_new_start_remembers_the_values() {
    let folder = TestFolder::new("derived");
    let file = folder.0.join("values");
    for (name, value, seen, change) in
        [("size", "large", 0, 1), ("colour", "red", 0, 2), ("size", "small", 1, 3)]
    {
        let mut values = Values::open(&file).unwrap();
        let answer = values.answer(set(name, value, seen)).unwrap();
        assert_eq!(answer, Answer::Value(entry(name, value, change)));
    }
    let mut values = Values::open(&file).unwrap();
    let expected = vec![entry("colour", "red", 2), entry("size", "small", 3)];
    assert_eq!(values.answer(Request::List { after: None }).unwrap(), Answer::List(expected));
}
