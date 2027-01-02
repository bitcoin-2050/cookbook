use std::io::Read;
use std::net::Shutdown;

#[cfg(unix)]
use super::seats::decide;
#[cfg(unix)]
use super::test_folder::while_no_file_can_be_added;
use super::test_folder::{TestFolder, lose_the_last_steps, see_each_damage};
use super::things::{KeptOpen, NotDone, Thing, key_of};
use super::*;

fn office_at(folder: &TestFolder, seats: &[&str]) -> BoxOffice {
    let seats = seats.iter().map(|seat| (*seat).to_owned()).collect();
    BoxOffice::open(&folder.0, seats, MOST_AT_ONCE).unwrap()
}

/// The thread that has the folder ends once its box office is gone: the folder is then free.
fn sales_after(office: BoxOffice, folder: &TestFolder) -> Vec<(u64, String)> {
    drop(office);
    sales_in(&folder.0).unwrap()
}

/// What a client reads after it sent this, whole or not.
fn ask(office: &BoxOffice, request: &str, patience: Duration) -> io::Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let mut client = TcpStream::connect(listener.local_addr()?)?;
    let (server_side, _) = listener.accept()?;
    client.write_all(request.as_bytes())?;
    answer(&server_side, office, patience)?;
    drop(server_side);
    let mut text = String::new();
    client.read_to_string(&mut text)?;
    Ok(text)
}

fn order(seat: &str, buyer: &str) -> String {
    format!("POST /buy/{seat} HTTP/1.1\r\nContent-Length: {}\r\n\r\n{buyer}", buyer.len())
}

/// Fifty people for each of four seats, all at once.
#[test]
fn passing_each_seat_is_sold_once_whoever_comes_together() {
    let folder = TestFolder::new("passing");
    let office = office_at(&folder, &["A1", "A2", "A3", "A4"]);
    let answers: Vec<Answer> = thread::scope(|scope| {
        let people: Vec<_> = (0..200)
            .map(|person| {
                let office = &office;
                scope.spawn(move || office.buy(&format!("A{}", 1 + person % 4), "someone"))
            })
            .collect();
        people.into_iter().map(|person| person.join().unwrap()).collect()
    });
    assert_eq!(answers.iter().filter(|answer| **answer == Answer::Taken).count(), 196);
    assert_eq!(sales_after(office, &folder).len(), 4);
}

#[test]
fn breaking_each_refusal_has_its_words() {
    let folder = TestFolder::new("breaking");
    let office = office_at(&folder, &["A1"]);
    assert_eq!(office.buy("A1", "ana"), Answer::Sold { sale: 1 });
    assert_eq!(office.buy("A1", "jean"), Answer::Taken);
    assert_eq!(office.buy("Z9", "jean"), Answer::NoSuchSeat);
    let taken = ask(&office, &order("A1", "jean"), PATIENCE).unwrap();
    assert!(taken.starts_with("HTTP/1.1 409 ") && taken.ends_with("\r\n\r\nA1 is taken\n"));
    let too_long = "a".repeat(501);
    let two_lines = "ana\n2 A2 jean";
    for request in [
        "GET / HTTP/1.1\r\n\r\n",
        &order("A1", ""),
        &order("A1", "  "),
        &order("A1", &too_long),
        &order("A1", two_lines),
        "\r\n\r\n",
    ] {
        let answer = ask(&office, request, PATIENCE).unwrap();
        assert!(answer.starts_with("HTTP/1.1 404 "), "{request}: {answer}");
    }
}

/// What the server answers to a client that sends this and nothing more, or the error that it had, and what is sold then.
fn sold_after(office: &BoxOffice, request: &str) -> (String, Vec<Sale>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (server_side, _) = listener.accept().unwrap();
    client.write_all(request.as_bytes()).unwrap();
    client.shutdown(Shutdown::Write).unwrap();
    let left = answer(&server_side, office, PATIENCE).err().map(|error| error.kind());
    drop(server_side);
    let mut told = left.map(|kind| format!("{kind:?}")).unwrap_or_default();
    client.read_to_string(&mut told).unwrap();
    (told, office.sales().unwrap())
}

/// The connection of the site falls in the middle of a name: `ana@exa` is nobody, and the seat stays free.
#[test]
fn breaking_a_request_that_was_cut_sells_nothing() {
    let folder = TestFolder::new("cut");
    let (office, whole) = (office_at(&folder, &["A1"]), order("A1", "ana@example.org"));
    for end in 0..whole.len() {
        let expected = ("UnexpectedEof".to_owned(), Vec::new());
        assert_eq!(sold_after(&office, &whole[..end]), expected, "{}", &whole[..end]);
    }
    assert_eq!(sold_after(&office, &whole).1, [(1, "A1 ana@example.org".to_owned())]);
}

/// A long cookie of the site, or two lengths: nobody takes the rest of the headers, or half of a name, for the buyer.
#[test]
fn breaking_headers_that_say_no_clear_length_sell_nothing() {
    let folder = TestFolder::new("lengths");
    let office = office_at(&folder, &["A1"]);
    let cookie = format!("Cookie: {}\r\n", "c".repeat(20_000));
    let long = "431 Request Header Fields Too Large\r\n";
    let wrong = "400 Bad Request\r\n";
    for (headers, expected) in [
        (format!("Content-Length: 3\r\n{cookie}"), long),
        (format!("{cookie}Content-Length: 3\r\n"), long),
        ("Content-Length: 3\r\nContent-Length: 2\r\n".to_owned(), wrong),
        ("Content-Length: -3\r\n".to_owned(), wrong),
        ("Transfer-Encoding: gzip\r\n".to_owned(), wrong),
        ("Transfer-Encoding: chunked\r\nContent-Length: 3\r\n".to_owned(), wrong),
        ("Content-Length: 99999\r\n".to_owned(), "413 Content Too Large\r\n"),
    ] {
        let request = format!("POST /buy/A1 HTTP/1.1\r\n{headers}\r\nana");
        let (told, sales) = sold_after(&office, &request);
        assert!(told.starts_with(&format!("HTTP/1.1 {expected}")), "{expected}: {told}");
        assert_eq!(sales, []);
    }
}

/// Closed on a request that is still coming, the connection would be cut, and the site would never read why.
#[test]
fn derived_who_sends_too_much_reads_why_to_the_end() {
    let folder = TestFolder::new("too-much");
    let office = office_at(&folder, &["A1"]);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let much = "c".repeat(1_000_000);
    for (headers, status) in [("Cookie: ", "431 "), ("Content-Length: 1000000\r\n\r\n", "413 ")] {
        thread::scope(|scope| {
            scope.spawn(|| answer(&listener.accept().unwrap().0, &office, PATIENCE));
            let mut client = TcpStream::connect(address).unwrap();
            write!(client, "POST /buy/A1 HTTP/1.1\r\n{headers}{much}").unwrap();
            let mut told = String::new();
            client.read_to_string(&mut told).unwrap();
            assert!(told.starts_with(&format!("HTTP/1.1 {status}")), "{told}");
        });
    }
}

/// Some programs send in pieces what they have not counted. The buyer has the same name, and a piece that is missing sells nothing.
#[test]
fn inverse_a_name_that_comes_in_pieces_is_the_same_name() {
    let folder = TestFolder::new("pieces");
    let office = office_at(&folder, &["A1"]);
    let start = "POST /buy/A1 HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n";
    let whole = format!("{start}4\r\nana@\r\nB;x=1\r\nexample.org\r\n0\r\nX: 1\r\n\r\n");
    for end in start.len()..whole.len() {
        assert_eq!(sold_after(&office, &whole[..end]).1, [], "{}", &whole[..end]);
    }
    for wrong in ["zz\r\nana", "3\r\nanas\r\n0\r\n\r\n", "ffffffffffffffff\r\nana", "\r\n"] {
        let (told, sales) = sold_after(&office, &format!("{start}{wrong}"));
        assert!(told.starts_with("HTTP/1.1 4"), "{wrong}: {told}");
        assert_eq!(sales, []);
    }
    let (told, sales) = sold_after(&office, &whole);
    assert!(told.ends_with("A1 is yours, sale 1\n"), "{told}");
    assert_eq!(sales, [(1, "A1 ana@example.org".to_owned())]);
}

/// It sends its headers letter by letter, for ever: it is let go in time, and another one is served meanwhile.
#[test]
fn breaking_a_slow_client_holds_nobody() {
    let folder = TestFolder::new("slow");
    let office = office_at(&folder, &["A1"]);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut slow = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (server_side, _) = listener.accept().unwrap();
    slow.write_all(b"POST /buy/A1 HTTP/1.1\r\n").unwrap();
    thread::spawn(move || {
        while slow.write_all(b"X").is_ok() {
            thread::sleep(Duration::from_millis(1));
        }
    });
    let patience = Duration::from_millis(300);
    thread::scope(|scope| {
        let start = Instant::now();
        let let_go = scope.spawn(|| answer(&server_side, &office, patience).unwrap_err().kind());
        let served = ask(&office, &order("A1", "ana"), PATIENCE).unwrap();
        assert!(served.ends_with("A1 is yours, sale 1\n"), "{served}");
        let ends = [io::ErrorKind::TimedOut, io::ErrorKind::WouldBlock];
        assert!(ends.contains(&let_go.join().unwrap()));
        assert!((patience..10 * patience).contains(&start.elapsed()));
    });
    drop(server_side);
}

/// Two thousand buyers at once took every file that the program may open: the folder had none left, and half of them read `500` from a disk that was well.
#[test]
fn neutral_no_more_clients_than_places_are_answered_at_once() {
    let places = Arc::new(Places::default());
    let (most, served) = (Mutex::new(0), Mutex::new(0));
    std::thread::scope(|scope| {
        for _ in 0..MOST_CLIENTS_AT_ONCE * 2 {
            scope.spawn(|| {
                let place = Place::wait_for_one(&places);
                let taken = *places.taken.lock().unwrap();
                let mut most = most.lock().unwrap();
                *most = taken.max(*most);
                drop(most);
                std::thread::sleep(Duration::from_millis(5));
                *served.lock().unwrap() += 1;
                drop(place);
            });
        }
    });
    assert!(*most.lock().unwrap() <= MOST_CLIENTS_AT_ONCE);
    assert_eq!(*served.lock().unwrap(), MOST_CLIENTS_AT_ONCE * 2);
    assert_eq!(*places.taken.lock().unwrap(), 0);
}

#[test]
fn breaking_a_damaged_folder_names_the_sales_to_do_again() {
    let folder = TestFolder::new("damaged");
    let seats: Vec<String> = (0..100).map(|seat| format!("S{seat}")).collect();
    let seats: Vec<&str> = seats.iter().map(String::as_str).collect();
    let office = office_at(&folder, &seats);
    for seat in &seats {
        assert!(matches!(office.buy(seat, "ana"), Answer::Sold { .. }));
    }
    assert_eq!(sales_after(office, &folder).len(), 100);
    lose_the_last_steps(&folder.0);
    let error = Things::open(&folder.0, KEPT).err().unwrap();
    let NotOpened::Damaged { last_step, .. } = error else { panic!("{error:?}") };
    let told = what_to_do("hall", &error);
    assert!(told.contains(&format!("sales after number {last_step} cannot be read")), "{told}");
    drop(Things::open_before_the_damage(&folder.0, KEPT).unwrap());
    assert_eq!(sales_in(&folder.0).unwrap().last().unwrap().0, last_step);
}

#[test]
fn breaking_each_file_that_is_damaged_is_told() {
    let folder = TestFolder::new("each-damage");
    let office = office_at(&folder, &["A1", "A2", "A3"]);
    for seat in ["A1", "A2", "A3"] {
        office.buy(seat, "ana");
    }
    assert_eq!(sales_after(office, &folder).len(), 3);
    see_each_damage(&folder.0, 3, &["Nothing was changed. Put back"], |copy| {
        let sold = Things::open(copy, KEPT).map_err(|error| what_to_do("hall", &error))?;
        Ok(sold.count().try_into().unwrap())
    });
}

#[test]
fn neutral_one_who_is_refused_changes_nothing_for_the_others() {
    let folder = TestFolder::new("neutral");
    let office = office_at(&folder, &["A1", "A2"]);
    for (seat, buyer) in [("A1", "ana"), ("A1", "jean"), ("Z9", "jean"), ("A2", "grace")] {
        office.buy(seat, buyer);
    }
    let expected = [(1, "A1 ana".to_owned()), (2, "A2 grace".to_owned())];
    assert_eq!(sales_after(office, &folder), expected);
}

/// The office closes and opens again: what was sold stays sold.
#[test]
fn inverse_a_new_start_remembers_each_sale() {
    let folder = TestFolder::new("inverse");
    assert_eq!(office_at(&folder, &["A1", "A2"]).buy("A1", "ana"), Answer::Sold { sale: 1 });
    let office = office_at(&folder, &["A1", "A2"]);
    assert_eq!(office.buy("A1", "jean"), Answer::Taken);
    assert_eq!(office.buy("A2", "jean"), Answer::Sold { sale: 2 });
}

/// Excel, and some editors under Windows, write a mark that nobody sees in front of the first seat.
#[test]
fn neutral_the_mark_of_a_text_file_is_no_part_of_a_seat() {
    assert_eq!(seats_in("\u{feff}A1\r\nA2\r\n"), seats_in("A1 A2"));
}

/// During the sale, whoever asks for the list has every seat that somebody was told they have.
#[test]
fn passing_the_list_is_there_while_the_sale_goes_on() {
    let folder = TestFolder::new("list");
    let office = office_at(&folder, &["A1", "A2"]);
    let sales = |office: &BoxOffice| ask(office, "GET /sales HTTP/1.1\r\n\r\n", PATIENCE).unwrap();
    assert!(sales(&office).ends_with("Content-Length: 0\r\nConnection: close\r\n\r\n"));
    office.buy("A2", "ana");
    office.buy("A1", "jean");
    let list = sales(&office);
    assert!(list.starts_with("HTTP/1.1 200 OK\r\n"), "{list}");
    assert!(list.ends_with("\r\n\r\n1 A2 ana\n2 A1 jean\n"), "{list}");
    let refused = what_to_do("hall", &sales_in(&folder.0).unwrap_err());
    assert!(refused.contains("curl http://127.0.0.1:<port>/sales"), "{refused}");
    assert_eq!(sales_after(office, &folder).len(), 2);
}

/// The same sales, whether one write serves one buyer or a thousand.
#[test]
fn derived_the_size_of_a_round_changes_no_answer() {
    for most_at_once in [0, 1, 7, 1_000] {
        let folder = TestFolder::new(&format!("round-{most_at_once}"));
        rush(&folder.0, 600, most_at_once).unwrap();
        assert_eq!(sales_in(&folder.0).unwrap().len(), SEATS_OF_A_RUSH);
    }
}

/// A page open in a browser of this machine calls us as any page may. By our address, it cannot read the answer, but the seat would be sold: the browser says
/// from which site it comes. By a name of its own that leads to 127.0.0.1, it would read the buyers too: the browser says this name.
#[test]
fn breaking_a_page_in_a_browser_neither_buys_nor_reads_the_buyers() {
    let folder = TestFolder::new("page");
    let office = office_at(&folder, &["A1", "A2"]);
    assert_eq!(office.buy("A2", "ana@example.org"), Answer::Sold { sale: 1 });
    let told = |request: &str, headers: &str| {
        let (first_line, rest) = request.split_once("\r\n").unwrap();
        ask(&office, &format!("{first_line}\r\n{headers}{rest}"), PATIENCE).unwrap()
    };
    let requests = [order("A1", "nobody"), "GET /sales HTTP/1.1\r\n\r\n".to_owned()];
    for request in &requests {
        for name in ["evil.example", "evil.example:7200", "127.0.0.1.evil.example"] {
            let answer = told(request, &format!("Host: {name}\r\n"));
            assert!(answer.starts_with("HTTP/1.1 421 Misdirected Request\r\n"), "{answer}");
            assert!(!answer.contains("ana@"), "{answer}");
        }
        for site in ["https://evil.example", "null"] {
            let headers = format!("Host: 127.0.0.1:7200\r\nOrigin: {site}\r\n");
            let answer = told(request, &headers);
            assert!(answer.starts_with("HTTP/1.1 403 Forbidden\r\n"), "{answer}");
            assert!(!answer.contains("ana@"), "{answer}");
        }
    }
    assert_eq!(office.sales().unwrap().len(), 1);
    // The site itself calls by an address.
    for host in ["127.0.0.1:7200", "localhost:7200", "[::1]:7200"] {
        let list = told(&requests[1], &format!("Host: {host}\r\n"));
        assert!(list.ends_with("1 A2 ana@example.org\n"), "{list}");
    }
}

/// `curl`, a browser, Node and Python write in an address what is no plain letter as `%C3%89`: the hall has the seat `É12`, and nobody could buy it.
#[test]
fn passing_a_seat_is_sold_whatever_the_letters_of_its_name() {
    let folder = TestFolder::new("letters");
    let hall = seats_in("É12 A+1 50% \"Balcony 12\" 雅1 C/3").unwrap();
    let office = BoxOffice::open(&folder.0, hall, MOST_AT_ONCE).unwrap();
    for (in_the_address, seat) in [
        ("%C3%8912", "É12"),
        ("A%2B1", "A+1"),
        ("50%25", "50%"),
        ("Balcony%2012", "Balcony 12"),
        ("%e9%9b%85%31", "雅1"),
        ("C%2F3", "C/3"),
    ] {
        let told = ask(&office, &order(in_the_address, "ana"), PATIENCE).unwrap();
        assert!(told.starts_with("HTTP/1.1 201 "), "{in_the_address}: {told}");
        assert!(told.contains(&format!("\r\n\r\n{seat} is yours, sale ")), "{told}");
    }
    let sales = office.sales().unwrap();
    assert_eq!(sales[0], (1, "É12 ana".to_owned()));
    assert_eq!(sales[3], (4, "\"Balcony 12\" ana".to_owned()));
}

/// The same seat, asked for in each way that an address may write it.
#[test]
fn inverse_two_ways_to_write_a_name_are_one_seat() {
    let folder = TestFolder::new("two-ways");
    let office = office_at(&folder, &["S2", "A+1", "é"]);
    for (first, second) in [("S2", "%532"), ("A+1", "A%2b1"), ("é", "%c3%a9")] {
        let told = ask(&office, &order(first, "ana"), PATIENCE).unwrap();
        assert!(told.starts_with("HTTP/1.1 201 "), "{first}: {told}");
        let told = ask(&office, &order(second, "jean"), PATIENCE).unwrap();
        assert!(told.starts_with("HTTP/1.1 409 "), "{second}: {told}");
    }
}

#[test]
fn breaking_a_name_that_no_address_has_is_refused() {
    let folder = TestFolder::new("no-address");
    let office = office_at(&folder, &["50%", "A5"]);
    for name in ["50%", "%", "%4", "%zz", "A%+5", "%FF", "%C3", "%4é"] {
        let told = ask(&office, &order(name, "ana"), PATIENCE).unwrap();
        assert!(told.starts_with("HTTP/1.1 400 Bad Request\r\n"), "{name}: {told}");
    }
    assert_eq!(office.sales().unwrap(), []);
}

/// `Balcony 12` without its marks would be the two seats `Balcony` and `12`, and nobody would see it before the sale.
#[test]
fn breaking_a_file_whose_names_are_not_clear_is_refused() {
    let twice = seats_in("Balcony 12\nBalcony 13\n").unwrap_err();
    assert!(twice.starts_with("the seat Balcony is there twice."), "{twice}");
    for text in ["\"Balcony 12\nA1", "\"\" A1", "A1 \""] {
        assert_eq!(
            seats_in(text).unwrap_err(),
            "a quotation mark is alone, or has no seat after it"
        );
    }
    assert_eq!(seats_in(" \n").unwrap_err(), "there is no seat in it");
}

/// The disk fails in the middle of the rush, then it is right again. The office goes on by itself, and each sale that was told is there, once.
#[cfg(unix)]
#[test]
fn breaking_a_disk_that_fails_closes_the_office_for_an_instant_only() {
    // A buyer has a thread, and a small computer does not give thousands of them at once.
    const SEATS_OF_ONE_BUYER: usize = 10;
    let folder = TestFolder::new("fails");
    let seats: Vec<String> = (0..2_300).map(|seat| format!("S{seat}")).collect();
    let hall = seats.iter().cloned().collect();
    let office = BoxOffice::open(&folder.0, hall, MOST_AT_ONCE).unwrap();
    // Longer than a name is, for the crate to need its next file soon.
    let buyer = "b".repeat(9_900);
    let mut answers = Vec::new();
    let is_done = while_no_file_can_be_added(&folder.0, || {
        thread::scope(|scope| {
            let (office, buyer) = (&office, &buyer);
            let people: Vec<_> = seats[1..]
                .chunks(SEATS_OF_ONE_BUYER)
                .map(|wanted| {
                    scope.spawn(move || {
                        let buy = |seat: &String| office.buy(seat, buyer);
                        wanted.iter().map(buy).collect::<Vec<_>>()
                    })
                })
                .collect();
            for (wanted, person) in seats[1..].chunks(SEATS_OF_ONE_BUYER).zip(people) {
                let of_this_buyer = person.join().unwrap();
                answers.extend(wanted.iter().map(String::as_str).zip(of_this_buyer));
            }
        });
    });
    if !is_done {
        return;
    }
    let failed = answers.iter().filter(|(_, answer)| matches!(answer, Answer::Failed(_)));
    assert!(failed.count() > 0, "the disk did not fail");
    answers.push((seats[0].as_str(), office.buy(&seats[0], "ana")));
    assert!(matches!(answers.last(), Some((_, Answer::Sold { .. }))), "it is still closed");
    see_that_each_is_kept_once(&answers, &sales_after(office, &folder));
}

/// It fails for the whole round then, and the folder is opened again. A name that is too long is the fault of one buyer, and stops nobody.
#[cfg(unix)]
#[test]
fn derived_a_disk_that_fails_is_told_apart_from_a_buyer_at_fault() {
    let folder = TestFolder::new("apart");
    let mut sold = Things::open_or_make(&folder.0, KEPT).unwrap();
    let hall = HashSet::from(["A1".to_owned()]);
    let too_long = decide(&mut sold, &hall, "A1", &"b".repeat(20_000));
    assert!(matches!(too_long, Ok(Answer::Failed(_))), "{too_long:?}");
    let filler = Thing { number: 0, text: vec![b'x'; 9_900] };
    let is_done = while_no_file_can_be_added(&folder.0, || {
        let mut numbers = 0_u32..100_000;
        let mut put = |number: u32| {
            let key = key_of(&number.to_be_bytes());
            sold.change_without_waiting(&[], vec![(key, filler.clone())])
        };
        assert!(numbers.any(|number| put(number).is_err()), "the disk did not fail");
    });
    if is_done {
        let failed = decide(&mut sold, &hall, "A1", "ana");
        assert!(matches!(failed, Err(NotDone::Failed(_))), "{failed:?}");
    }
}

/// Each sale that somebody was told, under its number, and no seat twice.
#[cfg(unix)]
fn see_that_each_is_kept_once(told: &[(&str, Answer)], kept: &[Sale]) {
    let seat_of = |sale: &Sale| sale.1.split(' ').next().unwrap_or_default().to_owned();
    for (seat, answer) in told {
        if let Answer::Sold { sale } = answer {
            assert!(kept.iter().any(|kept| kept.0 == *sale && seat_of(kept) == *seat), "{seat}");
        }
    }
    assert_eq!(kept.iter().map(seat_of).collect::<HashSet<_>>().len(), kept.len());
}

/// What fails is opened again for the next one, and what was there is there. A refusal that is no fault of the disk opens nothing.
#[test]
fn derived_a_folder_that_failed_is_opened_again() {
    let folder = TestFolder::new("again");
    let mut kept = KeptOpen::new(Things::open_or_make(&folder.0, KEPT).unwrap());
    let seat = || vec![(key_of(b"A1"), Thing { number: 7, text: Vec::new() })];
    assert_eq!(kept.with(|things| things.change(&[], seat())), Ok(1));
    let refused = kept.with(|things| things.change(&[], seat()));
    assert_eq!(refused, Err(NotDone::AlreadyThere(key_of(b"A1"))));
    let in_use = Things::open(&folder.0, KEPT).err();
    assert_eq!(in_use, Some(NotOpened::InUse), "it is still open");

    // Of two steps, the first is not on the disk for good when the second fails.
    let full = || NotDone::Failed("No space left on device".to_owned());
    let failed = kept.with(|things| {
        things.change_without_waiting(&[], vec![(key_of(b"A2"), Thing::default())])?;
        Err::<(), _>(full())
    });
    assert_eq!(failed, Err(full()));
    drop(Things::open(&folder.0, KEPT).unwrap()); // it is free
    let found = kept.with(|things| things.get(&key_of(b"A1"))).unwrap();
    assert_eq!(found.map(|thing| thing.number), Some(7));
}

/// The disk is gone for good, and its folder with it. A new one, empty, would sell every seat a second time.
#[test]
fn neutral_a_folder_that_is_gone_is_not_made_again() {
    let folder = TestFolder::new("gone");
    let mut kept = KeptOpen::new(Things::open_or_make(&folder.0, KEPT).unwrap());
    kept.with(|_| Err::<(), _>(NotDone::Failed("the disk is gone".to_owned()))).unwrap_err();
    fs::remove_dir_all(&folder.0).unwrap();
    for _ in 0..2 {
        let words = "nothing is kept here: is this the right folder?".to_owned();
        assert_eq!(kept.with(|things| things.now().map(|_| ())), Err(NotDone::Failed(words)));
    }
    assert!(!folder.0.exists());
}
