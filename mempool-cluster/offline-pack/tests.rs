use order::Thing;

use super::*;

const TITLES: &str = "content,opened,kilobytes,needs\n";
const GUIDE: &str = "map,10,20000,
guide,400,2000,map
walk,300,1000,guide
photographs,40,50000,guide
phrase book,280,700,
";

fn read(contents: &str) -> List {
    List::from_text(&format!("{TITLES}{contents}")).unwrap()
}

#[test]
fn passing_a_content_comes_with_all_that_it_needs() {
    let list = read(GUIDE);
    let pack = pack(&list.things, 24_000).unwrap();
    assert_eq!(list.names_of(&pack.contents), ["phrase book", "map", "guide", "walk"]);
    assert_eq!((pack.brings, pack.takes), (990, 23_700));
}

/// The best first leaves a hole of 20 MB where nothing goes. Without it, the two others fill the room.
#[test]
fn passing_a_large_content_leaves_its_place_to_two_that_serve_more() {
    let list =
        read("large map,900,60000,\nmap of the coast,700,50000,\nmap of the hills,700,50000,\n");
    let pack = pack(&list.things, 100_000).unwrap();
    assert_eq!(list.names_of(&pack.contents), ["map of the coast", "map of the hills"]);
    assert_eq!((pack.brings, pack.most_that_one_brings), (1_400, 1_400));
}

/// The guide of the page. The best first gave 1,320, 3,620 and 4,850.
#[test]
fn passing_the_guide_has_the_best_pack_for_every_telephone() {
    let guide = concat!(env!("CARGO_MANIFEST_DIR"), "/offline-pack/guide.csv");
    let guide = List::read(Path::new(guide)).unwrap().things;
    for (megabytes, expected) in [(20, 1_490), (60, 3_770), (80, 4_850)] {
        let pack = pack(&guide, megabytes * KILOBYTES_PER_MEGABYTE).unwrap();
        assert_eq!((pack.brings, pack.most_that_one_brings), (expected, expected), "{megabytes}");
    }
}

/// An album and its 75 pictures: more than the crate puts in order at once.
#[test]
fn passing_an_album_of_any_size_gives_what_fits_of_it() {
    let pictures: String = (0..75).map(|n| format!("picture {n},{n},100,album\n")).collect();
    let list = read(&format!("album,0,50,\n{pictures}"));
    let some = pack(&list.things, 1_100).unwrap();
    assert_eq!(some.contents.len(), 11);
    assert_eq!(list.names_of(&some.contents[..2]), ["album", "picture 74"]);
    // The one that nobody opened stays at home.
    assert_eq!(pack(&list.things, i64::MAX).unwrap().contents.len(), 75);
}

/// In kilobytes, a film of two hours has more digits than any transaction.
#[test]
fn passing_a_film_of_many_gigabytes_is_a_content_as_another() {
    let list = read("film,900,9000000,\nsubtitles,90,80,film\nmap,300,20000,\n");
    let all = pack(&list.things, 9_020_080).unwrap();
    assert_eq!(list.names_of(&all.contents), ["map", "film", "subtitles"]);
    let without_the_map = pack(&list.things, 9_020_079).unwrap();
    assert_eq!((without_the_map.brings, without_the_map.most_that_one_brings), (1_200, 1_200));
}

/// The two walks are best with their narrator, who does not fit: one of them does without.
#[test]
fn passing_what_is_too_large_as_a_whole_gives_the_part_that_fits() {
    let list = read("narrator,0,90,\nmap,5,40,\ntold walk,100,10,narrator;map\nwalk,2,10,map\n");
    let pack = pack(&list.things, 60).unwrap();
    assert_eq!(list.names_of(&pack.contents), ["map", "walk"]);
}

#[test]
fn breaking_what_cannot_be_packed_is_refused_in_words() {
    let refusal = |words: &[&str]| {
        let arguments: Vec<OsString> = words.iter().map(OsString::from).collect();
        run(&arguments).unwrap_err().to_string()
    };
    assert!(refusal(&["guide.csv"]).starts_with("usage: offline-pack <contents.csv> <megabytes>"));
    assert_eq!(refusal(&["guide.csv", "-1"]), "megabytes: a whole number is expected");
    let empty = std::env::temp_dir().join(format!("offline-pack-{}.csv", std::process::id()));
    std::fs::write(&empty, TITLES).unwrap();
    let error = refusal(&[&empty.to_string_lossy(), "80"]);
    std::fs::remove_file(&empty).unwrap();
    assert_eq!(error, format!("{}: there is no content", empty.display()));
    let circle = read("phrases,1,20,\nmap,1,20,guide\nguide,1,20,map");
    let error = pack(&circle.things, 1_000).unwrap_err();
    assert_eq!(
        circle.in_words(&error),
        "line 3: none can come first: `map` needs `guide` needs `map`"
    );
}

/// "29000 kB, opened 1710 times" was the answer for a list of days: the program is the same, and its words are those of the list.
#[test]
fn passing_a_room_in_days_is_answered_in_days() {
    let tasks = concat!(env!("CARGO_MANIFEST_DIR"), "/order-tasks/tasks.csv");
    let tasks = List::read(Path::new(tasks)).unwrap();
    let pack = pack(&tasks.things, 30).unwrap();
    let words = summary(&pack, 2_260, Some("days"));
    assert_eq!(words, "29 days, worth 1710 out of 2260: nothing else that fits is worth more");
    let not_sure = Pack { most_that_one_brings: 1_800, ..pack };
    let words = summary(&not_sure, 2_260, Some("days"));
    assert!(words.ends_with(": nothing else that fits is worth more than 1800"), "{words}");
    let words = summary(&not_sure, 2_260, None);
    let expected =
        "29 kB, opened 1710 times out of 2260: no pack of this size is opened more than 1800 times";
    assert_eq!(words, expected);
}

/// The examinations of a case, in hours: `24` took them all, and said that no pack is opened more.
#[test]
fn breaking_a_room_that_holds_the_whole_list_is_doubted() {
    let tasks = concat!(env!("CARGO_MANIFEST_DIR"), "/order-tasks/tasks.csv");
    let tasks = List::read(Path::new(tasks)).unwrap();
    let expected = "the whole list fits: 24 is in megabytes, 24000 of what the third column counts. It counts hours? Write `24 hours`";
    assert_eq!(doubt_about_the_unit(&tasks, 24_000, None).as_deref(), Some(expected));
    assert_eq!(doubt_about_the_unit(&tasks, 24, Some("days")), None);
    assert_eq!(doubt_about_the_unit(&tasks, 24_000, Some("days")), None);
    assert_eq!(doubt_about_the_unit(&read(GUIDE), 73_000, None), None);
}

#[test]
fn neutral_without_room_the_pack_is_empty() {
    let pack = pack(&read(GUIDE).things, 0).unwrap();
    assert_eq!((pack.contents.len(), pack.brings, pack.takes), (0, 0, 0));
}

#[test]
fn inverse_with_room_for_all_nothing_is_left_out() {
    let contents = read(GUIDE).things;
    assert_eq!(pack(&contents, 73_700).unwrap().contents.len(), contents.len());
    assert_eq!(pack(&contents, 73_699).unwrap().contents.len(), contents.len() - 1);
}

/// Numbers that look random, and are the same at each run.
struct Draws(u64);

impl Draws {
    fn below(&mut self, limit: i64) -> i64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963);
        i64::try_from(self.0 >> 33).unwrap() % limit
    }

    /// Each content needs each of those before it `links` times out of a hundred.
    fn contents(&mut self, count: usize, links: i64) -> Vec<Thing> {
        let content = |place| Thing {
            brings: self.below(100),
            takes: 1 + self.below(60),
            needs: (0..place).filter(|_| self.below(100) < links).collect(),
        };
        (0..count).map(content).collect()
    }
}

/// The most that any choice of the first `count` contents, with all that they need, is opened within `room`.
fn most_by_hand(contents: &[Thing], count: usize, room: i64) -> i64 {
    let mut most = 0;
    for choice in 0_u32..1 << count {
        let is_chosen = |place: usize| choice >> place & 1 == 1;
        let chosen = || contents[..count].iter().enumerate().filter(|(place, _)| is_chosen(*place));
        let opens = chosen().all(|(_, one)| one.needs.iter().all(|&need| is_chosen(need)));
        if opens && chosen().map(|(_, one)| one.takes).sum::<i64>() <= room {
            most = most.max(chosen().map(|(_, one)| one.brings).sum());
        }
    }
    most
}

/// Against every choice there is, tried one by one.
#[test]
fn derived_no_other_pack_is_opened_more() {
    let mut draws = Draws(1);
    for round in 0..600 {
        let count = 1 + round % 12;
        let contents = draws.contents(count, [0, 5, 20, 45][round % 4]);
        let room = draws.below(200);
        let pack = pack(&contents, room).unwrap();
        let most = most_by_hand(&contents, count, room);
        assert_eq!((pack.brings, pack.most_that_one_brings), (most, most), "round {round}");
    }
}

/// Ten contents, and seventy that nobody opened, all behind one map: too many hang together for `best_order` to be the best. What is said of the
/// most that a pack can do is still true.
#[test]
fn derived_what_is_said_of_a_large_family_is_true() {
    let mut draws = Draws(2);
    for round in 0..100 {
        let mut contents = draws.contents(10, 20);
        contents.extend(draws.contents(70, 0).into_iter().map(|one| Thing { brings: 0, ..one }));
        contents[1..].iter_mut().for_each(|one| one.needs.push(0));
        let room = draws.below(300);
        let pack = pack(&contents, room).unwrap();
        let most = most_by_hand(&contents, 10, room);
        assert!(pack.brings <= most && most <= pack.most_that_one_brings, "round {round}");
        assert_eq!(pack.brings, most, "round {round}");
    }
}

/// Two thousand contents that hang together are too many to try all: the pack is a good one, and it says that a better one may exist.
#[test]
fn breaking_too_many_contents_to_try_are_not_said_to_be_the_best() {
    let mut draws = Draws(3);
    let mut contents = draws.contents(2_000, 0);
    for (last, content) in (1..).zip(&mut contents[1..]) {
        content.needs = (0..2).map(|_| usize::try_from(draws.below(last)).unwrap()).collect();
    }
    let first = crate::order::best_that_fit(&contents, 10_000).unwrap();
    let pack = pack(&contents, 10_000).unwrap();
    assert!(pack.most_that_one_brings > pack.brings);
    assert!(pack.brings >= first.iter().map(|&place| contents[place].brings).sum());
}

#[test]
fn derived_a_pack_of_any_size_opens_all_that_it_holds() {
    let contents = read(GUIDE).things;
    for most_kilobytes in (0..80_000).step_by(500) {
        let pack = pack(&contents, most_kilobytes).unwrap();
        assert!(pack.takes <= most_kilobytes);
        for (count, &place) in pack.contents.iter().enumerate() {
            let before = &pack.contents[..count];
            assert!(contents[place].needs.iter().all(|need| before.contains(need)));
        }
    }
}
