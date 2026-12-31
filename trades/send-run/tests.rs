use std::io::Cursor;
use std::net::SocketAddr;

use bitcoin2050_private_line::CallError;
use bitcoin2050_zstd::{CompressionLevel, EncoderOptions, compress};
use block::{Block, Fastq, MOST_OPENED_BYTES, READS_IN_A_BLOCK};
use demonstration::{Centre, NORTH, RUN, SOUTH, damage, fastq, play};
use stage::Stage;

use super::*;

const SAMPLE: &str = include_str!("sample/S-101.fastq");

fn say(words: &[&str]) -> Result<String, String> {
    let words: Vec<OsString> = words.iter().map(OsString::from).collect();
    run(&words).map_err(|error| error.to_string())
}

fn blocks_of(text: &str) -> Result<Vec<Block>, String> {
    let mut fastq = Fastq::new(Cursor::new(text.as_bytes()));
    std::iter::from_fn(|| fastq.next_block().transpose()).collect()
}

#[test]
fn passing_the_commands_of_the_page() {
    let centre = Centre::open().unwrap();
    let place = |name: &str| centre.at(name).display().to_string();
    let (first, second) = (place("S-101.fastq"), place("S-102.fastq"));
    fs::write(&first, SAMPLE).unwrap();
    fs::write(&second, fastq(102, 9_000)).unwrap();
    centre.office.friend(NORTH).unwrap();
    let (signing, deliveries) = (place("signing.secret"), place("deliveries"));
    let line = say(&["pack", &signing, &deliveries, NORTH, RUN, &first, &second]).unwrap();
    let address = centre.office.address.to_string();
    let (hospital, call, public) =
        (place("north.secret"), place("office.public"), place("signing.public"));
    let folder = place("at-north");
    let take = |line: &str| say(&["take", &address, &hospital, &call, &public, &folder, RUN, line]);
    assert_eq!(take(&line).unwrap(), "3 blocks taken, 0 here already");
    assert_eq!(take(&line).unwrap(), "0 blocks taken, 3 here already");
    assert_eq!(take(&"0".repeat(64)).unwrap_err(), "this is not the line that the centre told");
    let whole = "run-17 for north: 3 blocks, as the centre signed them";
    assert_eq!(say(&["check", &folder, RUN, &public, &line]).unwrap(), whole);
    let out = place("out.fastq");
    assert_eq!(say(&["reads", &folder, RUN, &public, "S-101", &out]).unwrap(), "S-101: 6 reads");
    assert_eq!(fs::read_to_string(&out).unwrap(), SAMPLE);
    let none = say(&["reads", &folder, RUN, &public, "S-103", &place("none.fastq")]).unwrap_err();
    assert!(none.ends_with("there is no sample S-103 in it"), "{none}");
    assert!(!centre.at("none.fastq").exists());
    // The same run is not packed twice.
    assert!(say(&["pack", &signing, &deliveries, NORTH, RUN, &first]).is_err());
}

/// The number of a sample was given again on another night: the reads of two patients left as those of one, signed, and nobody could see it.
#[test]
fn breaking_two_samples_of_one_name_are_never_mixed() {
    let centre = Centre::open().unwrap();
    let files = ["monday/S-7.fastq", "friday/S-7.fastq", "friday/S-7.fq", "friday/S-8.fastq"];
    let [monday, friday, other_ending, another] =
        files.map(|name| centre.office.stage.put(name, SAMPLE).unwrap());
    let folder = centre.at("deliveries/north");
    fs::create_dir_all(&folder).unwrap();
    let pack = |samples: &[&PathBuf]| {
        let samples: Vec<PathBuf> = samples.iter().map(|path| (*path).clone()).collect();
        Delivery::at(&folder, RUN).unwrap().pack(RUN, NORTH, &samples, &centre.key)
    };
    for (first, second) in [(&monday, &friday), (&friday, &other_ending), (&monday, &monday)] {
        let why = pack(&[first, &another, second]).unwrap_err();
        let both =
            format!("{} and {} would both be the sample S-7", first.display(), second.display());
        assert!(why.starts_with(&both), "{why}");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    }
    pack(&[&monday, &another]).unwrap();
}

#[test]
fn passing_an_ordinary_tool_opens_the_file() {
    let centre = Centre::open().unwrap();
    centre.pack(NORTH, RUN, &[(1, 3), (2, 2)]).unwrap();
    let packed = fs::read(centre.at("deliveries/north/run-17.zst")).unwrap();
    let limits = bitcoin2050_zstd::DecoderLimits::for_output(1 << 20);
    let columns = bitcoin2050_zstd::decompress(&packed, &limits, None).unwrap();
    let text = String::from_utf8(columns).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!((lines.len(), &lines[..3]), (15, &["S1:1/1", "S1:2/1", "S1:3/1"][..]));
    let of_the_file = fastq(1, 3);
    assert_eq!(lines[3], of_the_file.lines().nth(1).unwrap());
    assert_eq!(lines[6], of_the_file.lines().nth(3).unwrap());
}

#[test]
fn breaking_a_file_that_is_no_whole_fastq() {
    let refused = |text: &str| blocks_of(text).unwrap_err();
    let good = "@a\nACGT\n+\nFFFF\n";
    assert_eq!(refused(&format!("{good}@b\nACGT\n+\n")), "line 5: this read is cut");
    assert_eq!(refused(&format!("{good}@b\nACGT\n+\nFFF")), "line 8: it is cut");
    let form = "a read is `@name`, bases, `+` alone, qualities";
    assert_eq!(refused(&format!("{good}>b\nACGT\n+\nFFFF\n")), format!("line 5: {form}"));
    assert_eq!(refused("@a\nACGT\n+a\nFFFF\n"), format!("line 1: {form}"));
    assert_eq!(refused("@a\r\nACGT\r\n+\r\nFFFF\r\n"), format!("line 1: {form}"));
    assert_eq!(
        refused("@a\nACGT\n+\nFFF\n"),
        "line 1: this read has not as many qualities as bases"
    );
    let long = format!("{good}@b\n{}", "A".repeat(20 << 20));
    assert_eq!(refused(&long), "line 6: it is longer than a read can be");
    let centre = Centre::open().unwrap();
    let empty = centre.pack(NORTH, RUN, &[(1, 0)]).unwrap_err();
    assert!(empty.ends_with("S-001.fastq: there is no read in it"), "{empty}");
    // Nothing is left of a delivery that was refused.
    assert!(!centre.at("deliveries/north/run-17.zst").exists());
}

#[test]
fn breaking_a_block_that_opens_to_something_else() {
    let block = &blocks_of(SAMPLE).unwrap()[0];
    let (packed, opened) = (block.pack().unwrap(), block.opened_bytes());
    assert_eq!(Block::open(&packed, block.reads, opened).unwrap(), SAMPLE.as_bytes());
    let other = "it opens to something else than the list says";
    assert_eq!(Block::open(&packed, block.reads + 1, opened).unwrap_err(), other);
    assert_eq!(Block::open(&packed, block.reads, opened + 1).unwrap_err(), other);
    // Some kilobytes that would fill the memory: they are stopped at what the list says.
    let level = CompressionLevel::new(3).unwrap();
    let huge = compress(&vec![b'\n'; 200 << 20], &EncoderOptions::new(level));
    assert!(huge.len() < 100_000);
    for opened in [opened, MOST_OPENED_BYTES, u64::MAX] {
        assert_ne!(Block::open(&huge, block.reads, opened).unwrap_err(), "");
    }
    let said = Block::open(&huge, block.reads, opened).unwrap_err();
    assert_ne!(said, other, "it was opened to its end");
}

/// The reads of a person, on the computer that a laboratory shares: every account could open them.
#[cfg(unix)]
#[test]
fn breaking_the_reads_that_came_are_closed_to_the_other_accounts() {
    use std::os::unix::fs::PermissionsExt;

    let centre = Centre::open().unwrap();
    let north = centre.office.friend(NORTH).unwrap();
    centre.pack(NORTH, RUN, &[(1, 9_000)]).unwrap();
    let take = || centre.take((centre.office.address, &north), ("received", NORTH), None);
    take().unwrap();
    let received = fs::read_dir(centre.at("received")).unwrap().map(|entry| entry.unwrap().path());
    let received: Vec<_> = received.collect();
    let rights = |path: &PathBuf| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let reads = received.iter().find(|path| path.ends_with("run-17.zst")).unwrap();
    assert_eq!(rights(reads), 0o600);
    // Those of a program of before are closed too.
    fs::set_permissions(reads, fs::Permissions::from_mode(0o644)).unwrap();
    take().unwrap();
    assert_eq!(rights(reads), 0o600);
}

#[test]
fn breaking_everything_that_changed_at_the_centre_or_on_the_way() {
    let centre = Centre::open().unwrap();
    let north = centre.office.friend(NORTH).unwrap();
    let list = centre.pack(NORTH, RUN, &[(1, 9_000), (2, 9_000)]).unwrap();
    let take = |folder: &str| centre.take((centre.office.address, &north), (folder, NORTH), None);
    let blocks = centre.at("deliveries/north/run-17.zst");
    let good = fs::read(&blocks).unwrap();
    damage(&blocks, &list, 3).unwrap();
    let taken = take("one").unwrap();
    assert_eq!((taken.blocks, taken.refused), (3, vec![3]));
    // A file that is shorter, at the centre.
    fs::write(&blocks, &good[..good.len() - 1]).unwrap();
    assert_eq!(take("two").unwrap().refused, [4]);
    fs::write(&blocks, &good).unwrap();
    assert_eq!(
        take("one").unwrap(),
        Taken { here: 3, blocks: 1, bytes: list.blocks[2].packed_bytes, refused: vec![] }
    );
    // One letter of the list, wherever it is.
    let path = centre.at("deliveries/north/run-17.list");
    let signed = fs::read_to_string(&path).unwrap();
    for (right, wrong) in
        [("S-001", "S-009"), ("north", "south"), (" 8192 ", " 8193 "), ("signed a", "signed b")]
    {
        let Some(place) = signed.find(right) else { continue };
        let changed = [&signed[..place], wrong, &signed[place + right.len()..]].concat();
        fs::write(&path, changed).unwrap();
        let why = take("three").unwrap_err();
        assert_eq!(why, "this list is damaged, or was not signed by this centre", "{wrong}");
    }
}

#[test]
fn breaking_the_delivery_of_another_hospital_or_run() {
    let centre = Centre::open().unwrap();
    let (north, south) =
        (centre.office.friend(NORTH).unwrap(), centre.office.friend(SOUTH).unwrap());
    let here = centre.office.address;
    centre.pack(NORTH, RUN, &[(1, 10)]).unwrap();
    let nothing = "the centre says no: there is no delivery of this name for you";
    let ask =
        |caller, hospital| centre.take((here, caller), (hospital, hospital), None).unwrap_err();
    assert_eq!(ask(&south, SOUTH), nothing);
    fs::rename(centre.at("deliveries/north"), centre.at("deliveries/south")).unwrap();
    assert_eq!(ask(&south, SOUTH), "this delivery is for north, not for south");
    centre.pack(NORTH, "run-16", &[(1, 10)]).unwrap();
    for ending in ["zst", "list"] {
        let file = |run: &str| centre.at(&format!("deliveries/north/{run}.{ending}"));
        fs::rename(file("run-16"), file(RUN)).unwrap();
    }
    assert_eq!(ask(&north, NORTH), "this is run-16, not run-17");
    fs::remove_file(centre.at("deliveries/north/run-17.zst")).unwrap();
    let unreadable = "the centre says no: the centre cannot read this delivery: tell them";
    assert_eq!(ask(&north, NORTH), unreadable);
    let stranger = centre.office.stranger("stranger").unwrap();
    assert_eq!(ask(&stranger, NORTH), CallError::Refused.to_string());
}

#[test]
fn breaking_what_a_known_hospital_could_ask() {
    let centre = Centre::open().unwrap();
    let north = centre.office.friend(NORTH).unwrap();
    centre.pack(NORTH, RUN, &[(1, 10)]).unwrap();
    let ask = |words: &[(&str, &str)]| {
        let mut line = centre.office.call(&north, centre.office.address).unwrap();
        for (word, text) in words {
            line.say(word, text.as_bytes()).unwrap();
        }
        loop {
            match line.hear_any() {
                Ok(_) => {}
                Err(CallError::Declined(why)) => return why,
                Err(other) => panic!("{other:?}"),
            }
        }
    };
    for name in ["../south/run-17", "", "run 17", "/etc/hosts"] {
        assert!(ask(&[("list", name)]).ends_with("a name has letters, digits, - and _"), "{name}");
    }
    let first = "a list first, then the numbers of its blocks";
    assert_eq!(ask(&[("give", "1")]), first);
    for number in ["0", "2", "-1", "18446744073709551616", ""] {
        assert_eq!(ask(&[("list", RUN), ("give", number)]), first, "{number}");
    }
    assert_eq!(ask(&[("erase", RUN)]), "a list, or blocks of it");
}

#[test]
fn neutral_a_second_call_leaves_a_whole_delivery_as_it_was() {
    let centre = Centre::open().unwrap();
    let north = centre.office.friend(NORTH).unwrap();
    centre.pack(NORTH, RUN, &[(1, 9_000)]).unwrap();
    let take = || centre.take((centre.office.address, &north), ("at-north", NORTH), None).unwrap();
    take();
    let path = centre.at("at-north/run-17.zst");
    let before = fs::read(&path).unwrap();
    assert_eq!(take(), Taken { here: 2, ..Taken::default() });
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(before, fs::read(centre.at("deliveries/north/run-17.zst")).unwrap());
    // What another hand put behind goes away.
    fs::write(&path, [&before[..], b"more"].concat()).unwrap();
    take();
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn inverse_reads_of_every_length_come_back() {
    let long = "ACGTN".repeat(1_000_000);
    let quality = "F".repeat(long.len());
    let mut text = format!("@long\n{long}\n+\n{quality}\n").repeat(3);
    text.push_str("@none\n\n+\n\n");
    text.push_str(&fastq(7, READS_IN_A_BLOCK + 1));
    let blocks = blocks_of(&text).unwrap();
    // The first ones are full before they have 8,192 reads.
    assert_eq!(
        blocks.iter().map(|block| block.reads).collect::<Vec<_>>(),
        [1, 1, 1, READS_IN_A_BLOCK, 2]
    );
    let open = |block: &Block| {
        Block::open(&block.pack().unwrap(), block.reads, block.opened_bytes()).unwrap()
    };
    assert!(blocks.iter().flat_map(open).eq(text.bytes()));
}

#[test]
fn derived_the_same_samples_make_the_same_line() {
    let lines: Vec<Digest> = (0..2)
        .map(|_| {
            let stage = Stage::new("send-run-line").unwrap();
            let path = stage.put("S-001.fastq", fastq(1, 9_000)).unwrap();
            let secret = stage.at("centre.secret");
            keys::make_keys(&secret, &stage.at("centre.public")).unwrap();
            let key = read_secret_key(&secret, structure_of_keys().unwrap()).unwrap();
            Delivery::at(stage.folder(), RUN).unwrap().pack(RUN, NORTH, &[path], &key).unwrap().line
        })
        .collect();
    // Two centres, two keys, one line: it is that of the reads, of the run and of the hospital.
    assert_eq!(lines[0], lines[1]);
}

#[test]
fn derived_each_block_is_asked_once_whatever_the_cuts() {
    let centre = Centre::open().unwrap();
    let north = centre.office.friend(NORTH).unwrap();
    let list = centre.pack(NORTH, RUN, &[(1, 30_000)]).unwrap();
    let take = |address: SocketAddr| centre.take((address, &north), ("at-north", NORTH), None);
    let mut calls = 0;
    let taken = loop {
        calls += 1;
        let line = bad_line::line_that_is_cut_after(700_000, centre.office.address).unwrap();
        match take(line) {
            Ok(taken) => break taken,
            Err(_) => assert!(calls < 20),
        }
    };
    assert!(calls > 2 && taken.here > 0, "{calls} calls, {taken:?}");
    assert_eq!(taken.here + taken.blocks, list.blocks.len());
    assert!(centre.check("at-north").unwrap().ends_with("as the centre signed them"));
}

#[test]
fn derived_the_demonstration_says_what_the_page_shows() {
    let said = play().unwrap().join("\n");
    let page = include_str!("../README.md").replace("\r\n", "\n");
    assert!(page.contains(&said), "{said}");
}
