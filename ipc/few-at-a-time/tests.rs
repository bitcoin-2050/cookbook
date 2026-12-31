use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::Instant;

use super::*;
use places::{Claim, Place};

#[path = "../shared/test_folder.rs"]
mod test_folder;
use test_folder::make_folder_of_ours;

const LONG_ENOUGH: Duration = Duration::from_secs(20);
const A_MOMENT: Duration = Duration::from_millis(200);

/// A folder for a socket, removed at the end.
struct Office(PathBuf);

impl Office {
    fn new(test: &str) -> Self {
        // A path to a socket takes 104 bytes at most.
        let folder = PathBuf::from("/tmp").join(format!("places-{}-{test}", std::process::id()));
        make_folder_of_ours(&folder);
        Self(folder)
    }

    fn socket(&self) -> PathBuf {
        self.0.join("socket")
    }

    fn open(self, places: &[&str]) -> Self {
        let door = open_door(&self.socket()).unwrap();
        let places = Places::of(places).unwrap();
        thread::spawn(move || places.serve(&door));
        self
    }

    /// The program of the tests again, as another process, that can be killed. It plays one test, that does what `task` says.
    fn start(&self, task: &str, socket: &str) -> Running {
        let mut command = Command::new(std::env::current_exe().unwrap());
        let command = command.args(["--exact", task, "--nocapture"]).env(socket, self.socket());
        Running(command.stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap())
    }

    fn start_a_server(&self) -> Running {
        self.start("tests::derived_the_server_of_the_other_test", "SOCKET_TO_SERVE")
    }

    /// One that the system gives no more files than this, whatever it asks.
    fn start_a_server_with_files(&self, count: u32) -> Running {
        let mut command = Command::new("sh");
        let command = command.args(["-c", &format!("ulimit -n {count}; exec \"$0\" \"$@\"")]);
        let command = command.arg(std::env::current_exe().unwrap());
        let command = command.args(["--exact", "tests::derived_the_server_of_the_other_test"]);
        let command = command.env("SOCKET_TO_SERVE", self.socket());
        Running(command.stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap())
    }

    /// Another program that waits for a place: gives it once it has it.
    fn ask(&self, name: &str) -> Receiver<Place> {
        let (socket, name) = (self.socket(), name.to_owned());
        let (sender, place) = channel();
        thread::spawn(move || sender.send(take(&socket, &name).unwrap()));
        place
    }

    fn look(&self) -> String {
        look(&Caller::new(&self.socket(), Some(PATIENCE)).unwrap()).unwrap()
    }

    fn wait_for(&self, expected: &str) {
        let started = Instant::now();
        while self.look() != expected {
            assert!(started.elapsed() < LONG_ENOUGH, "{}", self.look());
            thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Office {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Killed when this goes, as `kill -9` does it.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill().and_then(|()| self.0.wait()); // it may have ended by itself
    }
}

fn has_no_place(asked: &Receiver<Place>) -> bool {
    matches!(asked.recv_timeout(A_MOMENT), Err(RecvTimeoutError::Timeout))
}

#[test]
fn passing_the_third_waits_until_one_of_two_has_finished() {
    let office = Office::new("passing").open(&["video=2"]);
    let first = office.ask("video").recv_timeout(LONG_ENOUGH).unwrap();
    let _second = office.ask("video").recv_timeout(LONG_ENOUGH).unwrap();
    let third = office.ask("video");
    assert!(has_no_place(&third));
    drop(first);
    third.recv_timeout(LONG_ENOUGH).unwrap();
}

#[test]
fn passing_those_who_wait_are_served_in_their_order() {
    let office = Office::new("order").open(&["video=1"]);
    let mut held = office.ask("video").recv_timeout(LONG_ENOUGH).unwrap();
    let mut waiting = Vec::new();
    for count in 1..=5 {
        waiting.push(office.ask("video"));
        office.wait_for(&format!("video: taken 1 of 1, waiting {count}"));
    }
    for asked in waiting {
        drop(held);
        held = asked.recv_timeout(LONG_ENOUGH).unwrap();
    }
}

/// What the system does for a program that is killed: it closes its line, and nothing more.
#[test]
fn breaking_who_is_killed_leaves_the_queue_and_the_place() {
    let office = Office::new("killed").open(&["video=1"]);
    let held = office.ask("video").recv_timeout(LONG_ENOUGH).unwrap();
    let caller = Caller::new(&office.socket(), None).unwrap();
    let line = caller.connection.clone();
    thread::spawn(move || places::ask(&caller, "video", Claim::waiting_from_now()).map_err(|_| ()));
    office.wait_for("video: taken 1 of 1, waiting 1");
    line.close();
    office.wait_for("video: taken 1 of 1, waiting 0");
    drop(held);
    office.wait_for("video: taken 0 of 1, waiting 0");
}

#[test]
fn breaking_a_name_that_nobody_gave_is_refused_with_those_that_are_there() {
    let office = Office::new("name").open(&["video=2", "backup=1"]);
    let refused = take(&office.socket(), "vidéo").err().unwrap();
    assert_eq!(refused, "nothing is called vidéo here: backup, video");
    for (word, reason) in [
        ("video", "video: say it as video=3"),
        ("video=0", "video=0: say it as video=3"),
        ("=3", "=3: say it as video=3"),
        ("video=many", "video=many: say it as video=3"),
        ("video=3=4", "video=3=4: say it as video=3"),
    ] {
        assert_eq!(Places::of(&[word]).err().unwrap(), reason);
    }
    let twice = Places::of(&["video=3", "video=2"]).err().unwrap();
    assert_eq!(twice, "video=2: this name comes twice");
    assert_eq!(Places::of(&[]).err().unwrap(), "how many places? Say it as video=3");
}

#[test]
fn neutral_another_name_does_not_wait() {
    let office = Office::new("neutral").open(&["video=1", "backup=1"]);
    let _video = office.ask("video").recv_timeout(LONG_ENOUGH).unwrap();
    drop(office.ask("backup").recv_timeout(LONG_ENOUGH).unwrap());
    assert!(has_no_place(&office.ask("video")));
}

/// The server is stopped while a backup runs, and another one starts: the next backup still waits.
#[test]
fn inverse_a_server_that_starts_again_hears_who_had_a_place() {
    let office = Office::new("restart");
    let first_server = office.start_a_server();
    let backup = office.ask("backup").recv_timeout(LONG_ENOUGH).unwrap();
    let before = office.ask("backup");
    office.wait_for("backup: taken 1 of 1, waiting 1");
    drop(first_server);
    let after = office.ask("backup");
    let _second_server = office.start_a_server();
    let started = Instant::now();
    while Caller::new(&office.socket(), Some(PATIENCE)).is_err() {
        assert!(started.elapsed() < LONG_ENOUGH);
        thread::sleep(Duration::from_millis(5));
    }
    office.wait_for("backup: taken 1 of 1, waiting 2");
    assert!(has_no_place(&before) && has_no_place(&after));
    thread::sleep(Duration::from_secs(2)); // past the time to come back
    assert!(has_no_place(&before) && has_no_place(&after));
    drop(backup);
    // They keep their turns: the one who waited before the restart comes first.
    let next = before.recv_timeout(LONG_ENOUGH).unwrap();
    assert!(has_no_place(&after));
    drop(next);
    after.recv_timeout(LONG_ENOUGH).unwrap();
}

/// The machine was busy for an hour, then the service was started again, and slowly: whoever waited still has their turn.
#[test]
fn inverse_a_long_wait_costs_nobody_their_turn() {
    let office = Office::new("long-wait");
    let first_server = office.start_a_server();
    let backup = office.ask("backup").recv_timeout(LONG_ENOUGH).unwrap();
    let (sender, waiting) = channel();
    let socket = office.socket();
    let patience = Duration::from_millis(50);
    thread::spawn(move || sender.send(places::take_within(&socket, "backup", patience)));
    office.wait_for("backup: taken 1 of 1, waiting 1");
    thread::sleep(3 * patience);
    drop(first_server);
    assert!(matches!(waiting.recv_timeout(6 * patience), Err(RecvTimeoutError::Timeout)));
    drop(backup);
    let _second_server = office.start_a_server();
    assert!(waiting.recv_timeout(LONG_ENOUGH).unwrap().is_ok());
}

/// Nobody ever started the service: the command says so, and does not wait for ever.
#[test]
fn breaking_a_server_that_was_never_there_is_told() {
    let office = Office::new("never");
    let refused = places::take_within(&office.socket(), "backup", Duration::from_millis(50));
    let error = refused.err().unwrap();
    assert!(error.starts_with(&format!("{}: ", office.socket().display())), "{error}");
}

/// Twenty programs have all the files that the system gives to this server, and forty more come: they wait at the door, and each has its place in the end.
#[test]
fn breaking_a_crowd_is_never_sent_away() {
    let office = Office::new("crowd");
    let _server = office.start_a_server_with_files(64);
    let patience = Duration::from_millis(500);
    drop(places::take_within(&office.socket(), "backup", LONG_ENOUGH).unwrap());
    let refused: Vec<String> = thread::scope(|scope| {
        let work = || {
            let place = places::take_within(&office.socket(), "backup", patience)?;
            thread::sleep(Duration::from_millis(30));
            drop(place);
            Ok(())
        };
        let programs = [0; 60].map(|_| scope.spawn(work));
        programs.into_iter().filter_map(|program| program.join().unwrap().err()).collect()
    });
    assert_eq!(refused, [""; 0]);
}

/// Those who wait at the door came after those who are inside: each has its turn, however small the room.
#[test]
fn derived_a_crowd_is_served_in_its_order() {
    let office = Office::new("crowd-order");
    let _server = office.start_a_server_with_files(64);
    let held = places::take_within(&office.socket(), "backup", LONG_ENOUGH).unwrap();
    let (sender, served) = channel();
    thread::scope(|scope| {
        for number in 0..40 {
            let (sender, socket) = (sender.clone(), office.socket());
            scope.spawn(move || {
                let place = take(&socket, "backup").unwrap();
                sender.send(number).unwrap();
                drop(place);
            });
            thread::sleep(Duration::from_millis(20));
        }
        thread::sleep(A_MOMENT);
        drop(held);
    });
    drop(sender);
    let order: Vec<i32> = served.iter().collect();
    assert_eq!(order, (0..40).collect::<Vec<_>>());
}

/// A door with too many people in front of it refuses the next one, as a service that is gone does. It is held all the same, and that tells them apart.
#[test]
fn breaking_a_service_that_is_full_is_not_taken_for_one_that_is_gone() {
    let office = Office::new("full");
    drop(UnixListener::bind(office.socket()).unwrap()); // calls are refused from now on
    let door = fs::File::create(office.0.join("socket.lock")).unwrap();
    door.lock().unwrap();
    let (sender, waiting) = channel();
    let (socket, patience) = (office.socket(), Duration::from_millis(50));
    thread::spawn(move || {
        sender.send(places::take_within(&socket, "backup", patience).map(|_| ()))
    });
    assert!(matches!(waiting.recv_timeout(10 * patience), Err(RecvTimeoutError::Timeout)));
    let call = || Caller::new(&office.socket(), Some(patience)).err().unwrap();
    let words = "no answer: it is frozen, or too many programs call it at once";
    assert_eq!(call(), format!("{}: {words}", office.socket().display()));
    door.unlock().unwrap();
    let refused = waiting.recv_timeout(LONG_ENOUGH).unwrap().unwrap_err();
    let is_refused = |words: &str| {
        words.starts_with(&format!("{}: Connection refused", office.socket().display()))
    };
    assert!(is_refused(&refused) && is_refused(&call()), "{refused}");
}

/// The backup runs as somebody else, and may not open the socket: it is told so, and does not wait for a place that never comes.
#[test]
fn breaking_who_may_not_call_is_told_at_once() {
    let office = Office::new("closed").open(&["backup=1"]);
    fs::set_permissions(office.socket(), fs::Permissions::from_mode(0o000)).unwrap();
    let (sender, told) = channel();
    let (socket, patience) = (office.socket(), Duration::from_millis(50));
    thread::spawn(move || {
        sender.send(places::take_within(&socket, "backup", patience).map(|_| ()))
    });
    let refused = told.recv_timeout(LONG_ENOUGH).expect("it waits").unwrap_err();
    let expected = format!("{}: Permission denied (os error 13)", office.socket().display());
    assert_eq!(refused, expected);
    assert_eq!(Caller::new(&office.socket(), Some(PATIENCE)).err().unwrap(), expected);
}

/// Another account of the machine could give places there, and learn what runs.
#[test]
fn breaking_no_place_is_asked_where_others_can_write() {
    let office = Office::new("open").open(&["backup=1"]);
    fs::set_permissions(&office.0, fs::Permissions::from_mode(0o775)).unwrap();
    let refused = take(&office.socket(), "backup").err().unwrap();
    let folder = office.0.canonicalize().unwrap();
    let folder = folder.display();
    let reason = "others can write there, and could answer in the place of your service";
    assert_eq!(refused, format!("{folder}: {reason}: chmod go-w \"{folder}\""));
}

/// Somebody may be at work since before this server: they have the time to say so, even when nothing says that there was another one.
#[test]
fn derived_a_new_server_gives_no_place_at_once() {
    let started = Instant::now();
    let office = Office::new("early").open(&["video=1"]);
    office.wait_for("video: taken 0 of 1, waiting 0");
    let _place = office.ask("video").recv_timeout(LONG_ENOUGH).unwrap();
    assert!(started.elapsed() >= Duration::from_secs(2));
}

/// As systemd does with `RuntimeDirectory`: the folder of the socket goes away with the service, and nothing says that there was one before.
#[test]
fn breaking_a_server_whose_folder_was_removed_gives_no_place_too_many() {
    let office = Office::new("folder");
    let first_server = office.start_a_server();
    let _backup = office.ask("backup").recv_timeout(LONG_ENOUGH).unwrap();
    drop(first_server);
    fs::remove_dir_all(&office.0).unwrap();
    make_folder_of_ours(&office.0);
    let _second_server = office.start_a_server();
    let too_many = office.ask("backup").recv_timeout(Duration::from_secs(4));
    assert!(matches!(too_many, Err(RecvTimeoutError::Timeout)));
}

/// Somebody kills the program that waits for the film, and not the conversion, which goes on.
#[test]
fn breaking_a_command_whose_program_was_killed_keeps_its_place() {
    let office = Office::new("orphan").open(&["backup=1"]);
    let holder = office.start("tests::derived_the_program_of_the_other_test", "SOCKET_TO_CALL");
    office.wait_for("backup: taken 1 of 1, waiting 0");
    let started = Instant::now();
    while !office.0.join("at-work").exists() {
        assert!(started.elapsed() < LONG_ENOUGH);
        thread::sleep(Duration::from_millis(5));
    }
    drop(holder);
    let next = office.ask("backup");
    assert!(has_no_place(&next));
    fs::write(office.0.join("end"), "").unwrap();
    next.recv_timeout(LONG_ENOUGH).unwrap();
}

/// Not a test of its own: the program that the one above kills. Its command works until a file says that it is over, or for twenty seconds.
#[test]
fn derived_the_program_of_the_other_test() {
    if let Some(socket) = std::env::var_os("SOCKET_TO_CALL") {
        let _place = take(Path::new(&socket), "backup").unwrap();
        let folder = Path::new(&socket).parent().unwrap();
        let script = "touch at-work; for turn in $(seq 400); do [ -f end ] || sleep 0.05; done";
        Command::new("sh").args(["-c", script]).current_dir(folder).status().unwrap();
    }
}

/// Not a test of its own: the server that the ones above start and kill.
#[test]
fn derived_the_server_of_the_other_test() {
    if let Some(socket) = std::env::var_os("SOCKET_TO_SERVE") {
        let door = open_door(Path::new(&socket)).unwrap();
        Places::of(&["backup=1"]).unwrap().serve(&door);
    }
}

#[test]
fn derived_ten_programs_are_never_more_than_three() {
    let office = Office::new("derived").open(&["video=3"]);
    let (running, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
    thread::scope(|scope| {
        for _ in 0..10 {
            scope.spawn(|| {
                for _ in 0..10 {
                    let place = take(&office.socket(), "video").unwrap();
                    most.fetch_max(running.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    thread::sleep(Duration::from_micros(500));
                    running.fetch_sub(1, Ordering::SeqCst);
                    drop(place);
                }
            });
        }
    });
    assert_eq!(most.load(Ordering::SeqCst), 3);
    office.wait_for("video: taken 0 of 3, waiting 0");
}

#[test]
fn derived_the_code_is_that_of_the_command() {
    let code = |script: &str| code_of(Command::new("sh").args(["-c", script]).status().unwrap());
    assert_eq!(code("exit 0"), ExitCode::SUCCESS);
    assert_eq!(code("exit 7"), ExitCode::from(7));
    assert_eq!(code("kill -TERM $$"), ExitCode::from(143));
}
