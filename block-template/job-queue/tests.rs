use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_private_line::{CallError, Caller};

use super::*;
use crate::demonstration::{Workshop, asked};
use crate::queue::Queue;
use crate::service::{MOST_LINES_OF_ONE, Trouble};

#[cfg(unix)]
#[path = "../../zstd/shared/starting.rs"]
mod starting;

const ANA: &str = "ana";

fn queue(jobs: &[&str]) -> Queue {
    let mut queue = Queue::new();
    for job in jobs {
        queue.add(job, ANA).unwrap();
    }
    queue
}

/// Every job in the order that one worker gets them.
fn played(mut queue: Queue) -> Vec<String> {
    let mut order = Vec::new();
    while let Some(name) = queue.next(ANA, 0).unwrap() {
        queue.finish(&name, ANA).unwrap();
        order.push(name);
    }
    order
}

/// The export is worth nothing alone, and the mail more. With the invoices that need it, the export passes before.
const NIGHT: [&str; 6] = [
    "export 1 60",
    "invoices 90 30 export",
    "thumbnails 20 10",
    "mail 5 10",
    "statistics 30 300 export",
    "cleaning 0 5",
];

#[test]
fn passing_a_job_that_others_wait_for_goes_with_them() {
    let order = played(queue(&NIGHT));
    assert_eq!(order, ["thumbnails", "export", "invoices", "mail", "statistics", "cleaning"]);
}

/// What the page shows to whoever takes `queue.rs` alone.
#[test]
fn passing_a_queue_lives_inside_a_program() {
    let mut done = Vec::new();
    let mut do_it = |job: &str| done.push(job.to_owned());
    let mut seconds = 0..;
    let mut now = || seconds.next().unwrap_or(u64::MAX);
    let mut play = || -> Result<(), String> {
        let mut queue = Queue::new();
        // A name, what it is worth, the seconds that it takes, then the names of those that it needs. And who sends it.
        queue.add("export 1 60", "me")?;
        queue.add("invoices 90 30 export", "me")?;
        queue.add("mail 5 10", "me")?;
        while let Some(job) = queue.next("me", now())? {
            do_it(&job);
            queue.finish(&job, "me")?;
        }
        Ok(())
    };
    play().unwrap();
    assert_eq!(done, ["export", "invoices", "mail"]);

    let page = include_str!("../README.md");
    let shown = page.split_once("```rust,ignore\nlet mut queue").unwrap().1;
    let shown = shown.split_once("```").unwrap().0;
    let played = include_str!("tests.rs");
    assert!(shown.lines().skip(1).all(|line| played.contains(line.trim())), "{shown}");
}

#[test]
fn breaking_an_order_that_makes_no_sense_is_refused_in_words() {
    let mut queue = queue(&["export 1 60"]);
    let mut refusal = |job: &str| queue.add(job, ANA).unwrap_err();
    assert_eq!(refusal("invoices 90"), "a name, a worth and seconds are expected");
    let worth = "`invoices`: its worth is a whole number, from 0 to 2251799813685247";
    for wrong in ["many", "-1", "9223372036854775807", "1.5"] {
        assert_eq!(refusal(&format!("invoices {wrong} 30")), worth);
    }
    let seconds = "`invoices`: it takes from 1 to 4194303 seconds, a whole number";
    for wrong in ["0", "4194304", "soon"] {
        assert_eq!(refusal(&format!("invoices 90 {wrong}")), seconds);
    }
    assert_eq!(refusal("invoices 90 30 import"), "`invoices` needs `import`, which nobody sent");
    assert_eq!(refusal("export 1 60"), "`export` was sent already: each job has its own name");
    let not_readable = "a name has 200 bytes at most, that people read";
    assert_eq!(refusal(&format!("{} 1 1", "x".repeat(201))), not_readable);
    assert_eq!(refusal("a\u{1b}[2J 1 1"), not_readable);
}

/// Two hundred invoices need the export, and the labels need the invoices. The export goes first, whatever else waits, and nothing that needs it
/// goes before it.
#[test]
fn passing_two_hundred_jobs_may_need_the_same_one() {
    let mut queue = queue(&["mail 5 10", "export 1 60"]);
    for number in 0..200 {
        queue.add(&format!("invoice-{number} 90 30 export"), ANA).unwrap();
        queue.add(&format!("label-{number} 1 5 invoice-{number}"), ANA).unwrap();
    }
    let order = played(queue);
    assert_eq!((order.len(), order[0].as_str()), (402, "export"));
    let place = |name: String| order.iter().position(|job| *job == name).unwrap();
    for number in 0..200 {
        assert!(place(format!("invoice-{number}")) < place(format!("label-{number}")));
    }
}

/// A film waits for two thousand jobs. The graph links 64, and the film counted for nothing in their rank: they passed after the mail.
#[test]
fn passing_two_thousand_jobs_pass_for_the_one_that_needs_them_all() {
    let film_and_others = |film: &str| {
        let mut queue = queue(&[]);
        let shots: Vec<String> = (0..2_000).map(|number| format!("shot-{number}")).collect();
        for shot in &shots {
            queue.add(&format!("{shot} 0 60"), ANA).unwrap();
        }
        queue.add(&format!("film {film} 1000 {}", shots.join(" ")), ANA).unwrap();
        // All of it takes 121,000 seconds. One of these earns a little more in a second than a film of 1,210,000, and the other a little less.
        queue.add("mail 101 10", ANA).unwrap();
        queue.add("statistics 99 10", ANA).unwrap();
        queue
    };
    let order = played(film_and_others("1210000"));
    assert_eq!((order[0].as_str(), order[1].as_str()), ("mail", "shot-0"));
    assert_eq!((order[2_001].as_str(), order[2_002].as_str()), ("film", "statistics"));

    let mut cancelled = film_and_others("1210000");
    assert!(cancelled.list(0).unwrap()[1].starts_with("shot-0 waits"));
    cancelled.cancel("film").unwrap();
    assert_eq!(played(cancelled)[..3], ["mail", "statistics", "shot-0"]);
}

/// Each needs the one before. The last one is worth a lot, and the graph saw the first 64 alone.
#[test]
fn derived_a_chain_has_the_same_rank_whatever_its_length() {
    for length in [2, 63, 64, 65, 66, 129, 1_000] {
        let mut queue = queue(&["other 50 10", "step-0 0 10"]);
        for step in 1..length {
            let worth = if step == length - 1 { 1_000_000 } else { 0 };
            queue.add(&format!("step-{step} {worth} 10 step-{}", step - 1), ANA).unwrap();
        }
        let expected = (0..length).map(|step| format!("step-{step}")).chain(["other".to_owned()]);
        assert_eq!(played(queue), expected.collect::<Vec<_>>(), "{length}");
    }
}

/// The work of forty shops in one evening: a name, what it is worth, the seconds that it takes, and what it needs.
fn evening() -> Vec<(String, i64, i64, Option<String>)> {
    let mut jobs = Vec::new();
    for shop in 0..40 {
        let export = format!("export-{shop}");
        jobs.push((export.clone(), 1, 30 + shop * 7 % 60, None));
        jobs.push((format!("mail-{shop}"), 5, 10, None));
        jobs.push((format!("statistics-{shop}"), 30, 300, Some(export.clone())));
        for customer in 0..5 {
            let worth = 20 + (shop * 31 + customer * 17) % 80;
            jobs.push((format!("invoice-{shop}-{customer}"), worth, 30, Some(export.clone())));
            let worth = 5 + (shop + customer) % 9;
            jobs.push((format!("photo-{shop}-{customer}"), worth, 20, None));
        }
    }
    jobs
}

/// The page says how much sooner. A heap of the jobs that are ready does not see what an export is worth to those that wait for it.
#[test]
fn derived_the_worth_comes_twice_as_soon_as_with_a_heap_of_what_is_ready() {
    let mut waiting = evening();
    let facts: HashMap<String, (i64, i64)> = waiting
        .iter()
        .map(|(name, worth, seconds, _)| (name.clone(), (*worth, *seconds)))
        .collect();
    let mut ours = queue(&[]);
    for (name, worth, seconds, need) in &waiting {
        ours.add(&format!("{name} {worth} {seconds} {}", need.as_deref().unwrap_or("")), ANA)
            .unwrap();
    }

    let mut heap: Vec<String> = Vec::new();
    while !waiting.is_empty() {
        let is_ready = |place: &usize| waiting[*place].3.iter().all(|need| heap.contains(need));
        let rate = |place: &usize| waiting[*place].1 * 1_000_000 / waiting[*place].2;
        let best = (0..waiting.len()).filter(is_ready).max_by_key(rate).unwrap();
        heap.push(waiting.remove(best).0);
    }

    // Each worth, by the second when it comes: the lower the sum, the sooner.
    let lateness = |order: &[String]| {
        let mut now = 0;
        let late = order.iter().map(|name| {
            let (worth, seconds) = facts[name];
            now += seconds;
            worth * now
        });
        late.sum::<i64>()
    };
    let (ours, heap) = (lateness(&played(ours)), lateness(&heap));
    assert!(heap > 2 * ours, "{ours} against {heap}");
}

/// Three hundred photos to shrink, all alike: the first one that came does not wait behind those of the evening.
#[test]
fn derived_equal_jobs_go_in_the_order_they_came() {
    let names: Vec<String> =
        (0..300).map(|number| format!("photo-{}", number * 7_919 % 300)).collect();
    let jobs: Vec<String> = names.iter().map(|name| format!("{name} 5 10")).collect();
    let jobs: Vec<&str> = jobs.iter().map(String::as_str).collect();
    let mut queue = queue(&jobs);
    // One that was cancelled, and sent again, came last.
    queue.cancel(&names[0]).unwrap();
    queue.add(jobs[0], ANA).unwrap();
    let mut expected = names;
    expected.rotate_left(1);
    assert_eq!(played(queue), expected);
}

#[test]
fn neutral_two_workers_never_get_the_same_job_nor_one_that_is_not_ready() {
    let mut queue = queue(&NIGHT);
    let workers = ["ana", "ben", "carl", "dora"];
    let first = workers.map(|worker| queue.next(worker, 0).unwrap().unwrap());
    assert_eq!(first, ["thumbnails", "export", "mail", "cleaning"]);
    // The two others need the export, which still runs at ben.
    assert_eq!(queue.next("elif", 0).unwrap(), None);
    assert_eq!(queue.finish("export", "ana").unwrap_err(), "`export` does not run at ana");
    queue.finish("export", "ben").unwrap();
    assert_eq!(queue.next("elif", 0).unwrap().unwrap(), "invoices");
}

/// The answer was lost on the way, and the worker asks again: the job is not lost, and it does not get two.
#[test]
fn neutral_a_worker_that_asks_twice_gets_the_same_job() {
    let mut queue = queue(&NIGHT);
    for _ in 0..3 {
        assert_eq!(queue.next(ANA, 0).unwrap().unwrap(), "thumbnails");
    }
    queue.finish("thumbnails", ANA).unwrap();
    assert_eq!(queue.next(ANA, 0).unwrap().unwrap(), "export");
}

/// A worker that never comes back keeps its job for three times its time and a minute, and not one second more.
#[test]
fn inverse_a_job_whose_worker_left_goes_to_another() {
    let mut queue = queue(&NIGHT);
    assert_eq!(queue.next("ben", 1_000).unwrap().unwrap(), "thumbnails"); // ten seconds
    let last_moment = 1_000 + 3 * 10 + 60;
    assert_eq!(queue.next(ANA, last_moment).unwrap().unwrap(), "export");
    assert_eq!(queue.next("carl", last_moment + 1).unwrap().unwrap(), "thumbnails");
    // The first one wakes up too late: the job is no longer its own.
    assert_eq!(queue.finish("thumbnails", "ben").unwrap_err(), "`thumbnails` does not run at ben");
    queue.finish("thumbnails", "carl").unwrap();
}

/// One that always fails is tried again when there is nothing else to do, and holds nobody up.
#[test]
fn inverse_a_job_that_fails_passes_last() {
    let mut queue = queue(&NIGHT);
    assert_eq!(queue.next(ANA, 0).unwrap().unwrap(), "thumbnails");
    queue.give_back("thumbnails", ANA).unwrap();
    assert_eq!(queue.next(ANA, 0).unwrap().unwrap(), "export");
    queue.finish("export", ANA).unwrap();
    queue.add("album 1000 1 thumbnails", ANA).unwrap(); // it needs the one that failed
    let expected = ["invoices", "mail", "statistics", "cleaning", "thumbnails", "album"];
    assert_eq!(played(queue), expected);
}

#[test]
fn neutral_a_job_is_cancelled_only_when_nobody_needs_it() {
    let mut queue = queue(&NIGHT);
    let error = queue.cancel("export").unwrap_err();
    assert!(error.starts_with("`export` is needed by `"), "{error}");
    queue.cancel("invoices").unwrap();
    queue.cancel("statistics").unwrap();
    queue.cancel("export").unwrap();
    assert_eq!(queue.cancel("export").unwrap_err(), "`export` does not wait");
    queue.add("export 50 1", ANA).unwrap(); // its name is free again
    assert_eq!(played(queue), ["export", "thumbnails", "mail", "cleaning"]);
}

#[test]
fn passing_the_list_says_what_runs_and_what_waits() {
    let mut queue = queue(&NIGHT[..3]);
    queue.next("ana/kitchen", 0).unwrap();
    let expected = [
        "thumbnails runs at ana/kitchen, 80 s left, sent by ana",
        "export waits, sent by ana",
        "invoices waits, sent by ana",
    ];
    assert_eq!(queue.list(10).unwrap(), expected);
}

const FIRST_LINE: &str =
    "# the jobs that were sent, and what became of them: each line ends with its sum\n";
/// Its lines have no sum: a queue of before wrote them.
const FIRST_LINE_OF_BEFORE: &str = "# the jobs that were sent, and what became of them\n";

/// A line as the journal has it, with its sum.
fn noted(line: &str) -> String {
    let sum = hex::encode(&Sha256::digest(line.as_bytes())[..4]);
    format!("{line} #{sum}\n")
}

struct TestFile(PathBuf);

impl TestFile {
    fn new(name: &str) -> Self {
        Self(std::env::temp_dir().join(format!("job-queue-{}-{name}.journal", std::process::id())))
    }

    /// On macOS, a key that is made asks a tool of the system who can read it. While that tool starts, a file that was just closed
    /// keeps its lock.
    fn service(&self) -> Service {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            match Service::open(&self.0, &[ANA]) {
                Err(error) if error.contains("another queue") && Instant::now() < end => {
                    thread::sleep(Duration::from_millis(5));
                }
                opened => return opened.unwrap(),
            }
        }
    }

    /// What the journal says, after its first line, once each line was seen to have its sum.
    fn jobs(&self) -> String {
        let text = fs::read_to_string(&self.0).unwrap();
        let lines = text.strip_prefix(FIRST_LINE).unwrap().split_inclusive('\n').map(|line| {
            let (written, _) = line.rsplit_once(" #").unwrap();
            assert_eq!(line, noted(written));
            format!("{written}\n")
        });
        lines.collect()
    }
}

impl Drop for TestFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn answers(service: &mut Service, questions: &[&str]) -> Vec<String> {
    let answer = |question: &&str| match service.answer(ANA, question, 0) {
        Ok(answer) => answer,
        Err(Trouble::Refused(words)) => words,
        Err(Trouble::Journal(error)) => panic!("{error}"),
    };
    questions.iter().map(answer).collect()
}

/// The power fails: what is done stays done, and what ran waits again.
#[test]
fn inverse_the_queue_starts_again_where_it_was() {
    let file = TestFile::new("restart");
    let mut service = file.service();
    let before = ["add export 1 60", "add invoices 90 30 export", "add mail 5 10", "next"];
    assert_eq!(answers(&mut service, &before), ["noted", "noted", "noted", "export"]);
    assert_eq!(answers(&mut service, &["done export", "next"]), ["noted", "invoices"]);
    assert_eq!(answers(&mut service, &["cancel mail"]), ["noted"]);
    drop(service);
    let mut service = file.service();
    let after = ["add mail 5 10", "next", "done invoices", "next", "done mail", "next"];
    let expected = ["noted", "invoices", "noted", "mail", "noted", "nothing is ready"];
    assert_eq!(answers(&mut service, &after), expected);
}

/// The queue stops and starts again while three workers are busy. The one who has finished says so, and is heard: the job is not done twice.
#[test]
fn inverse_a_worker_never_notices_that_the_queue_was_away() {
    let file = TestFile::new("away");
    let mut service = file.service();
    let jobs = ["add export 1 60", "add album 90 30 export", "add mail 5 10", "add cleaning 0 5"];
    answers(&mut service, &jobs);
    let begin = ["next kitchen", "next office", "next attic", "again mail office"];
    assert_eq!(answers(&mut service, &begin), ["export", "mail", "cleaning", "noted"]);
    drop(service);
    let mut service = file.service();
    let list = "cleaning runs at ana/attic, 75 s left, sent by ana\nexport runs at ana/kitchen, 240 s left, sent by ana\n\
                album waits, sent by ana\nmail waits, sent by ana";
    assert_eq!(answers(&mut service, &["list"]), [list]);
    let refused = "`export` does not run at ana/office";
    assert_eq!(
        answers(&mut service, &["done export office", "done export kitchen"]),
        [refused, "noted"]
    );
    assert_eq!(answers(&mut service, &["next office", "next kitchen"]), ["album", "mail"]);
}

/// Ben has left: the queue gives his job to ana, who does it, or takes it out. Then it stops, and must take its own journal again.
#[test]
fn inverse_what_became_of_the_job_of_somebody_who_left_is_read_again() {
    let file = TestFile::new("left");
    let mut service = file.service();
    let later = 1_000;
    answers(&mut service, &["add export 1 60", "add mail 5 10"]);
    assert_eq!(service.answer("ben", "next", 0).unwrap(), "mail");
    assert_eq!(service.answer(ANA, "next", later).unwrap(), "mail");
    assert_eq!(service.answer(ANA, "done mail", later).unwrap(), "noted");
    assert_eq!(service.answer("ben", "next", later).unwrap(), "export");
    assert_eq!(service.answer("carl", "next", 2 * later).unwrap(), "export");
    drop(service);
    let mut service = file.service();
    assert_eq!(answers(&mut service, &["list"]), ["export runs at carl, 240 s left, sent by ana"]);
    // Carl leaves too. Somebody looks for the next job, so that the queue sees it, and takes this one out.
    assert_eq!(service.answer(ANA, "next kitchen", later).unwrap(), "export");
    assert_eq!(service.answer(ANA, "again export kitchen", later).unwrap(), "noted");
    assert_eq!(service.answer(ANA, "cancel export", later).unwrap(), "noted");
    drop(service);
    assert_eq!(answers(&mut file.service(), &["list", "next"]), ["", "nothing is ready"]);
}

/// Two workers left. Somebody asks for a job, so that the queue sees it, and gets that of the first. The other one waits again, and is taken out.
#[test]
fn inverse_a_job_taken_out_after_its_worker_left_stays_out() {
    let file = TestFile::new("taken-out");
    let mut service = file.service();
    answers(&mut service, &["add export 1 1", "add mail 1 2"]);
    assert_eq!(service.answer("ben", "next", 0).unwrap(), "export");
    assert_eq!(service.answer("carl", "next", 0).unwrap(), "mail");
    assert_eq!(service.answer(ANA, "next", 1_000).unwrap(), "export");
    assert_eq!(service.answer(ANA, "cancel mail", 1_000).unwrap(), "noted");
    drop(service);
    assert_eq!(
        answers(&mut file.service(), &["list"]),
        ["export runs at ana, 63 s left, sent by ana"]
    );
}

/// Ana and ben left for too long, and ana comes back first: she gets the job of ben, and hers waits for somebody. The journal says so when it is read again.
#[test]
fn inverse_a_job_left_for_another_one_is_not_lost() {
    let file = TestFile::new("another-one");
    let mut service = file.service();
    answers(&mut service, &["add mail 1 1", "add export 1 60"]);
    assert_eq!(service.answer("ben", "next", 0).unwrap(), "mail");
    assert_eq!(service.answer(ANA, "next", 0).unwrap(), "export");
    assert_eq!(service.answer(ANA, "next", 1_000).unwrap(), "mail");
    drop(service);
    let mut service = file.service();
    assert_eq!(service.answer("carl", "next", 0).unwrap(), "export");
    assert_eq!(answers(&mut service, &["done mail"]), ["noted"]);
}

/// A name read from a file comes with the end of its line, and so does what many programs send. Written so in the journal, it was a line of its
/// own there: the queue could not start again.
#[test]
fn breaking_a_question_of_two_lines_is_none() {
    let file = TestFile::new("lines");
    let mut service = file.service();
    let good = ["add export 1 60\n", " add  mail\t5 10 \r\n", "add done 0 1", "next\n"];
    assert_eq!(answers(&mut service, &good), ["noted", "noted", "noted", "mail"]);
    // The second line would say in the journal that somebody did the job of another one.
    let refused = "ask one thing at a time, on one line";
    for question in ["add x 1 1\ndone export", "add x 1 1\r\ncancel export", "list\rdone mail"] {
        assert_eq!(answers(&mut service, &[question]), [refused]);
    }
    drop(service);
    let journal =
        "ana / add export 1 60\nana / add mail 5 10\nana / add done 0 1\nana / runs mail\n";
    assert_eq!(file.jobs(), journal);
    assert_eq!(answers(&mut file.service(), &["next", "done mail"]), ["mail", "noted"]);
}

/// A line cut in its middle was never answered: it goes, and the journal goes on.
#[test]
fn breaking_a_journal_cut_short_loses_no_whole_line() {
    let file = TestFile::new("cut");
    answers(&mut file.service(), &["add export 1 60"]);
    let whole = fs::read(&file.0).unwrap();
    fs::write(&file.0, [whole.as_slice(), b"ana / add invoices 90 3"].concat()).unwrap();
    assert_eq!(answers(&mut file.service(), &["add mail 5 10"]), ["noted"]);
    assert_eq!(file.jobs(), "ana / add export 1 60\nana / add mail 5 10\n");

    let service = file.service();
    let refusal = Service::open(&file.0, &[ANA]).err().unwrap();
    assert_eq!(refusal, format!("{}: another queue is using it", file.0.display()));
    drop(service);
    fs::write(&file.0, format!("{FIRST_LINE}{}", noted("ana / done export"))).unwrap();
    let refusal = Service::open(&file.0, &[ANA]).err().unwrap();
    assert_eq!(refusal, "line 2 of the journal: `export` was never sent");
}

/// The power fails in the middle of a letter that takes two bytes, or leaves zeros where the disk had no time to write.
#[test]
fn breaking_a_journal_cut_anywhere_starts_again() {
    let file = TestFile::new("letters");
    answers(&mut file.service(), &["add export 1 60", "add été-à-Paris 5 10"]);
    let whole = fs::read(&file.0).unwrap();
    let first_line = &format!("{FIRST_LINE}{}", noted("ana / add export 1 60"));
    for end in first_line.len()..whole.len() {
        let zeros = vec![0; whole.len() - end];
        let without_its_start =
            [first_line.as_bytes(), &vec![0; end - first_line.len()], &whole[end..]].concat();
        for cut in [whole[..end].to_vec(), [&whole[..end], &zeros].concat(), without_its_start] {
            if cut == whole {
                continue;
            }
            fs::write(&file.0, cut).unwrap();
            let mut service = file.service();
            assert_eq!(fs::read_to_string(&file.0).unwrap(), *first_line, "byte {end}");
            assert_eq!(answers(&mut service, &["next"]), ["export"], "byte {end}");
        }
    }
}

/// One bit in ten changed an answer without a word, and one in the last end of a line took away a job that was "noted". Now each bit of the journal is
/// tried: either the queue says which line has changed, or it answers as before.
#[test]
fn breaking_a_bit_that_the_disk_has_changed_is_never_silent() {
    let file = TestFile::new("bits");
    answers(&mut file.service(), &["add export 1 60", "add mail 5 9 export", "next"]);
    let whole = fs::read(&file.0).unwrap();
    let (_, expected) = journal::Journal::open(&file.0).unwrap();
    let mut told = 0;
    for place in FIRST_LINE.len()..whole.len() {
        for bit in 0..8 {
            let mut changed = whole.clone();
            changed[place] ^= 1 << bit;
            fs::write(&file.0, &changed).unwrap();
            let refusal = journal::Journal::open(&file.0).map(|(_, lines)| lines).unwrap_err();
            told += usize::from(refusal.contains("of the journal: the disk has changed it"));
            // What cannot be read is not touched: it may be put right.
            assert_eq!(fs::read(&file.0).unwrap(), changed);
        }
    }
    // A letter that is no letter any more is told by its place in the file.
    assert!(told > (whole.len() - FIRST_LINE.len()) * 6, "{told}");
    fs::write(&file.0, &whole).unwrap();
    assert_eq!(journal::Journal::open(&file.0).unwrap().1, expected);
}

/// A queue of before wrote its lines without a sum, and somebody has jobs in it. They are read, those that come have a sum, and one that loses it is told.
#[test]
fn neutral_a_journal_whose_lines_have_no_sum_goes_on() {
    let file = TestFile::new("before");
    let before = format!("{FIRST_LINE_OF_BEFORE}ana / add export 1 60\nana / add mail 5 10\n");
    fs::write(&file.0, &before).unwrap();
    assert_eq!(answers(&mut file.service(), &["next", "done mail"]), ["mail", "noted"]);
    let text = fs::read_to_string(&file.0).unwrap();
    let added = [noted("ana / runs mail"), noted("ana / done mail")].concat();
    assert_eq!(text, format!("{before}{added}"));
    assert_eq!(answers(&mut file.service(), &["next"]), ["export"]);

    fs::write(&file.0, text.replace("done mail #", "done mail  ")).unwrap();
    let refusal = Service::open(&file.0, &[ANA]).err().unwrap();
    assert!(refusal.starts_with("line 5 of the journal: the disk has changed it"), "{refusal}");
}

/// A lock that is a link would make a file where somebody else wants one, `/etc/nologin` for example.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_place_of_a_file_is_not_followed() {
    let (file, elsewhere) = (TestFile::new("link"), TestFile::new("elsewhere"));
    let lock = PathBuf::from(format!("{}.lock", file.0.display()));
    for ours in [&lock, &file.0] {
        let _ = fs::remove_file(ours);
        std::os::unix::fs::symlink(&elsewhere.0, ours).unwrap();
        let refusal = Service::open(&file.0, &[ANA]).err().unwrap();
        assert_eq!(refusal, format!("{}: a link is in the place of this file", file.0.display()));
        assert!(!elsewhere.0.exists());
        fs::remove_file(ours).unwrap();
    }
    fs::remove_file(lock).unwrap();
}

/// `job-queue serve … thesis.txt`, or a link in the place of the journal: the last line of a text without its end was cut, and the queue wrote there.
#[test]
fn breaking_a_file_that_is_no_journal_stays_as_it_is() {
    let file = TestFile::new("thesis");
    for text in ["years of work", "years\nof work", "add export 1 60\n", "\n", &"\0".repeat(200)] {
        fs::write(&file.0, text).unwrap();
        let refusal = Service::open(&file.0, &[ANA]).err().unwrap();
        let words = "this is not a journal of jobs, and stays as it is";
        assert_eq!(refusal, format!("{}: {words}", file.0.display()));
        assert_eq!(fs::read_to_string(&file.0).unwrap(), text);
    }
    // Cut in its first line, before any job was sent.
    let zeros = "\0".repeat(FIRST_LINE.len());
    for cut in ["", "#", &FIRST_LINE[..FIRST_LINE.len() - 1], &zeros, &zeros[..9]] {
        fs::write(&file.0, cut).unwrap();
        assert_eq!(answers(&mut file.service(), &["add export 1 60"]), ["noted"], "{cut:?}");
        assert_eq!(file.jobs(), "ana / add export 1 60\n");
        assert_eq!(answers(&mut file.service(), &["next"]), ["export"]);
    }
}

/// What was noted once is taken again at the next start, whatever ran at that time: a queue that refuses its own journal never starts again.
#[test]
fn inverse_the_queue_never_refuses_its_own_journal() {
    let file = TestFile::new("own");
    let mut service = file.service();
    assert_eq!(answers(&mut service, &["add export 1 60", "next"]), ["noted", "export"]);
    for number in 0..70 {
        assert_eq!(answers(&mut service, &[&format!("add page-{number} 1 1 export")]), ["noted"]);
    }
    drop(service);
    assert_eq!(answers(&mut file.service(), &["next", "done export"]), ["export", "noted"]);
}

/// Two computers and a stranger, through the network.
#[test]
fn breaking_who_has_no_key_gets_no_job() {
    let workshop = Workshop::open("stranger", &[ANA]).unwrap();
    let (ana, ben) =
        (workshop.keys_of_a_person("ana").unwrap(), workshop.keys_of_a_person("ben").unwrap());
    let stranger = workshop.keys("stranger").unwrap();
    assert_eq!(workshop.asks(&ana, "add export 1 60"), "noted");
    assert_eq!(workshop.asks(&stranger, "next"), CallError::Refused.to_string());
    assert_eq!(workshop.asks(&ben, "next"), "export");
    // The name comes from the key: ana cannot end the job of ben by giving that name.
    let refusal = "the other end says no: `export` does not run at ana";
    assert_eq!(workshop.asks(&ana, "done export"), refusal);
    let refusal = "the other end says no: `export` does not run at ana/ben";
    assert_eq!(workshop.asks(&ana, "done export ben"), refusal);
    assert_eq!(workshop.asks(&ben, "done export"), "noted");
}

/// A worker that hangs up before it hears its answer: it asks again, and gets the same job.
#[test]
fn passing_a_job_survives_a_line_that_is_cut() {
    let workshop = Workshop::open("cut", &[ANA]).unwrap();
    let ana = workshop.keys_of_a_person("ana").unwrap();
    assert_eq!(workshop.asks(&ana, "add export 1 60"), "noted");
    let mut line = ana.call(&workshop.address.to_string(), &workshop.queue).unwrap();
    line.say("ask", b"next").unwrap();
    drop(line);
    assert_eq!(workshop.asks(&ana, "next"), "export");
    assert_eq!(workshop.asks(&ana, "done export"), "noted");
}

/// The list of thirty thousand jobs is longer than what one message holds: the call was cut, and nobody saw what waits.
#[test]
fn passing_a_list_of_a_hundred_thousand_jobs_comes_whole() {
    const JOBS: usize = 100_000;
    let mut journal = FIRST_LINE_OF_BEFORE.to_owned();
    for number in 0..JOBS {
        writeln!(journal, "ana / add export-{number:06} 5 60").unwrap();
    }
    let workshop = Workshop::open_on("long-list", &[ANA], &journal).unwrap();
    let ana = workshop.keys_of_a_person(ANA).unwrap();
    let list = workshop.asks(&ana, "list");
    assert_eq!(list.lines().count(), JOBS, "{}", &list[..list.len().min(200)]);
    assert_eq!(list.lines().next(), Some("export-000000 waits, sent by ana"));
    assert_eq!(list.lines().last(), Some("export-099999 waits, sent by ana"));
    // And one answer after the other on the same line.
    let mut line = ana.call(&workshop.address.to_string(), &workshop.queue).unwrap();
    assert_eq!(asked(&mut line, "list"), list);
    assert_eq!(asked(&mut line, "next"), "export-000000");
}

#[test]
fn derived_the_demonstration_says_what_the_page_shows() {
    let readme = include_str!("../README.md");
    let shown = demonstration::run().unwrap().join("\n");
    assert!(readme.contains(&shown), "{shown}");
}

/// A stolen key keeps the line that it had: taken out of the list, it asks nothing more, and the queue says so.
#[test]
fn breaking_a_key_that_was_taken_out_asks_nothing_more_on_an_open_line() {
    let workshop = Workshop::open("taken-key", &[ANA]).unwrap();
    let key = workshop.keys_of_a_person(ANA).unwrap();
    let mut line = key.call(&workshop.address.to_string(), &workshop.queue).unwrap();
    assert_eq!(asked(&mut line, "add export 1 60"), "noted");
    fs::remove_file(workshop.folder.join("people/ana.public")).unwrap();
    let refusal = "the other end says no: this key is no longer in the list";
    assert_eq!(asked(&mut line, "add wipe 999999 1"), refusal);
    assert_eq!(asked(&mut line, "next"), CallError::HungUp.to_string());
    let journal = fs::read_to_string(workshop.folder.join("journal")).unwrap();
    assert_eq!(journal, format!("{FIRST_LINE}{}", noted("ana / add export 1 60")));
}

/// The file may be called `ana kitchen.public`, and ana may have a worker in the kitchen: they are two.
#[test]
fn breaking_a_person_is_never_the_worker_of_another_one() {
    let file = TestFile::new("two-names");
    let mut service = file.service();
    answers(&mut service, &["add export 1 60", "add mail 5 10"]);
    assert_eq!(service.answer("ana kitchen", "next", 0).unwrap(), "mail");
    let words = "`mail` does not run at ana/kitchen";
    assert_eq!(answers(&mut service, &["done mail kitchen"]), [words]);
    assert_eq!(answers(&mut service, &["next kitchen"]), ["export"]);
    assert_eq!(
        answers(&mut service, &["next the kitchen"]),
        ["the kitchen: the name of a worker is one word"]
    );
    drop(service);
    // And after a start too.
    let mut service = file.service();
    assert_eq!(answers(&mut service, &["done mail kitchen"]), [words]);
    assert_eq!(service.answer("ana kitchen", "done mail", 0).unwrap(), "noted");
}

/// One key, stolen perhaps, opens lines until there are none left. The others still come in, and the queue says who it was.
#[test]
fn breaking_one_key_never_takes_every_line() {
    let workshop = Workshop::open("every-line", &[ANA]).unwrap();
    let keys = ["ben", ANA].map(|name| workshop.keys_of_a_person(name).unwrap());
    let address = workshop.address.to_string();
    let open = |key: &Caller| key.call(&address, &workshop.queue).unwrap();
    let mut held: Vec<_> = (0..MOST_LINES_OF_ONE).map(|_| open(&keys[0])).collect();
    for line in &mut held {
        assert_eq!(asked(line, "list"), "");
    }
    let refusal = "the other end says no: ben has 16 lines open, and gets no more";
    for _ in 0..3 {
        assert_eq!(asked(&mut open(&keys[0]), "list"), refusal);
    }
    assert_eq!(workshop.asks(&keys[1], "add export 1 60"), "noted");
    let told = workshop.told.lock().unwrap();
    assert_eq!(
        told.iter()
            .filter(|line| line.ends_with("ben has 16 lines open, and gets no more"))
            .count(),
        3
    );
    drop(told);
    // A line that ends leaves its place.
    held.pop().unwrap().hang_up().unwrap();
    let started = Instant::now();
    while asked(&mut open(&keys[0]), "list") == refusal {
        assert!(started.elapsed().as_secs() < 20);
    }
}

/// Of a machine that only works, a thief gets no way to command the others.
#[test]
fn breaking_who_works_sends_no_job_and_cancels_none() {
    let file = TestFile::new("roles");
    let mut service = file.service();
    answers(&mut service, &["add export 1 60"]);
    for question in ["add wipe 999999 1", "cancel export"] {
        let refused = service.answer("ben", question, 0).unwrap_err();
        let words = "ben takes jobs, and may not send or cancel any";
        assert!(matches!(refused, Trouble::Refused(found) if found == words));
    }
    assert_eq!(service.answer("ben", "list", 0).unwrap(), "export waits, sent by ana");
    assert_eq!(service.answer("ben", "next", 0).unwrap(), "export");
    assert_eq!(service.answer("ben", "done export", 0).unwrap(), "noted");
    assert_eq!(file.jobs(), "ana / add export 1 60\nben / runs export\nben / done export\n");
}

/// A name with a letter too many would leave somebody without the right that they were given.
#[test]
fn breaking_a_sender_without_a_key_is_told_at_the_start() {
    let workshop = Workshop::open("senders", &[]).unwrap();
    workshop.keys_of_a_person("office").unwrap();
    let people = workshop.folder.join("people");
    assert_eq!(senders_among(&people, "office").unwrap(), ["office"]);
    let refused = senders_among(&people, "office,anna").unwrap_err();
    assert!(refused.starts_with("anna may send jobs, and has no key here: "), "{refused}");
}

/// Two years of nights are done, and still known by their names: whoever asks does not wait while each of them is looked at.
#[test]
fn derived_what_is_done_is_not_in_the_way() {
    let mut queue = Queue::new();
    for number in 0..100_000 {
        queue.add(&format!("invoice-{number} 9 1"), ANA).unwrap();
        queue.was_done(&format!("invoice-{number}")).unwrap();
    }
    queue.add("mail 1 1", ANA).unwrap();
    let started = Instant::now();
    for _ in 0..10_000 {
        assert_eq!(queue.next(ANA, 0).unwrap().unwrap(), "mail");
        queue.give_back("mail", ANA).unwrap();
    }
    assert!(started.elapsed().as_millis() < 1_000, "{:?}", started.elapsed());
}

/// Another thread starts programs, and each has a copy of our lock for an instant: the journal that we had just closed was said to be used by another queue.
#[cfg(unix)]
#[test]
fn neutral_a_journal_that_was_let_go_is_free_while_programs_start() {
    let file = TestFile::new("starting");
    let refusals: Vec<String> = starting::while_programs_start(|| {
        (0..2_000).filter_map(|_| journal::Journal::open(&file.0).err()).collect()
    });
    assert_eq!(refusals, Vec::<String>::new());
}

/// A file that is refused is let go as well: the next one who opens it learns what is wrong with it, and not that it is used.
#[cfg(unix)]
#[test]
fn breaking_a_file_that_was_refused_is_free_while_programs_start() {
    let file = TestFile::new("refused-starting");
    fs::write(&file.0, "years of work").unwrap();
    let mut refusals: Vec<String> = starting::while_programs_start(|| {
        (0..2_000).map(|_| Service::open(&file.0, &[ANA]).err().unwrap()).collect()
    });
    refusals.dedup();
    let words = "this is not a journal of jobs, and stays as it is";
    assert_eq!(refusals, [format!("{}: {words}", file.0.display())]);
}
