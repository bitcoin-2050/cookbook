use super::*;
use bitcoin2050_zstd::{EncoderOptions, compress};
use device::LARGEST_PIECE_BYTES;
use sealed::Refusal;

#[cfg(unix)]
#[path = "../../zstd/shared/one_piece.rs"]
mod one_piece;

fn both_ends() -> (Meter<Flash>, Receiving<Flash>) {
    paired(&pairing_key().unwrap()).unwrap()
}

/// Closes a month that adds up.
fn close(meter: &mut Meter<Flash>, month: u16, quarters: &[i32]) {
    let last_index = 1_000 + consumed_in(quarters);
    meter.close_month(month, 1_000, last_index, quarters).unwrap();
}

/// Sends everything over a line that is never cut, and gives the messages.
fn send(meter: &mut Meter<Flash>, server: &mut Receiving<Flash>) -> Vec<Vec<u8>> {
    let mut messages = Vec::new();
    while let Some(message) = meter.next_message().unwrap() {
        meter.hear(&server.receive(&message).unwrap()).unwrap();
        messages.push(message);
    }
    messages
}

/// The server starts again, and has lost the report that was coming.
fn without_its_report(server: &Receiving<Flash>) -> Receiving<Flash> {
    Receiving::new(server.kept.saved(), server.kept.clone(), Report::default())
}

fn refusal_of(server: &mut Receiving<Flash>, message: &[u8]) -> Refusal {
    *server.receive(message).unwrap_err().downcast().unwrap()
}

#[test]
fn passing_a_month_comes_back_four_times_smaller() {
    let (mut meter, mut server) = both_ends();
    for number in [1, 2] {
        let quarters = month_of_a_house(u64::from(number));
        close(&mut meter, number, &quarters);
        let messages = send(&mut meter, &mut server);
        assert!(messages.iter().all(|message| message.len() <= LARGEST_PIECE_BYTES));
        assert!(messages.concat().len() * 4 < quarters.len() * 4);
        let month = server.month().unwrap();
        assert_eq!((month.number, month.first_index, month.quarters), (number, 1_000, quarters));
    }
}

#[test]
fn breaking_a_month_that_does_not_add_up_is_refused() {
    let key = pairing_key().unwrap();
    let (mut meter, mut server) = paired(&key).unwrap();
    let expected = "the quarters add up to 90 Wh, and the meter says 100";
    let closed = meter.close_month(1, 1_000, 1_100, &[40, 50]).unwrap_err();
    assert_eq!(closed.to_string(), expected);
    assert_eq!(meter.next_message().unwrap(), None);

    // Another program in the meter sends it all the same: the server makes no bill of it.
    let start = key.start(Direction::FromDevice, MESSAGES_PER_KEY).unwrap();
    let mut other_program = Sealer::new(start.clone(), Flash::new(start));
    let content = numbers::large_to_bytes([1_000, 1_100, 40, 50].into_iter());
    let packed = compress(&content, &EncoderOptions::default()).split_off(4);
    let header = [1, packed.len() as u16, 0].map(u16::to_be_bytes).concat();
    server.receive(&other_program.ask(&[header, packed].concat()).unwrap()).unwrap();
    let error = server.month().unwrap_err();
    assert_eq!(error.to_string(), expected);
}

/// The quarters are still in the meter when it learns that one is missing. It was told that the server had everything, and forgot them.
#[test]
fn breaking_a_quarter_that_is_missing_or_counts_twice_is_said_in_the_meter() {
    let mut meter = both_ends().0;
    for (indexes, quarters) in [
        ([0, 100], &[90][..]),
        ([0, 100], &[60, 60]),
        ([100, 0], &[]),
        // Below the first index, and not by what a counter leaps when it comes back to zero.
        ([99_999, 2], &[4]),
        ([99_999, 2], &[2]),
        ([500, 20], &[519]),
        // This counter has shown 500: it does not leap 100.
        ([500, 401], &[1]),
        // It is above the first index: it did not come back to zero.
        ([5, 10], &[1_005]),
    ] {
        let [first_index, last_index] = indexes;
        let refused = meter.close_month(1, first_index, last_index, quarters).unwrap_err();
        let expected = device::DoesNotAddUp {
            quarters: consumed_in(quarters),
            meter: last_index - first_index,
        };
        assert_eq!(refused, device::NotClosed::DoesNotAddUp(expected), "{indexes:?}");
    }
    assert_eq!(meter.next_message().unwrap(), None);
}

/// Five digits: 99,999, then 0. Or 32 bits, as the counter of a pulse. The server refused this month, and the meter had thrown it away.
#[test]
fn passing_a_counter_that_comes_back_to_zero_keeps_its_month() {
    for (first_index, last_index, quarters) in [
        (99_999, 2, [1, 2]),
        (99_990, 0, [4, 6]),
        (999_999_000, 1_000, [1_500, 500]),
        (4_294_967_295, 9, [4, 6]),
    ] {
        let (mut meter, mut server) = both_ends();
        meter.close_month(1, first_index, last_index, &quarters).unwrap();
        send(&mut meter, &mut server);
        let month = server.month().unwrap();
        assert_eq!((month.first_index, month.last_index), (first_index, last_index));
        assert_eq!((month.consumed, month.quarters), (consumed_in(&quarters), quarters.into()));
    }
}

/// The feeder of a village, 10 MW: its counter goes past 2,147 MWh in nine days, which 32 bits do not hold.
#[test]
fn passing_a_large_counter_keeps_its_month() {
    let (mut meter, mut server) = both_ends();
    let quarters = vec![2_500_000; DAYS * QUARTERS_PER_DAY];
    let first_index = 86_400_000_000;
    meter.close_month(1, first_index, first_index + 7_200_000_000, &quarters).unwrap();
    send(&mut meter, &mut server);
    let month = server.month().unwrap();
    assert_eq!((month.first_index, month.consumed), (first_index, 7_200_000_000));
    assert_eq!(month.quarters, quarters);
}

/// The length of a report is on two bytes. A longer one was sent in part, as if it were whole.
#[test]
fn breaking_a_report_too_long_is_refused_and_the_one_before_stays() {
    let mut chance = Simulated::new(1);
    let mut meter = both_ends().0;
    close(&mut meter, 1, &[40, 50]);
    let waits = meter.next_message().unwrap();
    let noise: Vec<i32> = (0..60_000).map(|_| chance.below(1 << 14)).collect();
    assert_eq!(meter.close_month(2, 0, 0, &noise), Err(device::NotClosed::TooLong));
    assert_eq!(meter.next_message().unwrap(), waits);
}

/// A reading every half minute, in a house where nobody lives: the report left, the meter forgot it once all had come, and the server never opened it.
#[test]
fn breaking_a_report_that_the_server_would_not_open_does_not_leave() {
    for count in [2_976, 43_200, 65_000, 86_400, 200_000] {
        let quarters = vec![0; count];
        let (mut meter, mut server) = both_ends();
        match meter.close_month(1, 500, 500, &quarters) {
            Ok(()) => {
                assert!(meter.send(|piece| server.receive(piece).ok()).unwrap());
                assert_eq!(server.month().unwrap().quarters, quarters, "{count}");
            }
            Err(refused) => {
                assert_eq!(refused, device::NotClosed::TooLong);
                assert!(count > 65_000, "{count}");
            }
        }
    }
}

#[test]
fn breaking_a_month_with_a_piece_missing_is_no_month() {
    let (mut meter, mut server) = both_ends();
    close(&mut meter, 1, &month_of_a_house(1));
    server.receive(&meter.next_message().unwrap().unwrap()).unwrap();
    let error = server.month().unwrap_err().to_string();
    assert!(error.starts_with("486 bytes of ") && error.ends_with(" came"), "{error}");
}

#[test]
fn breaking_a_piece_changed_old_or_of_another_meter_is_refused() {
    let (mut meter, mut server) = both_ends();
    close(&mut meter, 1, &month_of_a_house(1));
    let messages = send(&mut meter, &mut server);
    assert_eq!(refusal_of(&mut server, &messages[0]), Refusal::AlreadySeen);
    assert_eq!(refusal_of(&mut restarted(&server), &messages[0]), Refusal::AlreadySeen);

    let (mut other_meter, _) = both_ends();
    close(&mut other_meter, 1, &[40, 50]);
    let mut other = other_meter.next_message().unwrap().unwrap();
    other[3] = 30;
    assert_eq!(refusal_of(&mut server, &other), Refusal::WrongSeal);
    close(&mut meter, 2, &[40, 50]);
    let mut changed = meter.next_message().unwrap().unwrap();
    *changed.last_mut().unwrap() ^= 1;
    assert_eq!(refusal_of(&mut server, &changed), Refusal::WrongSeal);
    assert_eq!(server.month().unwrap().number, 1);
}

#[test]
fn breaking_a_false_answer_does_not_make_the_meter_forget() {
    let (mut meter, mut server) = both_ends();
    close(&mut meter, 1, &month_of_a_house(1));
    let first = meter.next_message().unwrap().unwrap();
    let old_answer = server.receive(&first).unwrap();
    meter.hear(&old_answer).unwrap();
    let second = meter.next_message().unwrap();
    for answer in [&old_answer[..], &[0xFF; 18], b"all"] {
        assert_eq!(meter.hear(answer), Err(Refusal::WrongSeal));
    }
    assert_eq!(meter.next_message().unwrap(), second);
}

/// The disk of the server is put back as it was, with the copy of last night, and an answer was lost: the same piece gets another one. A neighbour who
/// had both under one number could make a third, "I have everything", and the month would never come.
#[test]
fn breaking_a_server_put_back_as_it_was_never_answers_twice_in_the_same_way() {
    let (mut meter, mut server) = both_ends();
    close(&mut meter, 1, &month_of_a_house(1));
    let first = meter.next_message().unwrap().unwrap();
    meter.hear(&server.receive(&first).unwrap()).unwrap();
    let second = meter.next_message().unwrap().unwrap();
    let mut put_back = restarted(&server);
    let mut older_still = without_its_report(&server);
    let lost = server.receive(&second).unwrap();
    let answer = put_back.receive(&second).unwrap();
    assert_ne!(answer, lost); // the same count, and nothing else alike
    assert_eq!(answer.len(), lost.len());

    // The report was put back too, and has less: the meter begins again from there.
    let from_the_start = older_still.receive(&second).unwrap();
    meter.hear(&from_the_start).unwrap();
    assert_eq!(meter.hear(&answer), Err(Refusal::AlreadySeen));
    send(&mut meter, &mut older_still);
    assert_eq!(older_still.month().unwrap().quarters, month_of_a_house(1));
}

#[test]
fn neutral_a_lost_answer_costs_the_same_piece_again_and_nothing_else() {
    let (mut meter, mut server) = both_ends();
    let quarters = month_of_a_house(1);
    close(&mut meter, 1, &quarters);
    let first = meter.next_message().unwrap().unwrap();
    let lost = server.receive(&first).unwrap();
    let again = meter.next_message().unwrap().unwrap();
    assert_eq!(again, first);
    assert_eq!(server.receive(&again).unwrap(), lost);
    meter.hear(&lost).unwrap();
    send(&mut meter, &mut server);
    assert_eq!(server.month().unwrap().quarters, quarters);
}

/// Its answers are lost again and again: the meter says the same piece in a new message, and the server does not add it a second time.
#[test]
fn neutral_a_piece_said_in_two_messages_is_kept_once() {
    let (mut meter, mut server) = both_ends();
    let quarters = month_of_a_house(1);
    close(&mut meter, 1, &quarters);
    let first = meter.next_message().unwrap().unwrap();
    meter.hear(&server.receive(&first).unwrap()).unwrap();
    for _ in 0..8 {
        server.receive(&meter.next_message().unwrap().unwrap()).unwrap();
    }
    send(&mut meter, &mut server);
    assert_eq!(server.month().unwrap().quarters, quarters);
}

#[test]
fn inverse_after_a_line_dead_for_a_month_the_report_goes_on() {
    let (mut meter, mut server) = both_ends();
    let quarters = month_of_a_house(1);
    close(&mut meter, 1, &quarters);
    for _ in 0..3_000 {
        meter.next_message().unwrap().unwrap();
    }
    send(&mut meter, &mut server);
    assert_eq!(server.month().unwrap().quarters, quarters);
}

/// The server starts again, and lost the pieces that it had: it asks for them from the first one.
#[test]
fn inverse_a_server_that_lost_the_pieces_gets_them_again() {
    let (mut meter, mut server) = both_ends();
    let quarters = month_of_a_house(1);
    close(&mut meter, 1, &quarters);
    for _ in 0..2 {
        let message = meter.next_message().unwrap().unwrap();
        meter.hear(&server.receive(&message).unwrap()).unwrap();
    }
    let mut restarted = without_its_report(&server);
    send(&mut meter, &mut restarted);
    assert_eq!(restarted.month().unwrap().quarters, quarters);

    // It had written that the last piece came, its answer never left, and the report is gone: it does not say that it has it.
    close(&mut meter, 2, &[40, 50]);
    restarted.receive(&meter.next_message().unwrap().unwrap()).unwrap();
    let mut restarted = without_its_report(&restarted);
    while !meter.send(|piece| restarted.receive(piece).ok()).unwrap() {}
    assert_eq!(restarted.month().unwrap().number, 2);
}

/// The server starts again after each piece, before its answer leaves: from its two files, it gives the same answer.
#[test]
fn inverse_a_server_that_starts_again_after_each_piece_goes_on() {
    let (mut meter, mut server) = both_ends();
    let quarters = month_of_a_house(1);
    close(&mut meter, 1, &quarters);
    let mut pieces = 0;
    while let Some(piece) = meter.next_message().unwrap() {
        let lost = server.receive(&piece).unwrap();
        server = restarted(&server);
        assert_eq!(meter.next_message().unwrap().unwrap(), piece);
        assert_eq!(server.receive(&piece).unwrap(), lost);
        meter.hear(&lost).unwrap();
        pieces += 1;
    }
    assert_eq!((pieces, server.month().unwrap().quarters), (5, quarters));
}

/// The line is dead from November to February: the meter calls five times an hour, then sleeps, and the three last months come one after the
/// other once the line is back.
#[test]
fn neutral_a_season_without_a_line_keeps_three_months() {
    let (mut meter, mut server) = both_ends();
    for month in [11, 12, 1, 2] {
        close(&mut meter, month, &month_of_a_house(u64::from(month)));
        let mut calls = 0;
        let has_everything = meter.send(|_| {
            calls += 1;
            None
        });
        assert_eq!((has_everything, calls), (Ok(false), 5));
    }
    let mut months = Vec::new();
    let has_everything = meter.send(|piece| {
        let answer = server.receive(piece).ok();
        months.extend(server.month());
        answer
    });
    assert_eq!(has_everything, Ok(true));
    let numbers: Vec<u16> = months.iter().map(|month| month.number).collect();
    assert_eq!(numbers, [12, 1, 2]);
    assert_eq!(months[0].quarters, month_of_a_house(12));
}

#[test]
fn derived_who_opens_the_meter_does_not_read_the_months_before() {
    let (mut meter, mut server) = both_ends();
    close(&mut meter, 1, &month_of_a_house(1));
    let messages = send(&mut meter, &mut server);
    let mut thief = Archive::new(meter.memory().clone());
    assert!(messages.iter().all(|message| thief.open(message).is_err()));
}

const EXPECTED_OF_A_BOARD: [&str; 4] = [
    "2880 quarters of an hour went through the board",
    "sent: 2312 bytes in 5 pieces, sealed, and 3 of them again",
    "a meter on the computer says the same, to the last byte",
    "month 12: the quarters add up to 303925 Wh",
];

/// What the emulators do on the processor of a chip.
#[test]
fn inverse_the_program_of_a_board_says_the_same_as_the_computer() {
    let port = board_in_a_thread::board(2, None, |cable, flash| firmware::run(cable, flash, 0));
    let told = on_a_board::one_month(&port).unwrap();
    assert_eq!(told, EXPECTED_OF_A_BOARD, "{}", told.join("\n"));
}

/// Two programs that write in one log: no line is in the middle of another.
#[cfg(unix)]
#[test]
fn derived_an_error_leaves_in_one_piece() {
    let first = one_piece::first_piece_of(|| {
        command::run(|_| Err("prices.csv: line 7 has no price".into()))
    });
    assert_eq!(first, "prices.csv: line 7 has no price\n");
}

/// The power of the server goes just after a piece came, before its database has it. The meter was told that all was there, and threw February away.
#[test]
fn breaking_a_server_that_stops_before_its_database_loses_no_month() {
    let (mut meter, mut server) = both_ends();
    let mut database = Database::default();
    for month in [1, 2] {
        close(&mut meter, month, &month_of_a_house(month.into()));
        let mut pieces = 0;
        while let Some(piece) = meter.next_message().unwrap() {
            pieces += 1;
            assert!(pieces < 100, "the month never ends");
            let has_power = pieces % 2 == 0;
            let answer = server.receive_in_database(&piece, |report| {
                if !has_power {
                    return Err("no power".into());
                }
                database.write(report);
                Ok(())
            });
            if has_power {
                meter.hear(&answer.unwrap()).unwrap();
            } else {
                assert_eq!(answer.unwrap_err().to_string(), "no power");
                let (saved, kept) = (server.kept.saved(), server.kept.clone());
                server = Receiving::new(saved, kept, database.last_report());
            }
        }
    }
    let months = database.months.into_values().map(|month| (month.number, month.quarters));
    assert!(months.eq([1, 2].map(|month| (month, month_of_a_house(month.into())))));
}

/// The power goes once the database has the piece, and before the file of the key says so: the piece comes again, and counts once.
#[test]
fn neutral_a_piece_that_is_in_the_database_already_counts_once() {
    let (mut meter, mut server) = both_ends();
    let quarters = month_of_a_house(1);
    close(&mut meter, 1, &quarters);
    let mut database = Database::default();
    while let Some(piece) = meter.next_message().unwrap() {
        let before = server.kept.saved();
        let mut write = |report: &Report| {
            database.write(report);
            Ok(())
        };
        server.receive_in_database(&piece, &mut write).unwrap();
        server = Receiving::new(before.clone(), Flash::new(before), database.last_report());
        let write = |report: &Report| {
            database.write(report);
            Ok(())
        };
        let answer = server.receive_in_database(&piece, write);
        meter.hear(&answer.unwrap()).unwrap();
    }
    assert_eq!(database.months.len(), 1);
    assert_eq!(database.months[&1].quarters, quarters);
}

/// The disk of the server is put back as it was when January had just ended, and the meter is in the middle of February: the server says that it has
/// nothing of it, and not how long January was.
#[test]
fn breaking_a_server_put_back_to_the_month_before_asks_for_this_one_from_its_start() {
    let (mut meter, mut server) = both_ends();
    let quarters = month_of_a_house(2);
    // As long as the first piece of February: the second one would have followed it.
    close(&mut meter, 1, &month_of_a_house(1)[..500]);
    send(&mut meter, &mut server);
    let mut january = server.report().clone();
    january.bytes.resize(512 - 20 - device::HEADER_BYTES, 0);
    close(&mut meter, 2, &quarters);
    let first = meter.next_message().unwrap().unwrap();
    meter.hear(&server.receive(&first).unwrap()).unwrap();
    let mut put_back = Receiving::new(server.kept.saved(), server.kept.clone(), january);
    let mut pieces = 0;
    while let Some(piece) = meter.next_message().unwrap() {
        pieces += 1;
        meter.hear(&put_back.receive(&piece).unwrap()).unwrap();
    }
    assert_eq!((pieces, put_back.month().unwrap().quarters), (6, quarters));
}

/// The disk of the server is full for an hour, and the server goes on in the meantime.
#[test]
fn breaking_a_database_that_refuses_keeps_the_piece_in_the_meter() {
    let (mut meter, mut server) = both_ends();
    let quarters = month_of_a_house(1);
    close(&mut meter, 1, &quarters);
    let is_full = |_: &Report| Err("no room".into());
    let sent = meter.send(|piece| server.receive_in_database(piece, is_full).ok());
    assert_eq!((sent, meter.waiting().collect()), (Ok(false), vec![1]));
    assert_eq!(server.report(), &Report::default());
    send(&mut meter, &mut server);
    assert_eq!(server.month().unwrap().quarters, quarters);
    assert_eq!(meter.waiting().count(), 0);
}

#[test]
fn inverse_a_report_comes_back_from_its_bytes() {
    let (mut meter, mut server) = both_ends();
    close(&mut meter, 700, &month_of_a_house(1));
    let mut report = Report::default();
    while let Some(piece) = meter.next_message().unwrap() {
        assert_eq!(Report::from_bytes(&report.to_bytes()), Some(report));
        meter.hear(&server.receive(&piece).unwrap()).unwrap();
        report = server.report().clone();
    }
    assert!(report.is_whole());
    let bytes = report.to_bytes();
    assert_eq!(Report::from_bytes(&bytes), Some(report));
    // A field that was never written, or that holds something else.
    assert_eq!(Report::from_bytes(&[]), None);
    assert_eq!(Report::from_bytes(&[0; 3]), None);
    assert_eq!(Report::from_bytes(&[bytes.as_slice(), b"!"].concat()), None);
}

/// The power of the meter goes in March, with two months that the server does not have. They are in its flash, and it closes them again.
#[test]
fn inverse_after_a_cut_of_power_the_meter_closes_again_what_waited() {
    let (first_meter, mut server) = both_ends();
    let flash = Flash::new(first_meter.memory().clone());
    let mut waiting = vec![1, 2];
    for has_a_line in [false, true] {
        let mut meter = Meter::new(Sealer::new(flash.saved(), flash.clone()));
        for month in &waiting {
            close(&mut meter, *month, &month_of_a_house((*month).into()));
        }
        assert!(meter.waiting().eq(waiting.iter().copied()));
        let mut pieces = 0;
        let exchange = |piece: &[u8]| {
            pieces += 1;
            let is_cut = !has_a_line && pieces > 7; // January has five pieces
            if is_cut { None } else { server.receive(piece).ok() }
        };
        assert_eq!(meter.send(exchange), Ok(has_a_line));
        waiting = meter.waiting().collect();
        assert_eq!(waiting, if has_a_line { vec![] } else { vec![2] });
    }
    assert_eq!(server.month().unwrap().quarters, month_of_a_house(2));
}

/// The counters that 32 bits hold cost no byte more than before, and the largest ones come back too.
#[test]
fn derived_a_large_number_costs_a_small_one_nothing() {
    let small = [18_402_377, 18_706_302, 28, 35, 0, 7, -40, i64::from(i32::MAX / 2)];
    let rows: Vec<[i32; 1]> = small.iter().map(|number| [*number as i32]).collect();
    assert_eq!(numbers::large_to_bytes(small.into_iter()), numbers::to_bytes(&rows));
    let large = [i64::MAX, i64::MIN, 0, 1 << 40, -1];
    let bytes = numbers::large_to_bytes(large.into_iter());
    assert_eq!(numbers::large_from_bytes(&bytes).unwrap(), large);
    for (wrong, says) in [(&[0x80][..], "cut"), (&[0xFF; 12], "without an end")] {
        assert_eq!(numbers::large_from_bytes(wrong), None, "{says}");
    }
}

/// The server starts again before each piece, from the file beside the key that `device-keys` made, and from its database.
#[test]
fn inverse_a_server_that_starts_again_all_the_time_has_the_whole_month() {
    let folder = std::env::temp_dir().join(format!("smart-meter-{}", std::process::id()));
    key_files::make_folder(&folder).unwrap();
    let key_file = folder.join("meter.key");
    let (mut meter, _) = paired(&key_files::new_key(&key_file).unwrap()).unwrap();
    let quarters = month_of_a_house(1);
    close(&mut meter, 12, &quarters);
    let mut report = Report::default();
    let mut month = Err("nothing came".into());
    let mut pieces = 0;
    let has_everything = meter.send(|message| {
        pieces += 1;
        assert!(pieces < 100, "the server forgets what came");
        let mut server = Receiving::beside(&key_file, report.clone()).unwrap();
        let answer = server.receive(message).unwrap();
        (report, month) = (server.report().clone(), server.month());
        Some(answer)
    });
    assert!(has_everything.unwrap());
    let month = month.unwrap();
    assert_eq!((month.number, month.quarters), (12, quarters));
    std::fs::remove_dir_all(&folder).unwrap();
}
