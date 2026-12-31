//! Three stations, their keys and their evening, then everything that somebody could try on the way and in the register.
//! `cargo test --release`: a signature takes six seconds without the optimisations of the compiler.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU32, Ordering};

use bitcoin2050_compact_encoding::write_container;
use bitcoin2050_primitives::Sha256;

use crate::results::{
    Declaration, MOST_DECLARATION_BYTES, PUBLIC_KEY_BYTES, Register, Stations, line_of,
    make_station_key, read_declaration, read_declaration_file, read_station_key, read_stations,
    sign_as_it_is, sign_declaration,
};

const ELECTION: &str = "town council 2027";
const OTHER_ELECTION: &str = "referendum 2026";
const NOW: u32 = 1_800_000_000;
/// Magic and size, then the 80 bytes of a header: where the declaration of the first page starts.
const FIRST_DECLARATION: usize = 8 + 80;
/// In a header: the seal before, then the fingerprint.
const FINGERPRINT: std::ops::Range<usize> = 8 + 36..8 + 68;

/// A folder of our own, removed at the end.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "election-results-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok(); // a test that failed has said why already
    }
}

/// The keys of three stations and what each signed, made once for all the tests.
struct Evening {
    _folder: Folder,
    secrets: Vec<PathBuf>,
    stations: Stations,
    /// The signed declarations of the stations 1, 2 and 3.
    signed: Vec<Vec<u8>>,
}

fn counted(station: u32) -> Declaration {
    let counts = match station {
        1 => vec![312, 201, 5, 3],
        2 => vec![198, 240, 2, 0],
        _ => vec![400, 90, 1, 1],
    };
    Declaration { station, registered: 800, counts }
}

static EVENING: LazyLock<Evening> = LazyLock::new(|| {
    let folder = Folder::new();
    let (mut secrets, mut stations, mut signed) = (Vec::new(), Stations::new(), Vec::new());
    for station in 1..=3 {
        let secret = folder.file(&format!("station-{station}.secret"));
        stations.insert(station, make_station_key(&secret).unwrap());
        let key = read_station_key(&secret).unwrap();
        signed.push(sign_declaration(&key, ELECTION, &counted(station)).unwrap());
        secrets.push(secret);
    }
    Evening { _folder: folder, secrets, stations, signed }
});

/// A register with the pages of the stations 1 and 2, on the disk.
fn register_of_two(folder: &Folder) -> PathBuf {
    let path = folder.file("register");
    let mut register = Register::open_to_add(&path, &EVENING.stations, ELECTION).unwrap();
    for signed in &EVENING.signed[..2] {
        register.add(signed, &EVENING.stations, ELECTION, NOW).unwrap();
    }
    register.keep(&path).unwrap();
    path
}

/// Where the last count of station 1 is in its signed declaration: the three spoiled ballots, on one byte.
fn last_count_in(signed: &[u8]) -> usize {
    let counts = counted(1).encode();
    let start = signed.windows(counts.len()).position(|window| window == counts).unwrap();
    start + counts.len() - 1
}
fn refusal_of<Value>(answer: Result<Value, Box<dyn std::error::Error>>) -> String {
    answer.err().map(|error| error.to_string()).expect("this must be refused")
}

fn open(path: &Path) -> Result<Register, Box<dyn std::error::Error>> {
    Register::open(path, &EVENING.stations, ELECTION)
}

// ---- The way that is expected.

#[test]
fn passing_two_stations_are_added_and_counted_again() {
    let folder = Folder::new();
    let register = open(&register_of_two(&folder)).unwrap();
    assert_eq!(register.totals.stations, 2);
    assert_eq!(register.totals.registered, 1_600);
    assert_eq!(register.totals.voters, 521 + 440);
    assert_eq!(register.totals.counts, [510, 441, 7, 3]);
}

#[test]
fn passing_a_seal_answers_for_its_page_and_those_before() {
    let folder = Folder::new();
    let path = register_of_two(&folder);
    let first_seal = open(&path).unwrap().pages[0].seal;
    let mut register = Register::open_to_add(&path, &EVENING.stations, ELECTION).unwrap();
    register.add(&EVENING.signed[2], &EVENING.stations, ELECTION, NOW).unwrap();
    assert_eq!(register.pages_under(&first_seal), Some(1));
    assert_eq!(register.pages_under(&register.last_seal), Some(3));
}

// ---- What is refused, each for its own reason.

#[test]
fn breaking_a_count_changed_on_the_way_is_not_what_the_station_signed() {
    let mut changed = EVENING.signed[0].clone();
    let place = last_count_in(&changed);
    changed[place] = 2;
    let refusal = refusal_of(read_declaration(&changed, &EVENING.stations, ELECTION));
    assert!(
        refusal.starts_with("this is not what station 1 signed for this election"),
        "{refusal}"
    );
}

#[test]
fn breaking_a_station_cannot_speak_for_another() {
    let key_of_three = read_station_key(&EVENING.secrets[2]).unwrap();
    let forged = sign_declaration(&key_of_three, ELECTION, &counted(1)).unwrap();
    let refusal = refusal_of(read_declaration(&forged, &EVENING.stations, ELECTION));
    assert!(
        refusal.starts_with("this is not what station 1 signed for this election"),
        "{refusal}"
    );
}

#[test]
fn breaking_a_station_out_of_the_list_is_refused() {
    let key = read_station_key(&EVENING.secrets[0]).unwrap();
    let unknown = Declaration { station: 4, registered: 10, counts: vec![1, 2] };
    let signed = sign_declaration(&key, ELECTION, &unknown).unwrap();
    assert_eq!(
        refusal_of(read_declaration(&signed, &EVENING.stations, ELECTION)),
        "station 4 is not in the list"
    );
}

#[test]
fn breaking_the_count_of_another_election_is_refused() {
    let key = read_station_key(&EVENING.secrets[0]).unwrap();
    let old = sign_declaration(&key, OTHER_ELECTION, &counted(1)).unwrap();
    let refusal = refusal_of(read_declaration(&old, &EVENING.stations, ELECTION));
    assert!(
        refusal.starts_with("this is not what station 1 signed for this election"),
        "{refusal}"
    );
    assert_eq!(read_declaration(&old, &EVENING.stations, OTHER_ELECTION).unwrap(), counted(1));
}

#[test]
fn breaking_more_ballots_than_voters_is_refused_by_the_station_and_by_the_reader() {
    let key = read_station_key(&EVENING.secrets[0]).unwrap();
    let stuffed = Declaration { station: 1, registered: 800, counts: vec![700, 101] };
    let expected = "station 1 counts 801 ballots for 800 registered voters";
    assert_eq!(refusal_of(sign_declaration(&key, ELECTION, &stuffed)), expected);
    // The station signs it all the same: its signature is good, and the reader still refuses.
    let signed = sign_as_it_is(&key, ELECTION, &stuffed).unwrap();
    assert_eq!(refusal_of(read_declaration(&signed, &EVENING.stations, ELECTION)), expected);
}

#[test]
fn breaking_a_ballot_paper_without_a_choice_is_refused() {
    let key = read_station_key(&EVENING.secrets[0]).unwrap();
    let empty = Declaration { station: 1, registered: 800, counts: Vec::new() };
    let signed = sign_as_it_is(&key, ELECTION, &empty).unwrap();
    assert_eq!(
        refusal_of(read_declaration(&signed, &EVENING.stations, ELECTION)),
        "station 1 counts no choice"
    );
}

#[test]
fn breaking_a_declaration_that_was_cut_is_refused() {
    let cut = &EVENING.signed[0][..EVENING.signed[0].len() - 1];
    assert!(read_declaration(cut, &EVENING.stations, ELECTION).is_err());
    assert!(read_declaration(&[], &EVENING.stations, ELECTION).is_err());
    assert!(read_declaration(b"not a declaration", &EVENING.stations, ELECTION).is_err());
}

#[test]
fn breaking_a_file_too_large_for_a_declaration_is_not_read() {
    let folder = Folder::new();
    let file = folder.file("huge.results");
    fs::write(&file, vec![7; MOST_DECLARATION_BYTES as usize + 1]).unwrap();
    let refusal = read_declaration_file(&file).unwrap_err();
    assert!(refusal.ends_with("a declaration has 32768 bytes at most"), "{refusal}");
    fs::write(&file, vec![7; MOST_DECLARATION_BYTES as usize]).unwrap();
    assert_eq!(read_declaration_file(&file).unwrap().len(), 32_768);
    assert!(read_declaration_file(&folder.file("nothing.results")).is_err());
}

#[test]
fn breaking_a_station_has_one_page() {
    let folder = Folder::new();
    let path = register_of_two(&folder);
    let mut register = Register::open_to_add(&path, &EVENING.stations, ELECTION).unwrap();
    let again = register.add(&EVENING.signed[0], &EVENING.stations, ELECTION, NOW).map(|_| ());
    assert_eq!(refusal_of(again), "station 1 has a page already");
}

#[test]
fn breaking_counts_with_something_after_them_are_refused() {
    // One byte more than the four counts announced, then one more than the station and its voters.
    let (who, counts) = ([1, 0xa0, 0x06], [4, 1, 2, 3, 4]);
    let after_counts = write_container(1, &[&who, &[&counts[..], &[9]].concat()]);
    let refusal = Declaration::decode(&after_counts).unwrap_err().to_string();
    assert_eq!(refusal, "stream \"counts\": 1 byte too many");
    let after_station = write_container(1, &[&[&who[..], &[9]].concat(), &counts]);
    let refusal = Declaration::decode(&after_station).unwrap_err().to_string();
    assert_eq!(refusal, "stream \"station\": 1 byte too many");
    assert!(Declaration::decode(&write_container(1, &[&who, &counts])).is_ok());
}

#[test]
fn breaking_totals_that_pass_64_bits_are_refused() {
    let folder = Folder::new();
    let path = folder.file("register");
    let mut register = Register::open_to_add(&path, &EVENING.stations, ELECTION).unwrap();
    for (station, registered) in [(1, u64::MAX), (2, 1)] {
        let key = read_station_key(&EVENING.secrets[station as usize - 1]).unwrap();
        let huge = Declaration { station, registered, counts: vec![1, 0, 0, 0] };
        let signed = sign_declaration(&key, ELECTION, &huge).unwrap();
        let added = register.add(&signed, &EVENING.stations, ELECTION, NOW).map(|_| ());
        if station == 2 {
            assert_eq!(refusal_of(added), "with station 2, a total passes 64 bits");
        }
    }
    assert_eq!((register.totals.stations, register.totals.voters), (1, 1));
}

#[test]
fn breaking_a_register_with_zeros_after_its_pages_is_refused() {
    let folder = Folder::new();
    let path = register_of_two(&folder);
    let mut bytes = fs::read(&path).unwrap();
    bytes.extend([0; 64]);
    fs::write(&path, &bytes).unwrap();
    let refusal = refusal_of(open(&path).map(|_| ()));
    assert!(refusal.contains("where page 3 would start, this is no page"), "{refusal}");
}

#[test]
fn breaking_a_station_with_another_ballot_paper_is_refused() {
    let folder = Folder::new();
    let path = register_of_two(&folder);
    let key = read_station_key(&EVENING.secrets[2]).unwrap();
    let three_choices = Declaration { station: 3, registered: 800, counts: vec![1, 2, 3] };
    let signed = sign_declaration(&key, ELECTION, &three_choices).unwrap();
    let mut register = Register::open_to_add(&path, &EVENING.stations, ELECTION).unwrap();
    let added = register.add(&signed, &EVENING.stations, ELECTION, NOW).map(|_| ());
    assert_eq!(refusal_of(added), "station 3 counts 3 choices, and the others 4");
}

#[test]
fn breaking_a_page_changed_in_the_register_is_seen() {
    let folder = Folder::new();
    let path = register_of_two(&folder);
    let mut bytes = fs::read(&path).unwrap();
    bytes[FIRST_DECLARATION + 10] ^= 1;
    fs::write(&path, &bytes).unwrap();
    let refusal = refusal_of(open(&path).map(|_| ()));
    assert!(refusal.ends_with("page 1: it was changed"), "{refusal}");
}

#[test]
fn breaking_a_page_changed_with_its_fingerprint_is_refused_by_the_signature() {
    let folder = Folder::new();
    let path = folder.file("register");
    let mut register = Register::open_to_add(&path, &EVENING.stations, ELECTION).unwrap();
    register.add(&EVENING.signed[0], &EVENING.stations, ELECTION, NOW).unwrap();
    register.keep(&path).unwrap();
    // Whoever holds the register writes another count, and the fingerprint that goes with it.
    let mut bytes = fs::read(&path).unwrap();
    let place = FIRST_DECLARATION + last_count_in(&bytes[FIRST_DECLARATION..]);
    bytes[place] = 2;
    let fingerprint = Sha256::digest(&bytes[FIRST_DECLARATION..]);
    bytes[FINGERPRINT].copy_from_slice(&fingerprint);
    fs::write(&path, &bytes).unwrap();
    let refusal = refusal_of(open(&path).map(|_| ()));
    assert!(
        refusal.contains("page 1: this is not what station 1 signed for this election"),
        "{refusal}"
    );
}

#[test]
fn breaking_two_pages_exchanged_are_seen() {
    let folder = Folder::new();
    let path = register_of_two(&folder);
    let bytes = fs::read(&path).unwrap();
    let (first, second) = bytes.split_at(bytes.len() / 2);
    fs::write(&path, [second, first].concat()).unwrap();
    let refusal = refusal_of(open(&path).map(|_| ()));
    assert!(refusal.ends_with("page 1: it does not hold the seal of the page before"), "{refusal}");
}

#[test]
fn breaking_a_register_without_its_last_page_has_not_the_seal_that_was_sent() {
    let folder = Folder::new();
    let path = register_of_two(&folder);
    let sent = open(&path).unwrap().last_seal;
    let bytes = fs::read(&path).unwrap();
    fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
    let shorter = open(&path).unwrap();
    assert_eq!(shorter.pages.len(), 1);
    assert_eq!(shorter.pages_under(&sent), None);
}

#[test]
fn breaking_a_register_cut_in_a_page_is_refused() {
    let folder = Folder::new();
    let path = register_of_two(&folder);
    let bytes = fs::read(&path).unwrap();
    fs::write(&path, &bytes[..bytes.len() - 40]).unwrap();
    let refusal = refusal_of(open(&path).map(|_| ()));
    assert!(refusal.contains("page 2, at byte"), "{refusal}");
    let (needed, left) = refusal
        .split_once("is cut or changed: it has ")
        .and_then(|(_, sizes)| sizes.split_once(" bytes, and "))
        .unwrap_or_else(|| panic!("for a town hall, and not for a programmer: {refusal}"));
    let left: usize = left.strip_suffix(" are left").unwrap().parse().unwrap();
    assert_eq!(needed.parse::<usize>().unwrap(), left + 40);
}

#[test]
fn breaking_a_file_that_is_no_register_is_refused() {
    let folder = Folder::new();
    let path = folder.file("notes.txt");
    fs::write(&path, "the results of the evening\n").unwrap();
    let refusal = refusal_of(open(&path).map(|_| ()));
    let why = "page 1, at byte 0, is cut or changed: no page begins there as one must";
    assert!(refusal.ends_with(why), "{refusal}");
}

#[test]
fn breaking_a_second_program_does_not_add_meanwhile() {
    let folder = Folder::new();
    let path = register_of_two(&folder);
    let first = Register::open_to_add(&path, &EVENING.stations, ELECTION).unwrap();
    let second = Register::open_to_add(&path, &EVENING.stations, ELECTION).map(|_| ());
    assert!(refusal_of(second).ends_with("another program holds it"));
    drop(first);
    assert!(Register::open_to_add(&path, &EVENING.stations, ELECTION).is_ok());
}

#[test]
fn breaking_a_register_opened_to_be_read_is_not_written() {
    let folder = Folder::new();
    let path = register_of_two(&folder);
    let refusal = open(&path).unwrap().keep(&path).unwrap_err();
    assert!(refusal.ends_with("this register was opened to be read: open it to add"), "{refusal}");
}

#[test]
fn breaking_a_key_is_never_written_over_another() {
    let before = fs::read(&EVENING.secrets[0]).unwrap();
    assert!(make_station_key(&EVENING.secrets[0]).is_err());
    assert_eq!(fs::read(&EVENING.secrets[0]).unwrap(), before);
}

#[test]
fn breaking_a_damaged_key_is_refused() {
    let folder = Folder::new();
    let secret = folder.file("station.secret");
    let mut bytes = fs::read(&EVENING.secrets[0]).unwrap();
    bytes[40] ^= 1;
    fs::write(&secret, &bytes).unwrap();
    let refusal = refusal_of(read_station_key(&secret).map(|_| ()));
    assert!(refusal.ends_with("this key is damaged, or it is not that of a station"), "{refusal}");
    fs::write(&secret, &bytes[..81]).unwrap();
    assert!(read_station_key(&secret).is_err());
}

#[test]
fn breaking_a_list_with_a_station_twice_or_a_wrong_line_is_refused() {
    let folder = Folder::new();
    let list = folder.file("stations");
    let line = line_of(7, &[9; PUBLIC_KEY_BYTES]);
    fs::write(&list, [line.as_str(), line.as_str()].concat()).unwrap();
    assert!(
        refusal_of(read_stations(&list).map(|_| ())).ends_with("line 2: station 7 is there twice")
    );
    fs::write(&list, "7 abcd\n").unwrap();
    let wrong = "line 1 is not the number of a station, then the 96 digits of its key";
    assert!(refusal_of(read_stations(&list).map(|_| ())).ends_with(wrong));
    fs::write(&list, "").unwrap();
    assert!(refusal_of(read_stations(&list).map(|_| ())).ends_with("no station is in this list"));
}

#[test]
fn breaking_an_election_without_a_name_or_with_a_long_one_is_refused() {
    let key = read_station_key(&EVENING.secrets[0]).unwrap();
    let expected = "the name of an election has from 1 to 222 bytes";
    assert_eq!(refusal_of(sign_declaration(&key, "", &counted(1))), expected);
    assert_eq!(refusal_of(sign_declaration(&key, &"x".repeat(223), &counted(1))), expected);
    assert!(sign_declaration(&key, &"x".repeat(222), &counted(1)).is_ok());
}

// ---- What must not change.

#[test]
fn neutral_a_declaration_that_is_refused_changes_nothing() {
    let folder = Folder::new();
    let path = register_of_two(&folder);
    let on_disk = fs::read(&path).unwrap();
    let mut register = Register::open_to_add(&path, &EVENING.stations, ELECTION).unwrap();
    let (totals, seal) = (register.totals.clone(), register.last_seal);
    assert!(register.add(&EVENING.signed[1], &EVENING.stations, ELECTION, NOW).is_err());
    assert!(register.add(b"nothing", &EVENING.stations, ELECTION, NOW).is_err());
    register.keep(&path).unwrap();
    assert_eq!((register.totals.clone(), register.last_seal), (totals, seal));
    assert_eq!(fs::read(&path).unwrap(), on_disk);
}

/// A full disk had emptied it: the stations of before were gone, and the next one was "1 station of 3", with the code of a success.
#[test]
fn breaking_a_register_that_was_emptied_does_not_begin_again() {
    let folder = Folder::new();
    let path = folder.file("register");
    // Nothing was believed: no file is left, that would look like one that was emptied.
    let register = Register::open_to_add(&path, &EVENING.stations, ELECTION).unwrap();
    register.keep(&path).unwrap();
    assert!(!path.exists());
    drop(register);
    fs::write(&path, "").unwrap();
    let to_read = Register::open(&path, &EVENING.stations, ELECTION).map(|_| ());
    let to_add = Register::open_to_add(&path, &EVENING.stations, ELECTION).map(|_| ());
    for refusal in [to_read, to_add].map(refusal_of) {
        assert!(refusal.contains("it is empty, and a register has one page at least"), "{refusal}");
    }
}

#[test]
fn breaking_a_register_that_is_not_there_is_not_counted_as_empty() {
    let folder = Folder::new();
    let (absent, list) = (folder.file("regitser"), folder.file("stations"));
    let lines = EVENING.stations.iter().map(|(station, key)| line_of(*station, key));
    fs::write(&list, lines.collect::<String>()).unwrap();
    let refusal = refusal_of(super::recount(&absent, &list, ELECTION, None));
    assert!(refusal.starts_with(&format!("{}: ", absent.display())), "{refusal}");
    assert!(super::recount(&register_of_two(&folder), &list, ELECTION, None).is_ok());
}

#[test]
fn neutral_counting_again_writes_nothing() {
    let folder = Folder::new();
    let path = register_of_two(&folder);
    fs::remove_file(folder.file("register.lock")).unwrap();
    let on_disk = fs::read(&path).unwrap();
    open(&path).unwrap();
    assert_eq!(fs::read(&path).unwrap(), on_disk);
    assert!(!folder.file("register.lock").exists());
    assert_eq!(open(&folder.file("no-register-yet")).unwrap().pages.len(), 0);
    assert!(!folder.file("no-register-yet").exists());
}

#[test]
fn neutral_the_order_of_the_stations_changes_the_seals_and_not_the_totals() {
    let folder = Folder::new();
    let in_order = open(&register_of_two(&folder)).unwrap();
    let other = folder.file("other-order");
    let mut register = Register::open_to_add(&other, &EVENING.stations, ELECTION).unwrap();
    register.add(&EVENING.signed[1], &EVENING.stations, ELECTION, NOW).unwrap();
    register.add(&EVENING.signed[0], &EVENING.stations, ELECTION, NOW).unwrap();
    assert_eq!(register.totals, in_order.totals);
    assert_ne!(register.last_seal, in_order.last_seal);
}

// ---- The other way round.

#[test]
fn inverse_a_declaration_reads_back_as_it_was_written() {
    let edges = [
        Declaration { station: 0, registered: 0, counts: vec![0] },
        Declaration {
            station: u32::MAX,
            registered: u64::MAX,
            counts: vec![u64::MAX, 0, 127, 128, 16_383, 16_384],
        },
        Declaration { station: 12, registered: 800, counts: vec![1; 1_000] },
        counted(1),
    ];
    for declaration in edges {
        assert_eq!(Declaration::decode(&declaration.encode()).unwrap(), declaration);
    }
    let too_many = Declaration { station: 12, registered: 800, counts: vec![1; 1_001] };
    assert!(Declaration::decode(&too_many.encode()).is_err());
}

#[test]
fn inverse_a_signed_declaration_reads_back_as_the_station_counted() {
    for (station, signed) in (1..).zip(&EVENING.signed) {
        assert_eq!(
            read_declaration(signed, &EVENING.stations, ELECTION).unwrap(),
            counted(station)
        );
    }
}

#[test]
fn inverse_a_register_that_was_kept_reads_back_the_same() {
    let folder = Folder::new();
    let path = folder.file("register");
    let mut written = Register::open_to_add(&path, &EVENING.stations, ELECTION).unwrap();
    for signed in &EVENING.signed {
        written.add(signed, &EVENING.stations, ELECTION, NOW).unwrap();
    }
    written.keep(&path).unwrap();
    let read = open(&path).unwrap();
    assert_eq!(read.pages, written.pages);
    assert_eq!((read.totals.clone(), read.last_seal), (written.totals.clone(), written.last_seal));
}

#[test]
fn inverse_the_list_of_the_stations_reads_back() {
    let folder = Folder::new();
    let list = folder.file("stations");
    let lines: String =
        EVENING.stations.iter().map(|(station, key)| line_of(*station, key)).collect();
    fs::write(&list, lines).unwrap();
    assert_eq!(read_stations(&list).unwrap(), EVENING.stations);
}

// ---- What follows from the rest.

#[test]
fn derived_the_same_counts_give_the_same_bytes() {
    let key = read_station_key(&EVENING.secrets[0]).unwrap();
    assert_eq!(sign_declaration(&key, ELECTION, &counted(1)).unwrap(), EVENING.signed[0]);
}

#[test]
fn derived_a_seal_is_the_double_sha256_of_the_80_bytes_of_its_header() {
    let folder = Folder::new();
    let path = register_of_two(&folder);
    let bytes = fs::read(&path).unwrap();
    assert_eq!(&bytes[..4], b"VOTE");
    let size = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    assert_eq!(8 + size, bytes.len() / 2);
    let mut seal = Sha256::digest(&Sha256::digest(&bytes[8..FIRST_DECLARATION]));
    seal.reverse(); // a seal is shown as the hashes of Bitcoin are
    let shown: String = seal.iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(open(&path).unwrap().pages[0].seal.to_string(), shown);
    assert_eq!(&bytes[FINGERPRINT], &Sha256::digest(&bytes[FIRST_DECLARATION..8 + size])[..]);
}

#[test]
fn derived_a_page_takes_what_the_page_of_the_book_says() {
    let folder = Folder::new();
    let path = register_of_two(&folder);
    assert_eq!(EVENING.signed[0].len(), 5_794);
    assert_eq!(fs::read(&path).unwrap().len(), 2 * (8 + 80 + 5_794));
    assert_eq!(counted(1).encode().len(), 13);
}

#[cfg(unix)]
#[test]
fn derived_the_key_of_a_station_is_for_its_owner_alone() {
    use std::os::unix::fs::PermissionsExt;
    let rights = fs::metadata(&EVENING.secrets[0]).unwrap().permissions().mode();
    assert_eq!(rights & 0o777, 0o600);
    assert_eq!(fs::read(&EVENING.secrets[0]).unwrap().len(), 82);
}

/// `+f` is a number for a program, and no two digits of a key: the same key would have two lines, and two lists that say the same would differ.
#[test]
fn breaking_a_key_with_a_sign_in_its_digits_is_refused() {
    let folder = Folder::new();
    let list = folder.file("stations");
    let digits = format!("{}0f", "ab".repeat(PUBLIC_KEY_BYTES - 1));
    fs::write(&list, format!("7 {digits}\n")).unwrap();
    assert_eq!(read_stations(&list).unwrap()[&7][PUBLIC_KEY_BYTES - 1], 0x0f);
    let signed = digits.replace("0f", "+f");
    fs::write(&list, format!("7 {signed}\n")).unwrap();
    let refusal = "line 1 is not the number of a station, then the 96 digits of its key";
    assert_eq!(refusal_of(read_stations(&list)), format!("{}: {refusal}", list.display()));
}

#[test]
fn inverse_help_is_an_answer_and_a_wrong_line_an_error() {
    assert!(crate::run(&["--help"]).is_ok());
    assert_eq!(refusal_of(crate::run(&["recuont"])), crate::USAGE);
}
