use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use bitcoin2050_block_files::{NetworkMagic, encode_record};
use bitcoin2050_consensus::{Network, NetworkParameters, check_proof_of_work};
use bitcoin2050_primitives::{
    Block, Hash256, SerializedAmount, Transaction, TransactionEncoding, TransactionOutput, Witness,
    compute_merkle_root, compute_witness_merkle_root,
};

use super::*;
use crate::texts::{BYTES_AROUND, pieces_of, text_around};

/// What an output that vouches for the signatures of a block begins with (BIP 141).
const START_OF_A_COMMITMENT: [u8; 6] = [0x6a, 0x24, 0xaa, 0x21, 0xa9, 0xed];

fn chain() -> NodeChain {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/blocks");
    NodeChain::open(&folder, NetworkMagic::REGTEST).unwrap()
}

fn findings(wanted: &[u8], threads: usize) -> Vec<Finding> {
    findings_in(&chain(), wanted, threads)
}

/// What is found, in the order of the chain.
fn findings_in(chain: &NodeChain, wanted: &[u8], threads: usize) -> Vec<Finding> {
    let found = Mutex::new(Vec::new());
    let add = |finding| {
        found.lock().unwrap().push(finding);
        Ok(())
    };
    let count = search(chain, wanted, threads, add).unwrap();
    let mut findings = found.into_inner().unwrap();
    assert_eq!(count, findings.len());
    findings.sort();
    findings
}

#[test]
fn passing_the_message_of_the_first_block_is_found() {
    let found = findings(b"Chancellor on brink", 4);
    let [finding] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!((finding.height, finding.place.as_str()), (0, "input 0"));
    assert!(finding.text.ends_with("03/Jan/2009 Chancellor on brink of second bailout for banks"));
}

#[test]
fn passing_a_text_in_an_output_and_bytes_in_a_witness_are_found() {
    let [finding] = findings(b"bitcoin", 4).try_into().unwrap();
    assert_eq!((finding.height, finding.place.as_str()), (117, "output 1"));
    // The first bytes of a signature of block 113.
    let chain = chain();
    let mut reader = chain.reader();
    let block = reader.read_block(chain.block_at(113).unwrap()).unwrap().decode().unwrap();
    let item = block.transactions[1].inputs()[0].witness().items().next().unwrap();
    let found = findings(&item[..20], 4);
    assert_eq!((found[0].height, found[0].place.as_str()), (113, "witness 0"));
}

/// One answer that cannot be given stops the other threads too, and not only the one that had it.
#[test]
fn breaking_an_output_that_closes_ends_the_whole_search() {
    let calls = AtomicU32::new(0);
    let closed_once = |_: Finding| {
        if calls.fetch_add(1, Ordering::Relaxed) == 0 {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        thread::sleep(std::time::Duration::from_millis(5));
        Ok(())
    };
    // One script in nearly every block of the sample: more than a hundred answers.
    let error = search(&chain(), &[0x51, 0x20], 2, closed_once).unwrap_err();
    let error = error.downcast_ref::<io::Error>().unwrap();
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    assert!(calls.into_inner() < 100);
}

#[test]
fn neutral_the_number_of_threads_does_not_change_what_is_found() {
    let expected = findings(&[0x51, 0x20], 1);
    assert!(expected.len() > 100);
    for threads in [2, 16] {
        assert_eq!(findings(&[0x51, 0x20], threads), expected);
    }
}

#[test]
fn inverse_a_text_that_nobody_wrote_is_nowhere() {
    assert_eq!(findings(b"chancellor", 4), []);
}

/// A script that takes a disk that is not there for a "no" would stop looking.
#[test]
fn breaking_a_text_that_is_nowhere_and_a_failure_end_in_two_ways() {
    let code = |outcome| format!("{:?}", ended(outcome));
    assert_eq!(code(Ok(3)), format!("{:?}", ExitCode::SUCCESS));
    assert_eq!(code(Ok(0)), format!("{:?}", ExitCode::from(1)));
    assert_eq!(code(Err("there is no folder".into())), format!("{:?}", ExitCode::from(2)));
}

/// The last block with one payment more, as a miner would have made it.
fn mined_with(mut block: Block, payment: Transaction) -> Block {
    block.transactions.push(payment);
    let wtxids: Vec<_> = block.transactions.iter().map(Transaction::wtxid).collect();
    let witness_root = compute_witness_merkle_root(&wtxids);
    let reserved = [0; 32];
    let commitment =
        Hash256::double_sha256(&[&witness_root.as_hash().as_bytes()[..], &reserved].concat());
    let script_pubkey = [&START_OF_A_COMMITMENT[..], commitment.as_bytes()].concat().into();
    let coinbase = &mut block.transactions[0];
    coinbase.inputs[0].witness = Witness::from_items([&reserved]);
    coinbase.outputs.push(TransactionOutput { value: SerializedAmount(0), script_pubkey });
    let txids: Vec<_> = block.transactions.iter().map(Transaction::txid).collect();
    block.header.merkle_root = compute_merkle_root(&txids).root();
    let rules = NetworkParameters::for_network(Network::Regtest);
    while check_proof_of_work(&block.header, rules).is_err() {
        block.header.nonce += 1;
    }
    block
}

/// What is found in the sample once its last block has a payment more, that starts as the one of its miner.
fn found_after(name: &str, change: impl Fn(&mut Transaction), wanted: &[u8]) -> Vec<Finding> {
    let chain = chain();
    let folder = std::env::temp_dir().join(format!("search-chain-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (mut reader, mut file) = (chain.reader(), Vec::new());
    for (height, indexed) in chain.blocks() {
        let mut block = reader.read_block(indexed).unwrap().decode().unwrap().to_owned_block();
        if height == 122 {
            let mut payment = block.transactions[0].clone();
            change(&mut payment);
            block = mined_with(block, payment);
        }
        let bytes = block.encode(TransactionEncoding::WithWitness);
        file.extend(encode_record(NetworkMagic::REGTEST, &bytes).unwrap());
    }
    std::fs::write(folder.join("blk00000.dat"), file).unwrap();
    let chain = NodeChain::open(&folder, NetworkMagic::REGTEST).unwrap();
    let found = findings_in(&chain, wanted, 2);
    std::fs::remove_dir_all(&folder).unwrap();
    found
}

/// The transaction pays to each of these scripts.
fn pay_to(transaction: &mut Transaction, scripts: impl IntoIterator<Item = Vec<u8>>) {
    let value = transaction.outputs[0].value;
    let output = |script: Vec<u8>| TransactionOutput { value, script_pubkey: script.into() };
    transaction.outputs = scripts.into_iter().map(output).collect();
}

/// A script that holds these bytes, 75 at most.
fn push(bytes: &[u8]) -> Vec<u8> {
    [&[u8::try_from(bytes.len()).unwrap()], bytes].concat()
}

/// A script holds 520 bytes at a time: here, somebody cut the text in the middle of a word.
#[test]
fn passing_a_text_cut_in_pieces_is_found_whole() {
    let cut = b"\x51\x63\x4c\x05a wan\x07derer h\x4d\x02\0as".to_vec();
    let found = found_after("cut", |payment| pay_to(payment, [cut.clone()]), b"wanderer");
    let [finding] = found.try_into().unwrap();
    assert_eq!((finding.height, finding.place.as_str()), (122, "output 0"));
    assert_eq!(finding.text, "a wanderer has");
}

const VOWS: &[u8] = b"We promise to love each other until the end of time";

/// What the sites of ten years ago did: twenty bytes in place of each address, one output after the other.
#[test]
fn passing_a_text_written_over_several_addresses_is_found_whole() {
    let address = |piece: &[u8]| [b"\x76\xa9", &push(piece)[..], b"\x88\xac"].concat();
    let addresses = |payment: &mut Transaction| pay_to(payment, VOWS.chunks(20).map(address));
    let [finding] =
        found_after("across", addresses, b"to love each other until").try_into().unwrap();
    assert_eq!((finding.height, finding.place.as_str()), (122, "output 0 to 1"));
    assert_eq!(finding.text.as_bytes(), VOWS);
    let [finding] = found_after("in-one", addresses, b"end of time").try_into().unwrap();
    assert_eq!((finding.place.as_str(), finding.text.as_str()), ("output 2", "v..end of time.."));
}

/// Others wrote in place of the keys of an address with several. A key starts with a byte that is no text: 2 before 32 others, 4 before 64.
#[test]
fn passing_a_text_written_in_the_keys_of_an_output_is_found_whole() {
    let text = [VOWS, b", and long after that, wherever we are"].concat();
    for (name, mark, size) in [("short", 2, 32), ("long", 4, 64)] {
        let key = |piece: &[u8]| push(&[&[mark], piece, &vec![b' '; size - piece.len()]].concat());
        let keys: Vec<u8> = text.chunks(size).flat_map(key).collect();
        let script = [&[0x51], &keys[..], &[0x53, 0xae]].concat();
        let where_it_is_cut = &text[size - 10..size + 10];
        let change = |payment: &mut Transaction| pay_to(payment, [script.clone()]);
        let found = found_after(name, change, where_it_is_cut);
        let [finding] = found.try_into().unwrap();
        assert_eq!((finding.height, finding.place.as_str()), (122, "output 0"), "{name}");
    }
}

/// In what the inputs give: in several of them, in a script that is itself a piece, or in the pieces of a witness.
#[test]
fn passing_a_text_cut_among_the_inputs_is_found_whole() {
    let is_found_at = |place: &str, change: &dyn Fn(&mut Transaction)| {
        let [finding] = found_after(place, change, b"love each").try_into().unwrap();
        assert_eq!((finding.height, finding.place.as_str()), (122, place));
    };
    let pieces: Vec<&[u8]> = VOWS.chunks(17).collect();
    is_found_at("input 0 to 1", &|payment| {
        payment.inputs = vec![payment.inputs[0].clone(); 3];
        for (input, piece) in payment.inputs.iter_mut().zip(&pieces) {
            input.script_sig = push(piece);
        }
    });
    let script: Vec<u8> = pieces.iter().flat_map(|piece| push(piece)).collect();
    is_found_at("input 0", &|payment| payment.inputs[0].script_sig = push(&script));
    is_found_at("witness 0", &|payment| {
        payment.inputs[0].witness = Witness::from_items([&script]);
    });
    is_found_at("witness 0", &|payment| {
        payment.inputs[0].witness = Witness::from_items(pieces.clone());
    });
}

/// The same word in two outputs is there twice, and once in each, however many ways lead to it. A word that is cut twice is there twice too.
#[test]
fn derived_each_place_is_given_once() {
    let places = |name: &str, scripts: &[&[u8]]| {
        let scripts: Vec<Vec<u8>> = scripts.iter().map(|script| push(script)).collect();
        let found = found_after(name, |payment| pay_to(payment, scripts.clone()), b"carpet");
        found.into_iter().map(|finding| finding.place).collect::<Vec<_>>()
    };
    let twice = b"a carpet on a carpet";
    assert_eq!(places("once", &[twice, b"no", twice]), ["output 0", "output 2"]);
    let cut_twice: [&[u8]; 4] = [b"a car", b"pet on a", b" red car", b"pet"];
    assert_eq!(places("cut-twice", &cut_twice), ["output 0 to 1", "output 2 to 3"]);
}

/// The four ways to say the size of a piece, the small byte first. A piece cut short is taken as it is.
#[test]
fn derived_the_pieces_of_a_script_are_put_end_to_end() {
    let long = [b'b'; 300];
    let script =
        [b"\x02ab\x4c\x01c\x63\x4d\x2c\x01".as_slice(), &long, b"\x4e\x03\0\0\0def"].concat();
    assert_eq!(
        pieces_of(&script).collect::<Vec<_>>().concat(),
        [b"abc".as_slice(), &long, b"def"].concat()
    );
    assert_eq!(pieces_of(b"\x4e\xff\xff\xff\xffend").next().unwrap(), b"end");
    assert_eq!(pieces_of(b"\x02ab\x4d\x01").collect::<Vec<_>>(), [b"ab"]);
}

#[test]
fn derived_what_is_not_a_letter_is_shown_as_a_dot() {
    assert_eq!(text_around(b"\x6a\x07bitcoin\n\xff", b"coin").unwrap(), "j.bitcoin..");
    let long = [[b'a'; 100].as_slice(), b"wanted", &[b'b'; 100]].concat();
    let expected = format!("{}wanted{}", "a".repeat(BYTES_AROUND), "b".repeat(BYTES_AROUND));
    assert_eq!(text_around(&long, b"wanted").unwrap(), expected);
}
