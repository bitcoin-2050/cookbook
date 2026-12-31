use bitcoin2050_partial_archives::ArchiveClasses;

use super::*;
use share::{LAST_DAYS, day_of, is_kept};

/// A folder of its own for each test, removed at the end.
struct Logs(PathBuf);

impl Logs {
    fn new(name: &str, files: &[&str]) -> Logs {
        let folder = std::env::temp_dir().join(format!("keep-logs-{}-{name}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for file in files {
            fs::write(folder.join(file), b"a line\n").unwrap();
        }
        Logs(folder)
    }

    /// A list as another server gives it, in a file of the folder.
    fn list(&self, name: &str, lines: &[String]) -> String {
        let path = self.0.join(name);
        fs::write(&path, lines.join("\n") + "\n").unwrap();
        path.to_str().unwrap().to_owned()
    }

    fn deleted(&self, share: &str, today: u32) -> Vec<String> {
        let logs = logs_of_others(&self.0, &ArchiveClasses::parse(share).unwrap(), today);
        let name = |log: PathBuf| log.file_name().unwrap().to_str().unwrap().to_owned();
        logs.unwrap().into_iter().map(name).collect()
    }
}

impl Drop for Logs {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const SHARES: [&str; 4] = ["4:0,1", "4:1,2", "4:2,3", "4:3,0"];

fn today() -> u32 {
    day_number(2026, 12, 26)
}

#[test]
fn passing_each_old_week_is_on_two_servers_of_four() {
    let shares = SHARES.map(|share| ArchiveClasses::parse(share).unwrap());
    for day in day_number(2024, 1, 1)..=today() - LAST_DAYS {
        let servers = shares.iter().filter(|share| is_kept(day, share, today())).count();
        assert_eq!(servers, 2, "{day}");
    }
}

#[test]
fn breaking_a_share_or_a_folder_that_makes_no_sense_is_refused() {
    let error = read_share("4:4").unwrap_err();
    assert_eq!(error, "4:4: of 4 parts, the last one is 3");
    let share = ArchiveClasses::parse("4:0").unwrap();
    let error = logs_of_others(Path::new("no such folder"), &share, today()).unwrap_err();
    let words_of_the_system = fs::read_dir("no such folder").unwrap_err();
    assert_eq!(error, format!("no such folder: {words_of_the_system}"));
}

#[test]
fn neutral_what_is_not_a_log_of_a_day_is_left_alone() {
    let names = [
        "readme.txt",
        "2026-13-01.log",
        "2026-02.log",
        "20260201.log",
        "2026-02-01 wedding.jpg",
        "2026-02-01-contract.pdf",
        "2026-02-01.log.txt",
        "12026-02-01.log",
        "é2026-02-01.log",
    ];
    let logs = Logs::new("neutral", &names);
    fs::create_dir(logs.0.join("2026-02-01")).unwrap();
    for share in SHARES {
        assert!(logs.deleted(share, today()).is_empty(), "{share}");
    }
    // The rule looks at none of them, and says so. With one log among them, it is at work.
    assert_eq!(count_without_a_day(&logs.0), Ok(names.len()));
    fs::write(logs.0.join("shop-2026-02-01.log.zst"), "").unwrap();
    assert_eq!(count_without_a_day(&logs.0), Ok(0));
}

#[test]
fn inverse_what_a_server_deletes_the_two_others_keep() {
    let names = ["2026-03-02.log", "shop-2026-03-10.log.zst", "2026-03-17.log", "2026-03-24.log"];
    let logs = Logs::new("inverse", &names);
    for name in names {
        let deleting = SHARES.iter().filter(|share| {
            logs.deleted(share, today()).iter().any(|deleted| deleted.as_str() == name)
        });
        assert_eq!(deleting.count(), 2, "{name}");
    }
    // The next day changes nothing for a log that was old already.
    assert_eq!(logs.deleted("4:0,1", today()), logs.deleted("4:0,1", today() + 1));
}

/// Three servers were full: one log is empty there, one is cut, one has another byte. The name alone would let the last good copy go.
#[test]
fn breaking_a_name_without_the_same_content_does_not_count() {
    let logs = Logs::new("content", &["2026-03-02.log"]);
    let log = logs.0.join("2026-03-02.log");
    let content = Content::of(&log).unwrap();
    assert_eq!(content.bytes, 7);
    let shown_by = |server: &str, text: &str| {
        let folder = logs.0.join(server);
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("2026-03-02.log"), text).unwrap();
        let everything = ArchiveClasses::parse("1:0").unwrap();
        logs.list(
            &format!("{server}.list"),
            &shown(&folder, &everything, "2026-03-02.log").unwrap(),
        )
    };
    let lists = [
        shown_by("empty", ""),
        shown_by("cut", "a li"),
        shown_by("changed", "a linE\n"),
        shown_by("whole", "a line\n"),
    ];
    let others = Others::read(&lists.each_ref().map(String::as_str)).unwrap();
    assert_eq!(others.count_of("2026-03-02.log", &content), 1);
    assert_eq!(others.count_of("2026-03-09.log", &content), 0);
    let sizes: Vec<u64> =
        others.who_differ("2026-03-02.log", &content).iter().map(|(_, bytes)| *bytes).collect();
    assert_eq!(sizes, [0, 4, 7]);
    let refused = delete(std::slice::from_ref(&log), &others).unwrap_err().to_string();
    assert_eq!(refused, "logs that two others should keep, and do not: 1");
    assert!(log.exists());

    let twice = [lists[3].clone(), logs.list("again.list", &[format!("{content} 2026-03-02.log")])];
    let others = Others::read(&twice.each_ref().map(String::as_str)).unwrap();
    delete(std::slice::from_ref(&log), &others).unwrap();
    assert!(!log.exists());
}

#[test]
fn breaking_a_list_that_proves_nothing_is_refused() {
    let logs = Logs::new("lists", &[]);
    let refusal = |lists: &[&str]| Others::read(lists).err().unwrap();
    let words_of_the_system = fs::read("no such list").unwrap_err();
    assert_eq!(refusal(&["no such list"]), format!("no such list: {words_of_the_system}"));
    let good = format!("7 {} 2026-03-02.log", "0".repeat(64));
    for line in
        ["2026-03-02.log", "7 2026-03-02.log", "7 0000 2026-03-02.log", "x 00 2026-03-02.log"]
    {
        let list = logs.list("web-2", &[good.clone(), line.to_owned()]);
        let words = format!("{list}, line 2: this is not what `keep-logs … show` says");
        assert_eq!(refusal(&[&list]), words);
    }
    // One server that is counted twice would be the last one to have the log.
    let list = logs.list("web-3", &[good]);
    let same = format!("{}/./web-3", logs.0.display());
    let words = format!("{same}: given twice, and each list is another server");
    assert_eq!(refusal(&[&list, &same]), words);
}

/// A server shows what it keeps, and says nothing of what it will delete itself. The names come with the folder that they have elsewhere.
#[test]
fn inverse_a_server_shows_what_its_share_keeps_and_nothing_else() {
    let names = ["2026-03-02.log", "2026-03-10.log", "2026-03-17.log", "2026-03-24.log"];
    let logs = Logs::new("shown", &names[..3]);
    fs::write(logs.0.join("notes.txt"), "mine").unwrap();
    let asked = names.map(|name| format!("/var/log/shop/{name}")).join("\n") + "\n../notes.txt\n";
    for share in SHARES {
        let share = ArchiveClasses::parse(share).unwrap();
        let told = shown(&logs.0, &share, &asked).unwrap();
        let goes = logs_of_others(&logs.0, &share, today()).unwrap();
        let goes = |name: &str| goes.iter().any(|log| log.ends_with(name));
        let expected: Vec<&str> = names[..3].iter().copied().filter(|name| !goes(name)).collect();
        let told: Vec<&str> = told.iter().map(|line| line.rsplit(' ').next().unwrap()).collect();
        assert_eq!(told, expected, "{share}");
    }
}

/// Some servers have lost a log. All four look at the same second, then all four delete: two copies stay, or as many as there were.
#[test]
fn derived_at_the_same_second_two_copies_stay_whatever_was_lost() {
    let shares = SHARES.map(|share| ArchiveClasses::parse(share).unwrap());
    let content = Content { bytes: 7, fingerprint: "0".repeat(64) };
    for (week, lost) in (0..4).flat_map(|week| (0..16).map(move |lost| (week, lost))) {
        let day = day_number(2026, 3, 2) + 7 * week;
        let has_it: Vec<bool> = (0..4).map(|server| lost >> server & 1 == 0).collect();
        let keeps = |server: usize| has_it[server] && is_kept(day, &shares[server], today());
        let stays = (0..4).filter(|server| {
            let others = (0..4).filter(|other| other != server && keeps(*other)).map(|other| {
                (other.to_string(), std::iter::once(("log".to_owned(), content.clone())).collect())
            });
            let others = Others(others.collect());
            has_it[*server]
                && (keeps(*server) || others.count_of("log", &content) < COPIES_ELSEWHERE)
        });
        let before = has_it.iter().filter(|has_it| **has_it).count();
        assert!(stays.count() >= before.min(2), "week {week}, lost {lost:04b}");
    }
}

/// The script of the page is the one that the tests of the commands play.
#[test]
fn derived_the_page_shows_the_script_of_every_night() {
    let page = include_str!("../README.md").replace("\r\n", "\n");
    assert!(page.contains(&include_str!("keep-my-logs.sh").replace("\r\n", "\n")));
}

#[test]
fn derived_the_days_are_counted_one_by_one() {
    assert_eq!(day_number(2024, 3, 1) - day_number(2024, 2, 28), 2);
    assert_eq!(day_number(2026, 3, 1) - day_number(2026, 2, 28), 1);
    assert_eq!(day_number(2100, 3, 1) - day_number(2100, 2, 28), 1);
    assert_eq!(day_number(2027, 1, 1) - day_number(2026, 12, 31), 1);
    // As `date -u +%s` counts them: 26 December 2026 is the day 20,813 since 1970.
    assert_eq!(day_number(2026, 12, 26) - day_number(1970, 1, 1), 20_813);
    // The last days are on every server.
    let share = ArchiveClasses::parse("4000:3999").unwrap();
    let kept = (0..=today()).filter(|day| is_kept(*day, &share, today()) && day + 30 > today());
    assert_eq!(kept.count(), 8);
}

#[test]
fn derived_the_day_is_the_same_whatever_is_around_it() {
    let day = Some(day_number(2026, 7, 14));
    for name in
        ["2026-07-14.log", "2026-07-14.log.zst", "shop-2026-07-14.log.gz", "a_2026-07-14.log"]
    {
        assert_eq!(day_of(name), day, "{name}");
    }
}
