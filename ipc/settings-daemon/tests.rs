use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant, SystemTime};

use rustix::io::Errno;

use super::*;
use settings::Setting;

#[path = "../shared/test_folder.rs"]
mod test_folder;
use test_folder::make_folder_of_ours;

const LONG_ENOUGH: Duration = Duration::from_secs(20);
const COULD_ANSWER: &str = "others can write there, and could answer in the place of your service";

/// A folder of its own for each test, removed at the end.
struct Place(PathBuf);

impl Place {
    fn new(test: &str) -> Self {
        // A path to a socket takes 104 bytes at most.
        let folder = PathBuf::from("/tmp").join(format!("settings-{}-{test}", std::process::id()));
        make_folder_of_ours(&folder);
        Self(folder)
    }

    fn file(&self) -> PathBuf {
        self.0.join("settings.txt")
    }

    fn socket(&self) -> PathBuf {
        self.0.join("socket")
    }

    /// A daemon that serves the file, and a program that calls it.
    fn start(&self) -> Caller {
        let settings = Arc::new(Settings::open(&self.file()).unwrap());
        let door = open_door(&self.socket()).unwrap();
        thread::spawn(move || serve(&door, "settings-daemon", || settings.clone()));
        self.call()
    }

    fn call(&self) -> Caller {
        Caller::new(&self.socket(), Some(LONG_ENOUGH)).unwrap()
    }

    /// One that starts in another process: until it listens, there is no socket, or nobody behind the one that is there.
    fn wait_for_a_daemon(&self) {
        let refusals = [Errno::NOENT, Errno::CONNREFUSED]
            .map(|reason| format!("{}: {}", self.socket().display(), std::io::Error::from(reason)));
        let started = Instant::now();
        while let Err(refusal) = Caller::new(&self.socket(), Some(LONG_ENOUGH)) {
            assert!(refusals.contains(&refusal) && started.elapsed() < LONG_ENOUGH, "{refusal}");
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// What another program hears of a setting.
    fn watch(&self, name: &'static str) -> Receiver<String> {
        let (socket, (sender, heard)) = (self.socket(), channel());
        thread::spawn(move || {
            let hear = |value: &str| sender.send(value.to_owned()).unwrap_or_default();
            watch(&socket, name, hear, |_| {})
        });
        heard
    }

    /// Writes the file as an editor does, and says that this was done long enough ago.
    fn write_by_hand(&self, text: &str) {
        fs::write(self.file(), text).unwrap();
        let file = fs::File::options().write(true).open(self.file()).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(5)).unwrap();
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn setting(version: u64, value: &str) -> Setting {
    Setting { version, value: value.to_owned() }
}

fn now(daemon: &Caller, name: &str) -> Setting {
    read(daemon, name, UNKNOWN_VERSION).unwrap()
}

fn refusal_of(door: Result<socket::Door, String>) -> String {
    door.err().unwrap()
}

#[test]
fn passing_one_program_sets_and_another_reads() {
    let place = Place::new("passing");
    let daemon = place.start();
    set(&daemon, "theme", "dark").unwrap();
    assert_eq!(now(&place.call(), "theme"), setting(1, "dark"));
}

#[test]
fn passing_who_waits_hears_of_the_change_at_once() {
    let place = Place::new("watching");
    let daemon = place.start();
    set(&daemon, "theme", "dark").unwrap();
    let heard = place.watch("theme");
    assert_eq!(heard.recv_timeout(LONG_ENOUGH).unwrap(), "dark");
    // Another setting is not the news that it waits for.
    set(&daemon, "volume", "3").unwrap();
    assert!(heard.recv_timeout(Duration::from_millis(100)).is_err());
    set(&daemon, "theme", "light").unwrap();
    assert_eq!(heard.recv_timeout(LONG_ENOUGH).unwrap(), "light");
}

#[test]
fn breaking_what_does_not_fit_on_a_line_is_refused() {
    let place = Place::new("breaking");
    let daemon = place.start();
    set(&daemon, "theme", "dark").unwrap();
    for (name, value) in [("", "x"), ("a=b", "x"), ("a\nb", "x"), ("theme", "two\nlines")] {
        let refused = in_words(set(&daemon, name, value).unwrap_err());
        assert_eq!(refused, "a setting is one line, and its name has no =");
    }
    assert_eq!(fs::read_to_string(place.file()).unwrap(), "theme=dark\n");
    place.write_by_hand("theme=dark\nvolume\n");
    // By hand, the file has a mistake: it is told, and nobody writes over it.
    let refused = in_words(set(&daemon, "theme", "light").unwrap_err());
    assert!(refused.ends_with("settings.txt, line 2: name=value"), "{refused}");
    place.write_by_hand("theme=dark\nvolume=3\ntheme=light\n");
    let refused = in_words(set(&daemon, "theme", "blue").unwrap_err());
    assert!(refused.ends_with("settings.txt, line 3: theme is there twice"), "{refused}");
    assert_eq!(now(&daemon, "theme"), setting(1, "dark"));
}

/// Forty at the same time, where the socket of a dead one is still there: one of them answers, and the others say why they do not.
#[test]
fn breaking_two_daemons_never_answer_on_one_socket() {
    let place = Place::new("second");
    for _ in 0..40 {
        drop(UnixListener::bind(place.socket()).unwrap());
        let opened: Vec<_> = thread::scope(|scope| {
            let opening = [0; 4].map(|_| scope.spawn(|| open_door(&place.socket())));
            opening.into_iter().map(|opening| opening.join().unwrap()).collect()
        });
        assert_eq!(opened.iter().filter(|opened| opened.is_ok()).count(), 1);
        drop(opened);
        fs::remove_file(place.socket()).unwrap();
    }
    let _first = open_door(&place.socket()).unwrap();
    assert!(refusal_of(open_door(&place.socket())).ends_with("another program answers there"));
}

/// Who shares the folder with us makes a link of one of our locks: we would make a file where they want one.
#[test]
fn breaking_a_link_in_the_place_of_a_lock_makes_no_file() {
    let place = Place::new("lock");
    let elsewhere = place.0.join("elsewhere");
    let words = "a link is in the place of this file";
    for lock in ["socket.lock", "settings.txt.lock"] {
        std::os::unix::fs::symlink(&elsewhere, place.0.join(lock)).unwrap();
    }
    let refused = refusal_of(open_door(&place.socket()));
    assert_eq!(refused, format!("{}: {words}", place.0.join("socket.lock").display()));
    let refused = Settings::open(&place.file()).err().unwrap();
    assert!(refused.ends_with(&format!("settings.txt.lock: {words}")), "{refused}");
    assert!(!elsewhere.exists());
}

/// The system has a short limit here, 103 letters or 107, and its own words for it name a constant of the C language.
#[test]
fn breaking_a_socket_with_too_long_a_name_is_told_so() {
    let place = Place::new("long");
    let socket = place.0.join("s".repeat(120));
    let words =
        "too long for a socket: its name has some hundred letters at most, folders included";
    let expected = format!("{}: {words}", socket.display());
    assert_eq!(refusal_of(open_door(&socket)), expected);
    assert_eq!(Caller::new(&socket, None).err().unwrap(), expected);
    assert_eq!(fs::read_dir(&place.0).unwrap().count(), 0);
}

/// Whoever can write in the folder of the socket, or in one above it, can put another socket in its place. On a Mac, every account is in one group.
#[test]
fn breaking_a_place_where_others_can_write_is_refused_by_both_sides() {
    let place = Place::new("others");
    let whole = place.0.canonicalize().unwrap();
    let inside = place.0.join("inside");
    make_folder_of_ours(&inside);
    for (rights, socket) in [
        (0o777, place.socket()),
        (0o775, place.socket()),
        (0o1777, place.socket()),
        (0o777, inside.join("socket")),
        (0o775, inside.join("socket")),
    ] {
        fs::set_permissions(&place.0, fs::Permissions::from_mode(rights)).unwrap();
        let folder = whole.display();
        let expected = format!("{folder}: {COULD_ANSWER}: chmod go-w \"{folder}\"");
        assert_eq!(refusal_of(open_door(&socket)), expected, "{rights:o}");
        assert_eq!(Caller::new(&socket, None).err().unwrap(), expected, "{rights:o}");
    }
    assert_eq!(fs::read_dir(&inside).unwrap().count(), 0);
    // Not ours to close.
    let shared = PathBuf::from("/tmp").canonicalize().unwrap();
    let expected = format!("{}: {COULD_ANSWER}: take a folder of your own", shared.display());
    let socket = shared.join(format!("settings-{}.sock", std::process::id()));
    assert_eq!(refusal_of(open_door(&socket)), expected);
    assert_eq!(Caller::new(&socket, None).err().unwrap(), expected);
}

/// In `/tmp`, everybody can write, and nobody can move what belongs to another one: a folder of ours is ours there.
#[test]
fn neutral_a_folder_of_ours_in_a_shared_one_is_good() {
    let place = Place::new("shared");
    let ours = place.0.join("ours");
    make_folder_of_ours(&ours);
    fs::set_permissions(&place.0, fs::Permissions::from_mode(0o1777)).unwrap();
    let _door = open_door(&ours.join("socket")).unwrap();
}

#[test]
fn breaking_a_file_in_the_place_of_the_socket_stays_as_it_is() {
    let place = Place::new("notes");
    fs::write(place.socket(), "my notes").unwrap();
    assert!(refusal_of(open_door(&place.socket())).ends_with("there is a file already"));
    assert_eq!(fs::read_to_string(place.socket()).unwrap(), "my notes");
    assert!(!place.0.join("socket.lock").exists()); // nothing beside your file either
    fs::remove_file(place.socket()).unwrap();
    let _door = open_door(&place.socket()).unwrap();
    let mode = fs::metadata(place.socket()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn neutral_a_setting_that_nobody_set_is_said_to_be_so() {
    let place = Place::new("neutral");
    assert_eq!(now(&place.start(), "theme"), setting(0, ""));
    assert!(!place.file().exists());
}

/// A thousand programs that were killed while they waited cost the daemon nothing.
#[test]
fn neutral_who_leaves_is_no_longer_waited_for() {
    let place = Place::new("leaving");
    let settings = Arc::new(Settings::open(&place.file()).unwrap());
    let door = open_door(&place.socket()).unwrap();
    let served = Arc::clone(&settings);
    thread::spawn(move || serve(&door, "settings-daemon", || served.clone()));
    let before = Arc::strong_count(&settings);
    for _ in 0..20 {
        let caller = place.call();
        let waiting = Arc::clone(&caller.connection);
        thread::spawn(move || read(&caller, "theme", 0).map_err(|_| ()));
        thread::sleep(Duration::from_millis(5));
        waiting.close(); // what the system does when a program is killed
    }
    let started = Instant::now();
    while Arc::strong_count(&settings) > before {
        assert!(started.elapsed() < LONG_ENOUGH, "{} are held", Arc::strong_count(&settings));
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn inverse_the_settings_come_back_with_another_daemon() {
    let place = Place::new("inverse");
    let settings = Settings::open(&place.file()).unwrap();
    let values = [("greeting", "a = b, 日本"), ("empty", ""), ("ending", "with a return\r")];
    for (name, value) in values {
        settings.set(name, value).unwrap();
    }
    // The first one was killed: its socket is still there.
    drop(settings);
    drop(UnixListener::bind(place.socket()).unwrap());
    let daemon = place.start();
    for (name, value) in values {
        assert_eq!(now(&daemon, name), setting(1, value));
    }
}

#[test]
fn derived_changes_made_together_are_all_kept() {
    let place = Place::new("derived");
    let daemon = place.start();
    thread::scope(|scope| {
        for number in 0..10 {
            let program = place.call();
            scope.spawn(move || {
                for value in 0..10 {
                    set(&program, &format!("name{number}"), &value.to_string()).unwrap();
                }
            });
        }
    });
    for number in 0..10 {
        assert_eq!(now(&daemon, &format!("name{number}")), setting(10, "9"));
    }
    assert_eq!(fs::read_to_string(place.file()).unwrap().lines().count(), 10);
}

/// As many files as the system gives to this daemon, and the double of programs that watch: whoever sets something waits for its turn, and all of them hear.
#[test]
fn breaking_more_programs_than_files_all_hear_of_a_change() {
    let place = Place::new("crowd");
    let mut command = Command::new("sh");
    let command = command.args(["-c", "ulimit -n 64; exec \"$0\" \"$@\""]);
    let command = command.arg(std::env::current_exe().unwrap());
    let command = command.args(["--exact", "tests::derived_the_daemon_of_the_other_test"]);
    let command = command.env("FOLDER_TO_SERVE", &place.0).stdout(Stdio::null());
    let _daemon = Running(command.stderr(Stdio::null()).spawn().unwrap());
    place.wait_for_a_daemon();
    let watching: Vec<_> = (0..12).map(|_| place.watch("theme")).collect();
    thread::scope(|scope| {
        // Those who come and go take what is left, and more.
        for _ in 0..30 {
            scope.spawn(|| assert_eq!(now(&place.call(), "volume"), setting(0, "")));
        }
        scope.spawn(|| set(&place.call(), "theme", "dark").unwrap());
    });
    for heard in watching {
        assert_eq!(heard.recv_timeout(LONG_ENOUGH).unwrap(), "dark");
    }
}

/// Each would write over what the other keeps, whatever their sockets, and whatever the name that they use for the file.
#[test]
fn breaking_two_daemons_never_keep_one_file() {
    let place = Place::new("file");
    let settings = Settings::open(&place.file()).unwrap();
    settings.set("theme", "dark").unwrap();
    std::os::unix::fs::symlink(place.file(), place.0.join("link")).unwrap();
    for name in ["settings.txt", "link"] {
        let refused = Settings::open(&place.0.join(name)).err().unwrap();
        assert!(refused.ends_with("settings.txt: another program holds it"), "{refused}");
    }
    drop(settings);
    // By its other name, the file is changed, and the link stays one.
    Settings::open(&place.0.join("link")).unwrap().set("volume", "3").unwrap();
    assert!(fs::symlink_metadata(place.0.join("link")).unwrap().is_symlink());
    assert_eq!(fs::read_to_string(place.file()).unwrap(), "theme=dark\nvolume=3\n");
}

/// Somebody adds a line with an editor, changes another, and takes one away, while the programs run.
#[test]
fn neutral_what_is_written_by_hand_is_kept_and_told() {
    let place = Place::new("hand");
    let daemon = place.start();
    for (name, value) in [("theme", "dark"), ("volume", "3"), ("old", "1")] {
        set(&daemon, name, value).unwrap();
    }
    let heard = place.watch("theme");
    assert_eq!(heard.recv_timeout(LONG_ENOUGH).unwrap(), "dark");
    place.write_by_hand("theme=light\nprinter=hp\n\nvolume=3");
    set(&daemon, "volume", "4").unwrap();
    assert_eq!(heard.recv_timeout(LONG_ENOUGH).unwrap(), "light");
    let lines = "theme=light\nprinter=hp\n\nvolume=4\n";
    assert_eq!(fs::read_to_string(place.file()).unwrap(), lines);
    assert_eq!((now(&daemon, "volume"), now(&daemon, "old")), (setting(2, "4"), setting(0, "")));
    // Removed by mistake, the file comes back with everything.
    fs::remove_file(place.file()).unwrap();
    set(&daemon, "old", "2").unwrap();
    assert_eq!(now(&daemon, "old"), setting(3, "2"));
    assert_eq!(fs::read_to_string(place.file()).unwrap(), format!("{lines}old=2\n"));
}

/// It was closed once, for the password that is in it. Removed by mistake, it comes back closed.
#[test]
fn neutral_a_file_that_comes_back_keeps_its_rights() {
    let place = Place::new("comes-back");
    place.write_by_hand("password=secret\n");
    let daemon = place.start();
    fs::set_permissions(place.file(), fs::Permissions::from_mode(0o600)).unwrap();
    set(&daemon, "theme", "dark").unwrap();
    fs::remove_file(place.file()).unwrap();
    for theme in ["light", "blue"] {
        set(&daemon, "theme", theme).unwrap();
        assert_eq!(fs::metadata(place.file()).unwrap().permissions().mode() & 0o777, 0o600);
    }
    assert_eq!(fs::read_to_string(place.file()).unwrap(), "password=secret\ntheme=blue\n");
}

/// Most people write `theme = red`, as in the files of other programs. It is the theme, and not a setting whose name ends with a space.
#[test]
fn neutral_spaces_around_the_equals_sign_are_not_part_of_the_name() {
    let place = Place::new("spaces");
    let daemon = place.start();
    set(&daemon, "theme", "dark").unwrap();
    let heard = place.watch("theme");
    assert_eq!(heard.recv_timeout(LONG_ENOUGH).unwrap(), "dark");
    place.write_by_hand("# mine\ntheme = red \n\tvolume =3\nprinter= hp\n");
    set(&daemon, "font", "12").unwrap();
    assert_eq!(heard.recv_timeout(LONG_ENOUGH).unwrap(), "red");
    assert_eq!(now(&daemon, "volume").value, "3");
    // Without a space before the sign, a program wrote it: what it wrote is what it reads.
    assert_eq!(now(&daemon, "printer").value, " hp");
    // Its line is found again, and not doubled.
    set(&daemon, "theme", "blue").unwrap();
    let lines = "# mine\ntheme=blue\n\tvolume =3\nprinter= hp\nfont=12\n";
    assert_eq!(fs::read_to_string(place.file()).unwrap(), lines);
    // `theme = red` and `theme=blue`: which one?
    place.write_by_hand("theme = red\ntheme=blue\n");
    let refused = in_words(set(&daemon, "font", "13").unwrap_err());
    assert!(refused.ends_with("settings.txt, line 2: theme is there twice"), "{refused}");
    place.write_by_hand("theme=blue\n = red\n");
    let refused = in_words(set(&daemon, "font", "13").unwrap_err());
    assert!(refused.ends_with("settings.txt, line 2: name=value"), "{refused}");
    place.write_by_hand("theme=blue\n");
    for name in ["theme ", "\ttheme", " "] {
        let refused = in_words(set(&daemon, name, "red").unwrap_err());
        assert_eq!(refused, format!("{name}: take away the spaces around this name"));
    }
}

/// Whoever writes a comment, or puts things in order, finds them again.
#[test]
fn neutral_comments_and_the_order_of_the_lines_stay() {
    let place = Place::new("comments");
    place.write_by_hand("# the window\ntheme=dark\n\n#volume=9\nvolume=3\n# theme=old\n");
    let settings = Settings::open(&place.file()).unwrap();
    settings.set("volume", "4").unwrap();
    settings.set("printer", "hp # upstairs").unwrap();
    let expected =
        "# the window\ntheme=dark\n\n#volume=9\nvolume=4\n# theme=old\nprinter=hp # upstairs\n";
    assert_eq!(fs::read_to_string(place.file()).unwrap(), expected);
    let refused = settings.set("#theme", "light").unwrap_err();
    assert_eq!(refused, "#theme: a line that starts with # is a comment");
    assert_eq!(fs::read_to_string(place.file()).unwrap(), expected);
}

/// Killed in the middle of a writing, a daemon leaves half a file, with a password in it perhaps. The next one takes it away.
#[test]
fn derived_what_a_killed_daemon_left_goes_away() {
    let place = Place::new("left");
    place.write_by_hand("password=hush\n");
    let left = "settings.txt.0123456789abcdef.unfinished";
    let yours = [
        "settings.txt.backup",
        "settings.txt.bad.unfinished",
        "other.txt.0123456789abcdef.unfinished",
    ];
    for name in [&[left][..], &yours].concat() {
        fs::write(place.0.join(name), "password=hu").unwrap();
    }
    let settings = Settings::open(&place.file()).unwrap();
    assert!(!place.0.join(left).exists());
    assert!(yours.iter().all(|name| place.0.join(name).exists()));
    settings.set("password", "hush hush").unwrap();
    assert_eq!(fs::read_to_string(place.file()).unwrap(), "password=hush hush\n");
}

/// Somebody else can write in the folder, and knows under which name the settings are written first: a link there would make us write over another file.
#[test]
fn breaking_a_link_that_waits_for_us_is_never_followed() {
    let place = Place::new("trap");
    let mine = place.0.join("my-letter.txt");
    fs::write(&mine, "dear Ada").unwrap();
    let settings = Settings::open(&place.file()).unwrap();
    let known_name = format!("settings.txt.{}.unfinished", std::process::id());
    std::os::unix::fs::symlink(&mine, place.0.join(known_name)).unwrap();
    settings.set("theme", "dark").unwrap();
    assert_eq!(fs::read_to_string(&mine).unwrap(), "dear Ada");
    assert_eq!(fs::read_to_string(place.file()).unwrap(), "theme=dark\n");
    assert!(!fs::symlink_metadata(place.file()).unwrap().is_symlink());
}

/// A password is among the settings, and the file is for one person alone: it stays so when it is written again.
#[test]
fn neutral_a_file_that_others_cannot_read_stays_so() {
    let place = Place::new("rights");
    let settings = Settings::open(&place.file()).unwrap();
    settings.set("password", "hush").unwrap();
    for mode in [0o600, 0o640] {
        fs::set_permissions(place.file(), fs::Permissions::from_mode(mode)).unwrap();
        settings.set("password", &format!("hush {mode}")).unwrap();
        let found = fs::metadata(place.file()).unwrap().permissions().mode() & 0o777;
        assert_eq!(found, mode, "{found:o}");
    }
}

/// An editor has emptied the file, and has not written it yet: whoever sets something at this moment waits.
#[test]
fn breaking_a_file_that_an_editor_is_writing_is_waited_for() {
    let place = Place::new("editor");
    let settings = Settings::open(&place.file()).unwrap();
    settings.set("theme", "dark").unwrap();
    fs::write(place.file(), "").unwrap();
    settings.look().unwrap();
    let (says, is_there) = channel();
    let editor = thread::spawn({
        let file = place.file();
        move || {
            says.send(()).unwrap();
            thread::sleep(Duration::from_millis(500));
            fs::write(file, "theme=dark\nprinter=hp\n").unwrap();
        }
    });
    is_there.recv().unwrap();
    settings.set("volume", "3").unwrap();
    editor.join().unwrap();
    let lines = "theme=dark\nprinter=hp\nvolume=3\n";
    assert_eq!(fs::read_to_string(place.file()).unwrap(), lines);
}

/// The daemon is killed, and another one starts: those who watch hear of the next change, and not twice of the last one.
#[test]
fn inverse_who_watches_goes_on_with_the_next_daemon() {
    let place = Place::new("next");
    let start = || {
        let mut command = Command::new(std::env::current_exe().unwrap());
        let command = command.args(["--exact", "tests::derived_the_daemon_of_the_other_test"]);
        let command = command.env("FOLDER_TO_SERVE", &place.0).stdout(Stdio::null());
        let daemon = Running(command.stderr(Stdio::null()).spawn().unwrap());
        place.wait_for_a_daemon();
        daemon
    };
    let first = start();
    set(&place.call(), "theme", "dark").unwrap();
    let heard = place.watch("theme");
    assert_eq!(heard.recv_timeout(LONG_ENOUGH).unwrap(), "dark");
    drop(first);
    let _second = start();
    thread::sleep(Duration::from_millis(1_500)); // it has called again by then
    set(&place.call(), "theme", "light").unwrap();
    assert_eq!(heard.recv_timeout(LONG_ENOUGH).unwrap(), "light");
}

/// Killed when this goes, as `kill -9` does it.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill().and_then(|()| self.0.wait()); // it may have ended by itself
    }
}

/// Not a test of its own: the daemon that the one above starts and kills.
#[test]
fn derived_the_daemon_of_the_other_test() {
    if let Some(folder) = std::env::var_os("FOLDER_TO_SERVE") {
        let folder = Path::new(&folder);
        let settings = Arc::new(Settings::open(&folder.join("settings.txt")).unwrap());
        let door = open_door(&folder.join("socket")).unwrap();
        serve(&door, "settings-daemon", || settings.clone());
    }
}
