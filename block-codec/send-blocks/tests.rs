use std::fs;
use std::io::Write;
use std::net::TcpListener;
use std::sync::Arc;
use std::thread;

use bitcoin2050_block_codec::{BlockCompression, BlockLayout, CompressionLevel, store_block};
use bitcoin2050_primitives::{Block, BlockHash, TransactionEncoding, compute_merkle_root, hex};
use bitcoin2050_private_line::{CallError, KnownPeer, Person};

use super::*;
use copy::{Copied, checked_block};
use demonstration::House;
use served::{PIECE_BYTES, hear_in_pieces, say_in_pieces};
use test_folder::{TestFolder, refusal};
use whole_block::hash_of_whole;

#[path = "../../zstd/shared/test_folder.rs"]
mod test_folder;

const SAMPLE: &str = "../sample/blocks.hex";

fn blocks() -> Vec<Vec<u8>> {
    let lines = include_str!("../../sample/blocks.hex").lines();
    lines.map(|line| hex::decode(line).unwrap()).collect()
}

/// The files of a folder, without the lock that stays there.
fn names(folder: &TestFolder) -> Vec<String> {
    folder.names().into_iter().filter(|name| name != ".lock").collect()
}

fn hash_of(block: &[u8]) -> BlockHash {
    hash_of_whole(block).unwrap()
}

fn record_of(block: &[u8]) -> Vec<u8> {
    let compression = BlockCompression::Zstd(CompressionLevel::DEFAULT);
    store_block(block, BlockLayout::PackedWhenSmaller, compression).unwrap().record
}

/// Both ends of a call. The first one does what `server` says.
fn call_to(server: impl FnOnce(KnownPeer) + Send + 'static) -> KnownPeer {
    let folder = TestFolder::new(&format!("send-call-{:016x}", getrandom::u64().unwrap()));
    let named = |name: &str| folder.join(name).to_string_lossy().into_owned();
    fs::create_dir_all(folder.join("people")).unwrap();
    let person = Person { name: "server".to_owned(), ..new_key_files(named("server")).unwrap() };
    new_key_files(named("friend")).unwrap();
    fs::copy(folder.join("friend.public"), folder.join("people/friend.public")).unwrap();
    let own_key = folder.join("server.secret");
    let door = Door::new(
        PURPOSE,
        OwnKey::from_file(&own_key).unwrap(),
        PeopleInFolder::new(folder.join("people")).unwrap(),
    )
    .unwrap();
    let friend_key = Caller::new(PURPOSE, OwnKey::from_file(folder.join("friend.secret")).unwrap());

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    thread::spawn(move || {
        let (caller, _) = listener.accept().unwrap();
        server(door.let_in(caller).unwrap());
        drop(folder);
    });
    friend_key.call(&address, &person).unwrap()
}

fn served() -> KnownPeer {
    call_to(|peer| {
        Blocks::open(Path::new(SAMPLE)).unwrap().give_to(peer).ok();
    })
}

/// A server whose key we know, that offers one block, and sends this in its place.
fn liar(hash: BlockHash, record: Vec<u8>) -> KnownPeer {
    call_to(move |mut peer| {
        say_in_pieces(&mut peer, "hashes", hash.as_hash().as_bytes()).unwrap();
        peer.hear("want").unwrap();
        let _ = say_in_pieces(&mut peer, "block", &record);
        let _ = peer.hear("end"); // until the other side hangs up
    })
}

#[test]
fn passing_every_block_arrives_whole_and_smaller() {
    let folder = TestFolder::new("send-passing");
    let copied = copy_missing(served(), &folder).unwrap();
    assert_eq!((copied.already_here, copied.came), (0, blocks().len()));
    // Most blocks of the sample hold one transaction, and leave little to gain.
    assert!(copied.sent_bytes < copied.block_bytes * 9 / 10, "{copied:?}");
    for block in blocks() {
        assert!(fs::read(folder.join(format!("{}.raw", hash_of(&block)))).unwrap() == block);
    }
}

/// The list has two blocks more while it is served, and somebody is still writing the last one: `fetch` said "0 came" of them for ever.
#[test]
fn passing_a_list_that_grows_is_given_from_the_next_call_on() {
    let folder = TestFolder::new("send-grows");
    let (list, copies) = (folder.join("blocks.hex"), folder.join("copies"));
    let lines: Vec<&str> = include_str!("../../sample/blocks.hex").lines().take(5).collect();
    fs::write(&list, lines[..2].join("\n")).unwrap(); // the last line has no end
    let served = Arc::new(Blocks::open(&list).unwrap());
    let came = |served: &Arc<Blocks>| {
        let served = Arc::clone(served);
        let peer = call_to(move |peer| drop(served.give_to(peer)));
        copy_missing(peer, &copies).unwrap().came
    };
    assert_eq!((served.count(), came(&served)), (2, 2));

    let (whole, begun) = (lines[2..4].join("\n"), &lines[4][..200]);
    let add = |text: &str| {
        let mut list = fs::OpenOptions::new().append(true).open(&list).unwrap();
        list.write_all(text.as_bytes()).unwrap();
    };
    add(&format!("\n{whole}\n{begun}"));
    assert_eq!((came(&served), served.count()), (2, 4));
    add(&format!("{}\nno block\n", &lines[4][200..]));
    assert_eq!((came(&served), came(&served), served.count()), (1, 0, 5));
}

/// The beginning of a block waits under a name that everybody knows: a link that somebody put there would lead it over a file of ours.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_place_of_a_beginning_is_not_followed() {
    let folder = TestFolder::new("send-link");
    let (hash, thesis) = (hash_of(&blocks()[1]), folder.join("thesis"));
    fs::write(&thesis, "years of work").unwrap();
    let part = folder.join(format!("{hash}.part"));
    std::os::unix::fs::symlink(&thesis, &part).unwrap();
    copy::keep_what_came(&folder, &hash, b"a beginning").unwrap();
    copy::keep_what_came(&folder, &hash, b"a beginning, and more").unwrap();
    assert_eq!(fs::read_to_string(&thesis).unwrap(), "years of work");
    assert!(!part.is_symlink());
    assert_eq!(fs::read(part).unwrap(), b"a beginning, and more");
}

#[test]
fn breaking_a_server_that_lies_writes_nothing() {
    let folder = TestFolder::new("send-breaking");
    let (wanted, other) = (blocks()[113].clone(), blocks()[112].clone());
    let hash = hash_of(&wanted);
    // Same header, one script changed: the hash of the block is still the right one.
    let mut changed = wanted.clone();
    let last = changed.len() - 5;
    changed[last] ^= 1;
    for (record, words) in [
        (record_of(&other), "another block came in its place"),
        (record_of(&changed), "a transaction of this block is damaged"),
        (Vec::new(), "the other side cannot read this block"),
    ] {
        let copied = copy_missing(liar(hash, record), &folder).unwrap();
        assert_eq!(
            copied,
            Copied { refused: vec![format!("{hash}: {words}")], ..Copied::default() }
        );
    }
    let endless = vec![0; 40 * PIECE_BYTES];
    let error = refusal(copy_missing(liar(hash, endless), &folder));
    assert!(error.contains(" bytes are too many"), "{error}");
    assert_eq!(names(&folder), [""; 0]);
}

/// It stopped at this one, at each new start, and nothing of what follows ever came.
#[test]
fn breaking_one_bad_block_does_not_stop_the_others() {
    let folder = TestFolder::new("send-others");
    let mut lines: Vec<String> = blocks().iter().map(|block| hex::encode(block)).collect();
    lines[5].truncate(400);
    let list = folder.write("blocks.hex", (lines.join("\n") + "\n").as_bytes());
    let peer = call_to(move |peer| {
        Blocks::open(&list).unwrap().give_to(peer).ok();
    });
    let copied = copy_missing(peer, &folder.join("copied")).unwrap();
    assert_eq!((copied.came, copied.refused.len()), (blocks().len() - 1, 1));
}

#[test]
fn breaking_a_list_without_end_is_stopped() {
    let folder = TestFolder::new("send-endless");
    let peer = call_to(|mut peer| while peer.say("hashes", &vec![7; PIECE_BYTES]).is_ok() {});
    let error = copy_missing(peer, &folder).unwrap_err();
    assert!(matches!(error.downcast_ref(), Some(CallError::TooLong { .. })), "{error}");
}

/// What a cut leaves: some files, and one that is not whole.
#[test]
fn neutral_a_copy_started_again_asks_for_what_is_missing() {
    let folder = TestFolder::new("send-neutral");
    copy_missing(served(), &folder).unwrap();
    for block in &blocks()[40..50] {
        fs::remove_file(folder.join(format!("{}.raw", hash_of(block)))).unwrap();
    }
    let half = format!("{}.raw.0123456789abcdef.unfinished", hash_of(&blocks()[40]));
    folder.write(&half, b"half");
    let copied = copy_missing(served(), &folder).unwrap();
    assert_eq!((copied.already_here, copied.came), (blocks().len() - 10, 10));
    assert_eq!(names(&folder).len(), blocks().len());
}

/// Started by hand while the one of the night still runs: the second is told so before it asks for a block, and the first brings them all.
#[test]
fn breaking_two_copies_in_one_folder_do_not_run_at_the_same_time() {
    let folder = TestFolder::new("send-twice");
    let first = new_file::hold(&folder.join(".lock")).unwrap();
    let expected = format!("{}: another program is at work here", folder.join(".lock").display());
    assert_eq!(refusal(copy_missing(served(), &folder)), expected);
    assert_eq!(names(&folder), [""; 0]);
    drop(first);
    assert_eq!(copy_missing(served(), &folder).unwrap().came, blocks().len());
}

/// The line falls after each piece, and a block has several: each call brings one more, and nothing comes twice.
#[test]
fn neutral_a_line_that_never_lasts_for_a_block_brings_it() {
    let folder = TestFolder::new("send-short-line");
    let block = large_block();
    let hash = hash_of(&block);
    let record = record_of(&block);
    let pieces = record.len().div_ceil(PIECE_BYTES);
    assert!(pieces >= 3, "{pieces}");
    for call in 1..=pieces {
        let record = record.clone();
        let peer = call_to(move |mut peer| {
            say_in_pieces(&mut peer, "hashes", hash.as_hash().as_bytes()).unwrap();
            let asked = peer.hear("want").unwrap();
            let has_already = usize::try_from(u64::from_be_bytes(asked[32..].try_into().unwrap()));
            let rest = &record[has_already.unwrap()..];
            peer.say("block", &rest[..rest.len().min(PIECE_BYTES)]).unwrap();
            if rest.len() < PIECE_BYTES {
                let _ = peer.hear("end"); // until the other side hangs up
            }
        });
        let copied = copy_missing(peer, &folder);
        assert_eq!(copied.is_ok(), call == pieces, "call {call}: {copied:?}");
    }
    assert!(fs::read(folder.join(format!("{hash}.raw"))).unwrap() == block);
    assert_eq!(names(&folder).len(), 1, "no part is left");
}

/// A block with one payment that holds so much noise that a record of it takes several pieces.
fn large_block() -> Vec<u8> {
    let mut block = Block::decode_exact(&blocks()[0]).unwrap();
    let mut noise = vec![0; 3 * PIECE_BYTES];
    getrandom::fill(&mut noise).unwrap();
    let coinbase = &mut block.transactions[0];
    let paid = &mut coinbase.outputs[0];
    paid.script_pubkey = noise.into();
    block.header.merkle_root = compute_merkle_root(&[coinbase.txid()]).root();
    block.encode(TransactionEncoding::WithWitness)
}

/// A copied block that the disk damaged months later still had its name, and passed for one that is here.
#[test]
fn breaking_a_copied_block_that_was_damaged_is_put_aside_and_comes_again() {
    let folder = TestFolder::new("send-damaged");
    copy_missing(served(), &folder).unwrap();
    assert_eq!(put_the_damaged_aside(&folder).unwrap(), (blocks().len(), Vec::new()));
    let hash = hash_of(&blocks()[113]);
    let path = folder.join(format!("{hash}.raw"));
    let mut damaged = blocks()[113].clone();
    damaged[900] ^= 1;
    fs::write(&path, damaged).unwrap();
    let outcome = put_the_damaged_aside(&folder).unwrap();
    assert_eq!(outcome, (blocks().len() - 1, vec![hash.to_string()]));
    let copied = copy_missing(served(), &folder).unwrap();
    assert_eq!((copied.already_here, copied.came), (blocks().len() - 1, 1));
    assert!(fs::read(&path).unwrap() == blocks()[113]);
}

#[test]
fn inverse_a_record_gives_the_block_that_it_was_made_of() {
    let served = Blocks::open(Path::new(SAMPLE)).unwrap();
    for block in blocks() {
        let record = served.record(&hash_of(&block)).unwrap();
        assert!(checked_block(&record, &hash_of(&block)).unwrap() == block);
    }
}

/// A length that is exactly one piece, or two, has an end too.
#[test]
fn inverse_pieces_put_together_are_what_was_said() {
    for length in [0, 1, PIECE_BYTES - 1, PIECE_BYTES, PIECE_BYTES + 1, 2 * PIECE_BYTES] {
        let said: Vec<u8> = (0..length).map(|place| (place * 7) as u8).collect();
        let sent = said.clone();
        let mut peer = call_to(move |mut peer| {
            say_in_pieces(&mut peer, "block", &sent).unwrap();
            let _ = peer.hear("end");
        });
        let mut heard = Vec::new();
        hear_in_pieces(&mut peer, "block", 3 * PIECE_BYTES, &mut heard).unwrap();
        assert!(heard == said, "{length}");
    }
}

#[test]
fn derived_a_wrong_list_is_told_by_its_line() {
    let folder = TestFolder::new("send-derived");
    let first = hex::encode(&blocks()[0]);
    let list = folder.write("blocks.hex", format!("{first}\nnot a block\n").as_bytes());
    let expected = format!("{}, line 2: no block here", list.display());
    assert_eq!(refusal(Blocks::open(&list).map(|_| ())), expected);
    let absent = BlockHash::default();
    let error = refusal(Blocks::open(Path::new(SAMPLE)).unwrap().record(&absent));
    assert_eq!(error, format!("{absent}: no such block"));
}

#[test]
fn derived_the_demonstration_shows_what_each_attack_gives() {
    let lines = demonstration::run(Path::new(SAMPLE)).unwrap();
    let outcomes: Vec<&str> = lines.iter().map(|line| line[28..].trim()).collect();
    let in_the_middle = CallError::SomebodyElse.to_string();
    let refused = CallError::Refused.to_string();
    let expected = [
        "0 blocks here already, 123 came",
        "123 blocks here already, 0 came",
        "the call ends, without a block",
        &in_the_middle,
        &refused,
    ];
    assert_eq!(outcomes, expected);
    let house = House::open(Blocks::open(Path::new(SAMPLE)).unwrap()).unwrap();
    let friend = house.friend("explorer").unwrap();
    fs::remove_file(house.folder.join("people/explorer.public")).unwrap();
    assert_eq!(house.copies(house.address, &friend, "copy"), refused);
}
