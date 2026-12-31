use std::io::Read;

use bitcoin2050_zstd::stream::read::Decoder;
use bitcoin2050_zstd::{CompressionLevel, EncoderOptions, compress};

use super::id_lists::{Identifiers, pack};
use super::test_folder::TestFolder;
use super::*;

#[cfg(unix)]
#[path = "../../zstd/shared/one_piece.rs"]
mod one_piece;

/// What a list being read holds in memory.
const PIECE_BYTES: usize = 64 * 1024;

/// Gives its bytes three at a time, as a slow connection does.
struct Slow<'bytes>(&'bytes [u8]);

impl Read for Slow<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = buffer.len().min(3);
        self.0.read(&mut buffer[..count])
    }
}

fn packed(identifiers: impl IntoIterator<Item = u64>) -> Vec<u8> {
    let text: String = identifiers.into_iter().map(|each| format!("{each}\n")).collect();
    let mut list = Vec::new();
    pack(text.as_bytes(), &mut list).unwrap();
    list
}

fn listed(source: impl Read) -> Result<Vec<u64>, Box<dyn Error>> {
    let mut identifiers = Identifiers::new("the list", source);
    let mut all = Vec::new();
    while let Some(identifier) = identifiers.next()? {
        all.push(identifier);
    }
    Ok(all)
}

/// The identifiers that are there, among those of two packed lists.
fn those(wanted: Place, one: &[u8], other: &[u8]) -> Vec<u64> {
    let list = |bytes| Identifiers::new("a list", Decoder::new(bytes));
    let mut found = Vec::new();
    compare(list(one), list(other), |place, identifier| {
        if place == wanted {
            found.push(identifier);
        }
        Ok(())
    })
    .unwrap();
    found
}

fn in_both(one: &[u8], other: &[u8]) -> Vec<u64> {
    those(Place::Both, one, other)
}

#[test]
fn passing_what_two_lists_share_is_found() {
    let (threes, fives) = (packed((3..900_000).step_by(3)), packed((5..700_000).step_by(5)));
    assert_eq!(in_both(&threes, &fives), (15..700_000).step_by(15).collect::<Vec<u64>>());
}

#[test]
fn breaking_a_list_out_of_order_and_a_damaged_one_are_refused() {
    let refusal = |text: &str| pack(text.as_bytes(), Vec::new()).unwrap_err().to_string();
    assert_eq!(refusal("5\n9\n9\n"), "line 3: 9 must come before, and once");
    assert_eq!(refusal("5\n4\n"), "line 2: 4 must come before, and once");
    assert_eq!(refusal("5\nmary\n"), "line 2: \"mary\" is not a whole number");
    let too_large = "18446744073709551616 is too large: a number goes up to 18446744073709551615";
    assert_eq!(refusal("5\n18446744073709551616\n"), format!("line 2: {too_large}"));

    let list = packed((3..900_000).step_by(3));
    let refusal = |list: &mut dyn Read| listed(list).unwrap_err().to_string();
    assert_eq!(
        refusal(&mut Decoder::new(&list[..list.len() - 1])),
        "the list: the input is cut: Checksum needs 4 bytes, 3 left"
    );
    let half_a_number = refusal(&mut &[0, 5, 0xac][..]);
    assert_eq!(half_a_number, "the list: the list ends in the middle of a number");
    let too_far = [&[0][..], &[0xff; 9], &[1, 1]].concat();
    assert_eq!(refusal(&mut &too_far[..]), "the list: an identifier too large");
}

/// `cat one.ids other.ids`: the steps of the second list were added to the last identifier of the first, and gave identifiers that nobody has.
#[test]
fn breaking_two_lists_put_end_to_end_are_refused() {
    let folder = TestFolder::new("end-to-end");
    let path = folder.0.join("both.ids");
    for (one, other) in [(vec![5, 9], vec![7, 9]), (vec![5], vec![0, 3]), (vec![0], vec![])] {
        fs::write(&path, [packed(one), packed(other)].concat()).unwrap();
        let refusal = open(&path).err().unwrap().to_string();
        let words = "another list starts in the middle: sort their texts into one, and pack it";
        assert_eq!(refusal, format!("{}: {words}", path.display()));
    }
    let options = EncoderOptions::new(CompressionLevel::DEFAULT);
    fs::write(&path, compress(b"5 numbers", &options)).unwrap();
    let refusal = open(&path).err().unwrap().to_string();
    assert_eq!(refusal, format!("{}: this is not a list of identifiers", path.display()));
}

#[test]
fn passing_those_that_the_second_lacks_are_found() {
    let (customers, said_no) = (packed([2, 3, 50, 900]), packed([3, 4, 900, 1_000]));
    assert_eq!(those(Place::FirstOnly, &customers, &said_no), [2, 50]);
    assert_eq!(those(Place::SecondOnly, &customers, &said_no), [4, 1_000]);
    assert_eq!(those(Place::FirstOnly, &customers, &packed([])), [2, 3, 50, 900]);
}

/// Any bit, in the part of the longer list that no answer needs too: nothing comes out of it.
#[test]
fn breaking_a_changed_bit_is_found_before_the_first_answer() {
    let folder = TestFolder::new("bit");
    let path = folder.0.join("long.ids");
    let whole = packed(example_list(1).take(20_000));
    fs::write(&path, &whole).unwrap();
    assert!(open(&path).is_ok());
    for position in (0..whole.len()).step_by(whole.len() / 60) {
        let mut damaged = whole.clone();
        damaged[position] ^= 1 << (position % 8);
        fs::write(&path, damaged).unwrap();
        let error = open(&path).err().unwrap_or_else(|| panic!("byte {position}")).to_string();
        assert!(error.starts_with(&path.display().to_string()), "{error}");
    }
}

/// Two lists whose names differ by their ending alone, as `john.doe` and `john.smith` do, and one that is there.
#[test]
fn breaking_a_list_that_is_there_or_wrong_leaves_the_folder_as_it_was() {
    let folder = TestFolder::new("pack");
    let (text, list) = (folder.0.join("list.txt"), folder.0.join("list.ids"));
    fs::write(&text, "5\n4\n").unwrap();
    let error = pack_file(&text, &list).unwrap_err().to_string();
    assert!(error.ends_with("list.txt, line 2: 4 must come before, and once"), "{error}");
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
    // A download that failed: "nobody said no" would send a letter to all of them.
    for nothing in ["", "\u{feff}\r\n"] {
        fs::write(&text, nothing).unwrap();
        let error = pack_file(&text, &list).unwrap_err().to_string();
        assert!(
            error.ends_with("list.txt: there is no identifier in it: did it come whole?"),
            "{error}"
        );
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
    }
    fs::write(&text, "\u{feff}4\r\n5 \r\n\r\n").unwrap();
    assert_eq!(pack_file(&text, &list).unwrap(), 2);
    let error = pack_file(&text, &list).unwrap_err().to_string();
    assert!(error.ends_with("list.ids: there is something of this name already"), "{error}");
}

#[test]
fn neutral_the_pieces_in_which_a_list_comes_do_not_matter() {
    let identifiers: Vec<u64> = (0..40_000).map(|number| number * number * 7_919).collect();
    let list = packed(identifiers.iter().copied());
    let mut opened = Vec::new();
    Decoder::new(&list[..]).read_to_end(&mut opened).unwrap();
    assert!(opened.len() > PIECE_BYTES);
    assert!(listed(Slow(&opened)).unwrap() == identifiers);
    assert!(listed(&opened[..]).unwrap() == identifiers);
}

#[test]
fn inverse_a_list_gives_its_identifiers_back() {
    for identifiers in [vec![], vec![0], vec![0, 1, 300, u64::MAX]] {
        assert_eq!(listed(Decoder::new(&packed(identifiers.clone())[..])).unwrap(), identifiers);
    }
}

#[test]
fn derived_the_order_of_the_two_lists_does_not_matter() {
    let (one, other) = (packed([2, 3, 50, 1_000_000]), packed([3, 4, 1_000_000, 1_000_001]));
    assert_eq!(in_both(&one, &other), [3, 1_000_000]);
    assert_eq!(in_both(&other, &one), [3, 1_000_000]);
    assert_eq!(in_both(&one, &packed([])), []);
}

/// Two programs that write in one log: no line is in the middle of another.
#[cfg(unix)]
#[test]
fn derived_an_error_leaves_in_one_piece() {
    let first =
        one_piece::first_piece_of(|| command::end(Err("prices.csv: line 7 has no price".into())));
    assert_eq!(first, "prices.csv: line 7 has no price\n");
}
