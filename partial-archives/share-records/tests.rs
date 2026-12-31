use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::thread;

use super::*;
use servers::part_of;

/// A folder of its own for each test, removed at the end.
struct Office(PathBuf);

impl Office {
    fn new(name: &str) -> Self {
        let name = format!("share-records-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn list(&self) -> PathBuf {
        self.0.join("servers.txt")
    }
}

impl Drop for Office {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn servers(names: &[&str]) -> Servers {
    let mut servers = Servers::default();
    for name in names {
        servers.add(name).unwrap();
    }
    servers
}

fn sizes(servers: &Servers) -> Vec<usize> {
    servers.0.values().map(BTreeSet::len).collect()
}

#[test]
fn passing_a_new_server_takes_its_share_from_the_others() {
    let mut servers = servers(&["paris", "lyon"]);
    let moves = servers.add("lille").unwrap();
    assert_eq!(moves.keys().map(|(_, to)| to.as_str()).collect::<Vec<_>>(), ["lille"; 2]);
    assert_eq!(sizes(&servers), [20, 20, 20]);
}

/// A name has a part, and so has a number larger than four billion.
#[test]
fn passing_any_record_has_a_server() {
    let servers = servers(&["paris", "lyon", "lille"]);
    for record in ["1234567", "18446744073709551615", "ana@example.org", "", "日本"] {
        let part = part_of(record);
        assert!(servers.0[servers.server_of(record).unwrap()].contains(&part), "{record}");
    }
    assert_eq!((part_of("1234567"), part_of("18446744073709551615")), (7, 15));
}

/// Paris has the even customers today, and Lyon the odd ones. They stay there, and the third server takes its share from both.
#[test]
fn passing_servers_that_share_already_start_as_they_are() {
    let mut servers = Servers::default();
    assert!(servers.start(&["paris", "lyon"]).unwrap().is_empty());
    let today = |customer: u32| if customer.is_multiple_of(2) { "paris" } else { "lyon" };
    let has_it = |servers: &Servers, customer: u32| {
        servers.server_of(&customer.to_string()).unwrap().to_owned()
    };
    assert!((0..6_000).all(|customer| has_it(&servers, customer) == today(customer)));
    servers.add("lille").unwrap();
    assert_eq!(sizes(&servers), [20, 20, 20]);
    let moved = (0..6_000).filter(|customer| {
        let now = has_it(&servers, *customer);
        assert!(now == "lille" || now == today(*customer), "{customer} went to {now}");
        now == "lille"
    });
    assert_eq!(moved.count(), 2_000);
}

#[test]
fn breaking_a_start_that_would_move_everybody_is_refused() {
    let refusal = |names: &[&str]| Servers::default().start(names).unwrap_err();
    let seven = ["a", "b", "c", "d", "e", "f", "g"];
    let words = "60 parts do not follow `number % 7`: change PARTS to a multiple of 7";
    assert_eq!(refusal(&seven), words);
    assert_eq!(refusal(&["paris", "paris"]), "paris is in the list already");
    assert_eq!(refusal(&["paris", "new york"]), "the name of a server is one word");
    let refused = servers(&["paris"]).start(&["lyon", "lille"]).unwrap_err();
    assert_eq!(refused, "this list has servers already: add the next one");
}

/// A database computes `id % 60` whatever the length of the number.
#[test]
fn derived_a_number_of_any_length_goes_where_the_page_says() {
    for number in
        [0, 59, 60, u128::from(u64::MAX), u128::from(u64::MAX) + 1, 10_u128.pow(20), u128::MAX]
    {
        assert_eq!(u128::from(part_of(&number.to_string())), number % 60, "{number}");
    }
    assert_eq!(part_of(&format!("1{}", "0".repeat(1_000))), 40);
    assert_eq!((part_of("007"), part_of("+61")), (7, 1));
    // What is no whole number goes by its fingerprint, the same everywhere: these come from another program, in Python.
    for (record, part) in [("-5", 11), ("5.0", 7), ("+", 32), ("1 000", 55)] {
        assert_eq!(part_of(record), part, "{record}");
    }
}

/// A slip in the name of the list: to answer that there is no server would send somebody to look at the servers.
#[test]
fn breaking_a_list_that_is_not_there_is_named() {
    let list = Path::new("no such list");
    let words_of_the_system = fs::read(list).unwrap_err();
    let error = Servers::read(list).unwrap_err().to_string();
    assert_eq!(error, format!("no such list: {words_of_the_system}"));
    let office = Office::new("named");
    let refused = Servers::change(&office.list(), |servers| servers.remove("lyon")).unwrap_err();
    let words = format!("{}: lyon is not in the list", office.list().display());
    assert_eq!(refused.to_string(), words);
    assert!(!office.list().exists());
}

#[test]
fn breaking_an_order_or_a_list_that_makes_no_sense_is_refused() {
    let mut servers = servers(&["paris"]);
    assert_eq!(servers.add("paris").unwrap_err(), "paris is in the list already");
    assert_eq!(servers.add("new york").unwrap_err(), "the name of a server is one word");
    assert_eq!(servers.remove("lyon").unwrap_err(), "lyon is not in the list");
    assert_eq!(servers.remove("paris").unwrap_err(), "paris is the last one, and has everything");
    for number in 2..=60 {
        servers.add(&format!("server-{number}")).unwrap();
    }
    let error = servers.add("one-too-many").unwrap_err();
    assert_eq!(error, "60 servers at most: there is a part for each");

    let office = Office::new("breaking");
    let (list, shown) = (office.list(), office.list().display().to_string());
    for (text, reason) in [
        ("paris 60:0,1,2\n", format!("{shown}: each part must be there, and once")),
        ("paris\n", format!("{shown}, line 1: no parts")),
        (
            "paris 40:1\n",
            format!("{shown}, line 1: the records are cut in another number of parts"),
        ),
    ] {
        fs::write(&list, text).unwrap();
        assert_eq!(Servers::read(&list).unwrap_err().to_string(), reason);
        let refused = Servers::change(&list, |servers| servers.add("lyon")).unwrap_err();
        assert_eq!(
            (refused.to_string(), fs::read_to_string(&list).unwrap()),
            (reason, text.into())
        );
    }
}

/// Whoever may write beside the list makes the lock a link: it would make a file where they want one.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_place_of_the_lock_makes_no_file() {
    let office = Office::new("link");
    let (lock, elsewhere) = (office.0.join("servers.txt.lock"), office.0.join("elsewhere"));
    std::os::unix::fs::symlink(&elsewhere, &lock).unwrap();
    let refused = Servers::change(&office.list(), |servers| servers.add("lyon")).unwrap_err();
    let expected = format!("{}: a link is in the place of this file", lock.display());
    assert_eq!(refused.to_string(), expected);
    assert!(!elsewhere.exists() && !office.list().exists());
}

/// Two people add a server at the same moment: both are in the list, fifty times out of fifty.
#[test]
fn breaking_two_changes_at_once_lose_nothing() {
    let office = Office::new("at-once");
    for _ in 0..50 {
        fs::remove_file(office.list()).ok();
        thread::scope(|scope| {
            for name in ["paris", "lyon", "lille", "nice"] {
                scope.spawn(|| {
                    Servers::change(&office.list(), |servers| servers.add(name)).unwrap();
                });
            }
        });
        let servers = Servers::read(&office.list()).unwrap();
        assert_eq!(sizes(&servers), [15; 4]);
    }
    assert_eq!(fs::read_dir(&office.0).unwrap().count(), 2); // the list, and what they wait for
}

#[test]
fn neutral_a_record_that_does_not_move_stays_where_it_was() {
    let before = servers(&["paris", "lyon", "lille"]);
    let mut after = before.clone();
    after.add("nantes").unwrap();
    let mut moved = 0;
    for record in 0..60_000 {
        let record = record.to_string();
        let (old, new) = (before.server_of(&record).unwrap(), after.server_of(&record).unwrap());
        assert!(new == old || new == "nantes", "{record} went from {old} to {new}");
        moved += u32::from(new != old);
    }
    assert_eq!(moved, 15_000);
}

#[test]
fn inverse_the_list_read_is_the_list_written() {
    let office = Office::new("inverse");
    let (written, _) = Servers::change(&office.list(), |_| Ok(Moves::new())).unwrap();
    assert_eq!((Servers::read(&office.list()).unwrap(), written), Default::default());
    for name in ["paris", "lyon", "lille"] {
        let (written, _) = Servers::change(&office.list(), |servers| servers.add(name)).unwrap();
        assert_eq!(Servers::read(&office.list()).unwrap(), written);
    }
}

#[test]
fn derived_each_part_has_one_server_whatever_comes_and_leaves() {
    let mut servers = servers(&["a", "b", "c", "d", "e", "f", "g"]);
    for name in ["c", "a", "g"] {
        servers.remove(name).unwrap();
    }
    servers.add("h").unwrap();
    let mut parts: Vec<u16> = servers.0.values().flatten().copied().collect();
    parts.sort_unstable();
    assert_eq!(parts, (0..60).collect::<Vec<u16>>());
    let sizes = sizes(&servers);
    assert!(sizes.iter().max().unwrap() - sizes.iter().min().unwrap() <= 4);
}
