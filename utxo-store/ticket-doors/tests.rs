use std::io::{Read, Write};
use std::net::TcpListener;
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_private_line::{CallError, Caller, Person};

use super::hall::{Answer, Scan};
#[cfg(unix)]
use super::test_folder::while_no_file_can_be_added;
use super::test_folder::{TestFolder, lose_the_last_steps, see_each_damage};
#[cfg(unix)]
use super::things::NotDone;
use super::*;

const TICKET: &str = "K7QM3F0T";

fn hall_of(folder: &TestFolder) -> Hall {
    Hall::open(&folder.0.join("inside"), include_str!("tickets.txt")).unwrap()
}

/// Each scan of a door has its own number.
fn scan(number: u8) -> Scan {
    [number; 16]
}

fn already(for_seconds: u64, by: &str) -> Answer {
    Answer::AlreadyInside { for_seconds, by: by.to_owned() }
}

/// A hall that answers, with the keys of its doors.
struct Evening {
    folder: TestFolder,
    address: SocketAddr,
    log: Arc<Mutex<Vec<String>>>,
}

impl Evening {
    fn new(test: &str) -> Self {
        let folder = TestFolder::new(test);
        fs::create_dir_all(folder.0.join("doors")).unwrap();
        for name in ["hall", "doors/north", "doors/south", "stranger"] {
            new_key_files(folder.0.join(name)).unwrap();
        }
        let own_key = folder.0.join("hall.secret");
        let people = PeopleInFolder::new(folder.0.join("doors")).unwrap();
        let list =
            Arc::new(Door::new(PURPOSE, OwnKey::from_file(&own_key).unwrap(), people).unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (hall, log) = (hall_of(&folder), Arc::new(Mutex::new(Vec::new())));
        let (own_list, own_log) = (Arc::clone(&list), Arc::clone(&log));
        thread::spawn(move || {
            serve(&listener, &list, move |_, line| {
                let write = |line: &str| own_log.lock().unwrap().push(line.to_owned());
                line.and_then(|line| answer_door(line, &own_list, &hall, write)).ok();
            })
        });
        Self { folder, address, log }
    }

    fn door(&self, name: &str) -> Scanner {
        self.door_through(name, self.address)
    }

    /// `address` is that of the hall, or of the Wi-Fi on the way.
    fn door_through(&self, name: &str, address: SocketAddr) -> Scanner {
        let caller = Caller::new(
            PURPOSE,
            OwnKey::from_file(self.folder.0.join(format!("{name}.secret"))).unwrap(),
        );
        let unanswered =
            Things::open_or_make(&self.folder.0.join(format!("{name}-scans")), UNANSWERED);
        Scanner::new(&address.to_string(), caller, self.hall(), unanswered.unwrap())
    }

    fn hall(&self) -> Person {
        read_person(self.folder.0.join("hall.public")).unwrap()
    }
}

fn said(door: &mut Scanner, order: Order, ticket: &str) -> (bool, String) {
    let verdict = door.ask(order, ticket).unwrap();
    (verdict.opens, verdict.text)
}

#[test]
fn passing_a_ticket_opens_one_door_once() {
    let evening = Evening::new("passing");
    let (mut north, mut south) = (evening.door("doors/north"), evening.door("doors/south"));
    assert_eq!(said(&mut north, Order::Enter, TICKET), (true, "welcome".to_owned()));
    let (opens, text) = said(&mut south, Order::Enter, TICKET);
    assert!(!opens && text.ends_with("seconds, by the door north"), "{text}");
    assert_eq!(said(&mut south, Order::List, ""), (true, "1 inside: K7QM3F0T".to_owned()));
    assert_eq!(evening.log.lock().unwrap()[0], "north: enter welcome");
}

/// Fifty doors, one copied ticket.
#[test]
fn passing_of_fifty_doors_at_once_one_opens() {
    let folder = TestFolder::new("fifty");
    let hall = hall_of(&folder);
    let answers: Vec<Answer> = thread::scope(|scope| {
        let enter = |number| hall.enter(TICKET, "north", scan(number), 0).unwrap();
        let doors: Vec<_> = (0..50).map(|number| scope.spawn(move || enter(number))).collect();
        doors.into_iter().map(|door| door.join().unwrap()).collect()
    });
    assert_eq!(answers.iter().filter(|answer| **answer == Answer::Welcome).count(), 1);
}

#[test]
fn breaking_each_refusal_says_why() {
    let evening = Evening::new("refusals");
    let mut north = evening.door("doors/north");
    for ticket in ["COPY", "", "k7qm3f0t", "K7QM3F0T 9XBA52WE"] {
        assert_eq!(said(&mut north, Order::Enter, ticket), (false, "no such ticket".to_owned()));
    }
    assert_eq!(said(&mut north, Order::Leave, TICKET), (false, "not inside".to_owned()));
}

/// Excel, and some editors under Windows, write a mark that nobody sees in front of the first ticket.
#[test]
fn neutral_the_mark_of_a_text_file_is_no_part_of_a_ticket() {
    let folder = TestFolder::new("mark");
    let hall = Hall::open(&folder.0, &format!("\u{feff}{TICKET}\n")).unwrap();
    assert_eq!(hall.enter(TICKET, "north", scan(1), 0).unwrap(), Answer::Welcome);
}

#[test]
fn breaking_a_door_that_nobody_knows_is_refused() {
    let evening = Evening::new("stranger");
    let refused = evening.door("stranger").ask(Order::Enter, TICKET);
    assert_eq!(refused, Err(CallError::Refused.into()));
    let inside = said(&mut evening.door("doors/north"), Order::List, "");
    assert_eq!(inside, (true, "0 inside: ".to_owned()));
}

/// The line of the stolen scanner is open already.
#[test]
fn breaking_a_stolen_scanner_is_kept_out_at_once() {
    let evening = Evening::new("stolen");
    let mut north = evening.door("doors/north");
    assert!(said(&mut north, Order::Enter, TICKET).0);
    fs::remove_file(evening.folder.0.join("doors/north.public")).unwrap();
    let refused = north.ask(Order::Leave, TICKET);
    let reason = "this door is no longer in the list".to_owned();
    assert_eq!(refused, Err(CallError::Declined(reason).into()));
}

/// To scan again would be worth nothing at this door, on the line that was open or on a new one. A hall that is silent is something else.
#[test]
fn breaking_a_door_out_of_the_list_sends_people_to_another_one() {
    let evening = Evening::new("off");
    let mut north = evening.door("doors/north");
    assert_eq!(words_for(north.ask(Order::Enter, TICKET)), "welcome");
    let again = words_for(north.ask(Order::Enter, TICKET));
    assert!(again.starts_with("NO, already inside for "), "{again}");
    fs::remove_file(evening.folder.0.join("doors/north.public")).unwrap();
    for _ in 0..2 {
        let told = words_for(north.ask(Order::Leave, TICKET));
        assert!(told.starts_with("THIS DOOR IS OFF, go to another one: "), "{told}");
    }
    let told = words_for(Err(CallError::Declined("the disk is full".to_owned()).into()));
    assert_eq!(told, "NO ANSWER, scan it again here: the other end says no: the disk is full");
    let told = words_for(Err(CallError::Silence.into()));
    assert!(told.starts_with("NO ANSWER, scan it again here: "), "{told}");
}

/// What the demonstration shows is what the page says.
#[test]
fn breaking_nobody_on_the_way_opens_a_door() {
    let lines = demonstration::run().unwrap();
    let ends = [
        "welcome",
        "already inside",
        "welcome, and they read nothing",
        "the door stays closed",
        "0 let in",
        "another key answers, or a program of another name, or somebody stands in the middle",
        "are the two clocks right?",
    ];
    assert_eq!(lines.len(), ends.len(), "{lines:#?}");
    for (line, end) in lines.iter().zip(ends) {
        assert!(line.ends_with(end), "{line}");
    }
}

#[test]
fn breaking_a_damaged_folder_says_what_to_do() {
    let folder = TestFolder::new("damaged");
    let hall = hall_of(&folder);
    for turn in 0..50 {
        hall.enter(TICKET, "north", scan(turn), 0).unwrap();
        hall.leave(TICKET, scan(turn)).unwrap();
    }
    drop(hall);
    let inside = folder.0.join("inside");
    lose_the_last_steps(&inside);
    let error = Hall::open(&inside, TICKET).err().unwrap();
    let told = what_to_do("inside", &error);
    assert!(told.contains("Run `ticket-doors go-back inside`"), "{told}");
    drop(Things::open_before_the_damage(&inside, KEPT).unwrap());
    assert!(hall_of(&folder).list().unwrap().len() <= 1);
}

#[test]
fn breaking_each_file_that_is_damaged_is_told() {
    let folder = TestFolder::new("each-damage");
    let hall = hall_of(&folder);
    hall.enter(TICKET, "north", scan(1), 0).unwrap();
    drop(hall);
    let ways_out =
        ["Nothing was changed. Put back", "Nothing was changed. Run `ticket-doors go-back"];
    see_each_damage(&folder.0.join("inside"), 1, &ways_out, |copy| {
        let hall = Hall::open(copy, TICKET).map_err(|error| what_to_do("inside", &error))?;
        Ok(hall.list().unwrap().len().try_into().unwrap())
    });
}

/// The program stops without a word, as in a power cut, and starts again.
#[test]
fn neutral_a_new_start_forgets_nobody() {
    let folder = TestFolder::new("neutral");
    assert_eq!(hall_of(&folder).enter(TICKET, "north", scan(1), 50).unwrap(), Answer::Welcome);
    let again = hall_of(&folder).enter(TICKET, "south", scan(2), 60).unwrap();
    assert_eq!(again, already(10, "north"));
}

/// The hall let her in, and the answer was lost on the way: the door asks again with the same number.
#[test]
fn neutral_a_scan_asked_twice_is_one_person() {
    let folder = TestFolder::new("twice");
    let hall = hall_of(&folder);
    assert_eq!(hall.enter(TICKET, "north", scan(1), 50).unwrap(), Answer::Welcome);
    assert_eq!(hall.enter(TICKET, "north", scan(1), 55).unwrap(), Answer::Welcome);
    assert_eq!(hall.enter(TICKET, "north", scan(2), 60).unwrap(), already(10, "north"));
    assert_eq!(hall.list().unwrap(), [TICKET]);
    // The same on the way out.
    assert_eq!(hall.leave(TICKET, scan(3)).unwrap(), Answer::Goodbye);
    assert_eq!(hall.leave(TICKET, scan(3)).unwrap(), Answer::Goodbye);
    assert_eq!(hall.leave(TICKET, scan(4)).unwrap(), Answer::NotInside);
    assert!(hall.list().unwrap().is_empty());
}

#[test]
fn inverse_who_leaves_may_come_back() {
    let folder = TestFolder::new("inverse");
    let hall = hall_of(&folder);
    for turn in 0..3 {
        assert_eq!(hall.enter(TICKET, "north", scan(turn), 0).unwrap(), Answer::Welcome);
        assert_eq!(hall.leave(TICKET, scan(10 + turn)).unwrap(), Answer::Goodbye);
    }
    assert_eq!(hall.leave(TICKET, scan(20)).unwrap(), Answer::NotInside);
}

/// A Wi-Fi that carries the calls of the doors, each after a while. It loses that many of the next answers of the hall, and the call with
/// each.
fn wifi_to(hall: SocketAddr, answers_to_lose: &Arc<Mutex<usize>>, delay: Duration) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let answers_to_lose = Arc::clone(answers_to_lose);
    thread::spawn(move || {
        for door in listener.incoming() {
            thread::sleep(delay);
            let (door, hall) = (door.unwrap(), TcpStream::connect(hall).unwrap());
            let (mut from_door, mut to_hall) =
                (door.try_clone().unwrap(), hall.try_clone().unwrap());
            thread::spawn(move || io::copy(&mut from_door, &mut to_hall));
            let answers_to_lose = Arc::clone(&answers_to_lose);
            thread::spawn(move || carry_answers(hall, door, &answers_to_lose));
        }
    });
    address
}

/// Whether this answer is lost.
fn lose_one(left: &mut usize) -> bool {
    let is_lost = *left > 0;
    *left = left.saturating_sub(1);
    is_lost
}

fn carry_answers(mut hall: TcpStream, mut door: TcpStream, answers_to_lose: &Mutex<usize>) {
    let mut piece = [0; 4096];
    while let Ok(count @ 1..) = hall.read(&mut piece) {
        // In one step: the test may say meanwhile that there is none left to lose, and one less than none is the largest number.
        if lose_one(&mut answers_to_lose.lock().unwrap()) {
            hall.shutdown(Shutdown::Both).unwrap();
            door.shutdown(Shutdown::Both).unwrap();
            return;
        }
        door.write_all(&piece[..count]).unwrap();
    }
}

/// The hall let her in, and its answer is lost with the line: the door calls again by itself, and she is welcome.
#[test]
fn derived_a_line_that_falls_refuses_nobody() {
    let evening = Evening::new("falls");
    let answers_to_lose = Arc::new(Mutex::new(0));
    let wifi = wifi_to(evening.address, &answers_to_lose, Duration::ZERO);
    let mut north = evening.door_through("doors/north", wifi);
    assert_eq!(said(&mut north, Order::List, "").1, "0 inside: ");
    *answers_to_lose.lock().unwrap() = 1;
    assert_eq!(said(&mut north, Order::Enter, TICKET), (true, "welcome".to_owned()));
    assert_eq!(said(&mut north, Order::List, "").1, "1 inside: K7QM3F0T");
    let entries = evening.log.lock().unwrap().iter().filter(|line| line.contains("enter")).count();
    assert_eq!(entries, 2, "the hall was asked twice");
}

/// The answer is lost, the Wi-Fi stays off, and the program of the door starts again meanwhile. She is still at the door, and a copy of her
/// ticket comes after her.
#[test]
fn derived_an_answer_that_was_lost_is_given_later() {
    let evening = Evening::new("later");
    let answers_to_lose = Arc::new(Mutex::new(0));
    let wifi = wifi_to(evening.address, &answers_to_lose, Duration::ZERO);
    for (order, answer) in [(Order::Enter, "welcome"), (Order::Leave, "goodbye")] {
        let mut north = evening.door_through("doors/north", wifi);
        said(&mut north, Order::List, "");
        *answers_to_lose.lock().unwrap() = usize::MAX;
        assert!(north.ask(order, TICKET).is_err());
        drop(north);
        let mut north = evening.door_through("doors/north", wifi);
        assert!(north.ask(order, TICKET).is_err());
        *answers_to_lose.lock().unwrap() = 0;
        assert_eq!(said(&mut north, order, TICKET), (true, answer.to_owned()));
        // The same ticket once more is somebody else.
        assert!(!said(&mut north, order, TICKET).0);
    }
}

/// Somebody on the Wi-Fi holds an exit back, and lets it go when nobody waits for it any more: she would be out for the hall, and a copy of
/// her ticket could enter.
#[test]
fn breaking_a_scan_that_was_held_back_is_not_done() {
    let evening = Evening::new("held");
    assert!(said(&mut evening.door("doors/north"), Order::Enter, TICKET).0);
    let caller = Caller::new(
        PURPOSE,
        OwnKey::from_file(evening.folder.0.join("doors/south.secret")).unwrap(),
    );
    let leave = |held_for: Duration| {
        let mut line = caller.call(&evening.address.to_string(), &evening.hall()).unwrap();
        let the_door_waits: u64 = 1_000;
        let request = [&scan(7)[..], &the_door_waits.to_be_bytes(), TICKET.as_bytes()].concat();
        thread::sleep(held_for);
        line.say("leave", &request).unwrap();
        line.hear_any()
    };
    assert_eq!(leave(Duration::from_millis(1_100)), Err(CallError::HungUp));
    assert_eq!(said(&mut evening.door("doors/north"), Order::List, "").1, "1 inside: K7QM3F0T");
    assert_eq!(leave(Duration::ZERO), Ok(("yes".to_owned(), b"goodbye".to_vec())));
}

/// The first person at the door waited for it.
#[test]
fn derived_the_keys_of_the_day_are_signed_before_the_first_scan() {
    let evening = Evening::new("signed");
    let _north = evening.door("doors/north");
    let own_key = OwnKey::from_file(evening.folder.0.join("doors/north.secret")).unwrap();
    let file = Caller::new(PURPOSE, own_key).file_of_the_day().unwrap();
    assert!(file.exists());
}

/// A call takes longer than a person waits. It goes on by itself, and serves the next scan.
#[test]
fn breaking_nobody_waits_longer_than_the_patience_of_the_door() {
    let evening = Evening::new("slow-call");
    let wifi = wifi_to(evening.address, &Arc::default(), Duration::from_millis(1_500));
    let mut north = evening.door_through("doors/north", wifi);
    north.patience = Duration::from_millis(200);
    let start = Instant::now();
    assert_eq!(north.ask(Order::Enter, TICKET), Err(CallError::Silence.into()));
    assert!(start.elapsed() < Duration::from_millis(1_000), "{:?}", start.elapsed());
    let answered = loop {
        match north.ask(Order::Enter, TICKET) {
            Err(NoAnswer::Call(CallError::Silence)) => {}
            answered => break answered.unwrap(),
        }
    };
    assert_eq!((answered.opens, answered.text.as_str()), (true, "welcome"));
}

/// The disk of the hall fails, then it is right again. The door that asks next has its answer, and who was let in is still there.
#[cfg(unix)]
#[test]
fn breaking_a_disk_that_fails_closes_the_hall_for_an_instant_only() {
    let folder = TestFolder::new("fails");
    // Longer than those of a hall, for the crate to need its next file soon.
    let tickets: Vec<String> = (0..3_000).map(|number| format!("{number:0>9900}")).collect();
    let hall = Hall::open(&folder.0, &tickets.join("\n")).unwrap();
    let mut welcome = Vec::new();
    let is_done = while_no_file_can_be_added(&folder.0, || {
        for ticket in &tickets {
            match hall.enter(ticket, "north", scan(1), 50) {
                Ok(answer) => assert_eq!(answer, Answer::Welcome),
                Err(error) => {
                    assert!(matches!(error, NotDone::Failed(_)), "{error}");
                    return;
                }
            }
            welcome.push(ticket.clone());
        }
    });
    if !is_done {
        return;
    }
    let refused = &tickets[welcome.len()];
    // The door kept the number of its scan, and asks again.
    assert_eq!(hall.enter(refused, "north", scan(1), 55).unwrap(), Answer::Welcome);
    let copy = hall.enter(refused, "south", scan(2), 60).unwrap();
    assert!(matches!(copy, Answer::AlreadyInside { by, .. } if by == "north"));
    welcome.push(refused.clone());
    assert_eq!(hall.list().unwrap(), welcome);
}
