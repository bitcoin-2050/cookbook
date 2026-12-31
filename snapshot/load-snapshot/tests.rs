use std::fs;
use std::path::PathBuf;
use std::thread;

use bitcoin2050_primitives::Txid;
use bitcoin2050_snapshot::SnapshotAnchor;
use bitcoin2050_utxo_store::{
    BlockTag, BulkLoad, OutPoint, PageStore, PageStoreOptions, ScriptTable,
};

use super::test_folder::TestFolder;
use super::*;

#[cfg(unix)]
#[path = "../../zstd/shared/one_piece.rs"]
mod one_piece;

fn sample() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/utxo.dat")
}

fn anchor() -> SnapshotAnchor {
    let answer = NodeAnswer::from_json(include_str!("../../sample/utxo.json")).unwrap();
    anchor_of(&sample(), Some(&answer)).unwrap()
}

fn names_in(folder: &TestFolder) -> Vec<String> {
    let entries = fs::read_dir(&folder.0).unwrap();
    let mut names: Vec<String> =
        entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

/// The coin that the recipe `is-it-spent` shows too.
#[test]
fn passing_each_coin_is_found_at_once() {
    let folder = TestFolder::new("passing");
    let coins = folder.0.join("coins");
    assert_eq!(load(&sample(), &anchor(), &coins).unwrap(), 126);
    let (store, _) = PageStore::open(&coins, PageStoreOptions::default()).unwrap();
    let txid: Txid =
        "22ca7ea347ee7ec0707a3c44ce5b247b75ab50e0a77f6acb705e69eae182d9bd".parse().unwrap();
    let coin = OutPoint::from(bitcoin2050_primitives::OutPoint { txid, output_index: 0 });
    let found = store.coin(&coin).unwrap().unwrap();
    assert_eq!((found.amount_sats, found.height), (50_000_000, 114));
    assert_eq!(names_in(&folder), ["coins"]);
}

/// A false file, however little, gives no folder.
#[test]
fn breaking_a_false_snapshot_gives_no_folder() {
    let folder = TestFolder::new("breaking");
    let false_file = folder.0.join("utxo.dat");
    let mut bytes = fs::read(sample()).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    fs::write(&false_file, bytes).unwrap();
    let error = load(&false_file, &anchor(), &folder.0.join("coins")).unwrap_err().to_string();
    assert!(error.contains("utxo.dat: one coin at least is false: "), "{error}");
    assert!(!folder.0.join("coins").exists());
}

#[test]
fn breaking_a_folder_that_is_there_is_left_alone() {
    let folder = TestFolder::new("there");
    let error = load(&sample(), &anchor(), &folder.0).unwrap_err().to_string();
    assert_eq!(error, format!("{}: it is there already", folder.0.display()));
    assert_eq!(names_in(&folder).len(), 0);
}

/// The terminal writes the slash when it completes the name of a folder.
#[test]
fn neutral_a_folder_may_be_written_with_a_slash() {
    let folder = TestFolder::new("slash");
    let with_a_slash = folder.0.join("coins/");
    assert!(with_a_slash.to_str().unwrap().ends_with('/'));
    assert_eq!(load(&sample(), &anchor(), &with_a_slash).unwrap(), 126);
    assert_eq!(names_in(&folder), ["coins"]);
    assert!(PageStore::open(&folder.0.join("coins"), PageStoreOptions::default()).is_ok());
    let error = load(&sample(), &anchor(), &with_a_slash).unwrap_err().to_string();
    assert_eq!(error, format!("{}: it is there already", with_a_slash.display()));
}

/// Both would count the scripts in one folder, and the second one would lose an hour before it is told.
#[test]
fn breaking_two_loads_of_one_folder_at_once_give_one() {
    let folder = TestFolder::new("two-loads");
    let coins = folder.0.join("coins");
    for _ in 0..5 {
        let loads: Vec<Result<usize, String>> = thread::scope(|scope| {
            let one_load = || load(&sample(), &anchor(), &coins).map_err(|error| error.to_string());
            let loads = [0; 4].map(|_| scope.spawn(one_load));
            loads.into_iter().map(|load| load.join().unwrap()).collect()
        });
        let refusals = [
            "another load is at work".to_owned(),
            format!("{}: it is there already", coins.display()),
        ];
        assert_eq!(loads.iter().filter(|load| **load == Ok(126)).count(), 1, "{loads:?}");
        assert!(
            loads.iter().filter_map(|load| load.as_ref().err()).all(|told| refusals.contains(told)),
            "{loads:?}"
        );
        assert_eq!(names_in(&folder), ["coins"]);
        fs::remove_dir_all(&coins).unwrap();
    }
}

/// Nobody loads anything here. Told that another load is at work, you would wait for it all night.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_place_of_the_lock_is_not_another_load() {
    let folder = TestFolder::new("link");
    let (counted, elsewhere) = (folder.0.join("coins.scripts"), folder.0.join("elsewhere"));
    fs::create_dir(&counted).unwrap();
    std::os::unix::fs::symlink(&elsewhere, counted.join("lock")).unwrap();
    let error = load(&sample(), &anchor(), &folder.0.join("coins")).unwrap_err().to_string();
    let expected = "a link, or a folder, is in the place of our file";
    assert_eq!(error, format!("{}: {expected}", counted.join("lock").display()));
    assert!(!elsewhere.exists());
}

/// Each thread reads a part of its own: a pipe has none.
#[cfg(unix)]
#[test]
fn breaking_a_pipe_is_not_accused_of_being_a_bad_file() {
    let folder = TestFolder::new("pipe");
    let error = load(Path::new("/dev/null"), &anchor(), &folder.0.join("coins")).unwrap_err();
    let expected = "/dev/null: give a file, and not a pipe: several threads read it at once";
    assert_eq!(error.to_string(), expected);
    assert_eq!(names_in(&folder).len(), 0);
}

/// The power went off in the middle of a load, then at the end of another, before the folder took its name.
#[test]
fn neutral_a_load_that_was_cut_starts_again() {
    let folder = TestFolder::new("neutral");
    let (coins, unfinished) = (folder.0.join("coins"), folder.0.join("coins.unfinished"));
    let start = BlockTag { height: 122, block_hash: [0; 32] };
    let options = PageStoreOptions::default();
    let cut = BulkLoad::create(&unfinished, ScriptTable::new(), start, options.clone()).unwrap();
    drop(cut);
    assert_eq!(load(&sample(), &anchor(), &coins).unwrap(), 126);

    fs::rename(&coins, &unfinished).unwrap();
    assert_eq!(load(&sample(), &anchor(), &coins).unwrap(), 126);
    assert_eq!(names_in(&folder), ["coins"]);
}

/// The power went off sooner, while the folder of the load had these files alone. None of these moments stops the next load.
#[test]
fn neutral_a_load_that_was_cut_at_its_first_files_starts_again() {
    let folder = TestFolder::new("first-files");
    let (coins, unfinished) = (folder.0.join("coins"), folder.0.join("coins.unfinished"));
    let moments: [&[&str]; 5] = [
        &[],
        &["LOCK"],
        &["LOADING", "LOCK"],
        &["LOADING", "LOCK", "OBFUSCATION.new-f38d4186ff6bb34f"],
        &["LOADING", "LOCK", "OBFUSCATION"],
    ];
    for files in moments {
        fs::create_dir(&unfinished).unwrap();
        for file in files {
            fs::write(unfinished.join(file), [7; 8]).unwrap();
        }
        assert_eq!(load(&sample(), &anchor(), &coins).unwrap(), 126, "{files:?}");
        assert_eq!(names_in(&folder), ["coins"]);
        fs::remove_dir_all(&coins).unwrap();
    }
}

/// The folder is that of the block of the snapshot: `follow-chain` goes on from there.
#[test]
fn inverse_the_folder_knows_after_which_block_it_stands() {
    let folder = TestFolder::new("inverse");
    let coins = folder.0.join("coins");
    load(&sample(), &anchor(), &coins).unwrap();
    let (store, _) = PageStore::open(&coins, PageStoreOptions::default()).unwrap();
    let tag = store.last_commit().tag;
    assert_eq!(
        (tag.height, tag.block_hash),
        (122, *anchor().base_block_hash().as_hash().as_bytes())
    );
}

#[test]
fn derived_the_coins_add_up_to_what_the_node_counts() {
    let folder = TestFolder::new("derived");
    let coins = folder.0.join("coins");
    load(&sample(), &anchor(), &coins).unwrap();
    let (store, _) = PageStore::open(&coins, PageStoreOptions::default()).unwrap();
    let mut total_sats = 0;
    store
        .for_each_coin_in_key_order(|_, coin| {
            total_sats += coin.amount_sats;
            Ok(())
        })
        .unwrap();
    assert_eq!(total_sats, 610_000_000_000);
}

/// Two programs that write in one log: no line is in the middle of another.
#[cfg(unix)]
#[test]
fn derived_an_error_leaves_in_one_piece() {
    let first =
        one_piece::first_piece_of(|| command::end(Err("prices.csv: line 7 has no price".into())));
    assert_eq!(first, "prices.csv: line 7 has no price\n");
}

/// Nobody writes in this pipe: its first bytes were waited for, for ever, before anything was refused.
#[cfg(unix)]
#[test]
fn breaking_a_pipe_is_refused_before_it_is_read() {
    let folder = TestFolder::new("silent-pipe");
    let pipe = folder.0.join("utxo.dat");
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    let refusal = anchor_of(&pipe, None).unwrap_err().to_string();
    assert_eq!(refusal, "this is no file: a pipe, a socket or a device");
}
