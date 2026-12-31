use bitcoin2050_consensus::{ChainParameters, UnixTimeSeconds};
use bitcoin2050_primitives::address::{AddressPrefixes, Destination, encode_destination};
use bitcoin2050_primitives::{BlockHeader, Hash256};

use super::*;
use crate::payment::has_a_transaction_on_its_way;

#[cfg(unix)]
#[path = "../../zstd/shared/one_piece.rs"]
mod one_piece;

const BLOCKS: &str = include_str!("../../sample/blocks.hex");
const TRANSACTION: &str = include_str!("../../sample/transaction.hex");
const TXID: &str = include_str!("../../sample/transaction.txid");
const NOW: UnixTimeSeconds = UnixTimeSeconds::new(1_900_000_000);

fn chain_up_to(height: usize) -> CheckedChain {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/headers.hex");
    let mut headers = read_headers(&sample).unwrap();
    headers.truncate(height + 1);
    CheckedChain::check_whole(headers, &ChainParameters::REGTEST, NOW).unwrap()
}

fn chain() -> CheckedChain {
    chain_up_to(122)
}

/// The payment of the sample, in block 113 with others, and its proof.
fn payment() -> Payment {
    Payment {
        transaction: Transaction::decode_exact(&hex::decode(TRANSACTION.trim()).unwrap()).unwrap(),
        proof: prove(BLOCKS, &TXID.trim().parse().unwrap()).unwrap(),
    }
}

fn why<Answer: std::fmt::Debug>(outcome: Result<Answer, Box<dyn Error>>) -> String {
    outcome.unwrap_err().to_string()
}

/// Whoever may write beside the proof leads it over a file of ours, under each name that the program of today, or of tomorrow, may take.
#[cfg(unix)]
#[test]
fn breaking_a_link_beside_the_proof_is_not_followed() {
    let folder = std::env::temp_dir().join(format!("was-i-paid-link-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (proof, thesis) = (folder.join("proof"), folder.join("thesis"));
    std::fs::write(&thesis, "years of work").unwrap();
    for ending in [".unfinished".to_owned(), format!(".{}.unfinished", std::process::id())] {
        std::os::unix::fs::symlink(&thesis, format!("{}{ending}", proof.display())).unwrap();
    }
    write_whole(&proof, b"a proof").unwrap();
    assert_eq!(std::fs::read_to_string(&thesis).unwrap(), "years of work");
    assert!(!proof.is_symlink());
    // The lock of the list stays from one payment to the next: a link in its place is refused, and nothing is made where it leads.
    let (lock, not_there) = (folder.join("paid.lock"), folder.join("not-there"));
    std::os::unix::fs::symlink(&not_there, &lock).unwrap();
    let refused = count_once(&folder.join("paid"), &[format!("{}:0", TXID.trim())], "ana");
    assert_eq!(refused, Err(format!("{}: a link is in the place of this file", lock.display())));
    assert!(!not_there.exists());
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn passing_a_payment_of_the_sample_is_proved_with_its_amount() {
    assert_eq!(payment().confirmations(&chain()).unwrap(), 10);
    let output = &payment().transaction.outputs[0];
    let paid = Destination::of_script(&output.script_pubkey);
    let address = encode_destination(&paid.unwrap(), &AddressPrefixes::REGTEST);
    assert_eq!(payment().amount_to(&address).unwrap(), output.value);
}

#[test]
fn breaking_a_payment_that_is_not_in_the_block_is_refused() {
    // One satoshi more: another transaction, that no block has.
    let mut richer = payment();
    richer.transaction.outputs[0].value.0 += 1;
    assert_eq!(why(richer.confirmations(&chain())), "the proof does not lead to block 113");

    let mut elsewhere = payment();
    elsewhere.proof["block_height"] = json!(112);
    assert_eq!(why(elsewhere.confirmations(&chain())), "the proof does not lead to block 112");
    let wanted = Txid::default();
    assert_eq!(why(prove(BLOCKS, &wanted)), format!("no block has the transaction {wanted}"));
}

/// A proof comes from a stranger: whatever is missing in it is said.
#[test]
fn breaking_a_proof_with_a_part_missing_is_refused() {
    for (part, words) in [
        ("block_height", "the proof has no block_height"),
        ("pos", "the proof has no pos"),
        ("merkle", "the proof has no merkle"),
    ] {
        let mut broken = payment();
        broken.proof[part] = Value::Null;
        assert_eq!(why(broken.confirmations(&chain())), words);
    }
    for too_large in [1_000_000, u64::MAX] {
        let mut broken = payment();
        broken.proof["pos"] = json!(too_large);
        assert_eq!(why(broken.confirmations(&chain())), "no block has such a place");
    }
    let mut early = payment();
    early.proof["block_height"] = json!(123);
    assert_eq!(why(early.confirmations(&chain())), "the header of block 123 is not here yet");
}

/// The headers of a chain that somebody made alone follow every rule but have no work behind them.
#[test]
fn breaking_headers_with_too_little_work_are_not_believed() {
    let first = "0100000000000000000000000000000000000000000000000000000000000000000000003ba3edfd7a7b12\
                 b27ac72c3e67768f617fc81bc3888a51323a9fb8aa4b1e5e4a29ab5f49ffff001d1dac2b7c";
    let first = BlockHeader::decode_exact(&hex::decode(first).unwrap()).unwrap();
    let alone = CheckedChain::check_whole(vec![first], &ChainParameters::MAINNET, NOW);
    assert_eq!(alone.unwrap_err(), "these headers are not the whole chain, or not the real one");
}

/// A folder of its own for each test, removed at the end, with the list of the payments that were counted.
struct Till(std::path::PathBuf);

impl Till {
    fn new(name: &str) -> Self {
        let name = format!("was-i-paid-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        Self(folder.join("counted.txt"))
    }
}

impl Drop for Till {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.parent().unwrap());
    }
}

fn address_of(output: usize) -> String {
    let output = &payment().transaction.outputs[output];
    let paid = Destination::of_script(&output.script_pubkey);
    encode_destination(&paid.unwrap(), &AddressPrefixes::REGTEST)
}

/// The second customer shows the payment of the first one, that everybody can read in the chain.
#[test]
fn breaking_a_payment_shown_twice_counts_once() {
    let till = Till::new("twice");
    let coins = payment().coins_to(&address_of(0)).unwrap();
    assert_eq!(coins, [format!("{}:0", TXID.trim())]);
    assert_eq!(count_once(&till.0, &coins, "1.25 cheese"), Ok(()));
    let refused = count_once(&till.0, &coins, "1.25 cheese");
    let words = format!("{}, line 1: this payment was counted already", till.0.display());
    assert_eq!(refused, Err(words));
    // The same address in capitals is the same payment, and so is the transaction with another signature: no name of a coin changes.
    assert_eq!(payment().coins_to(&address_of(0).to_uppercase()).unwrap(), coins);
    let mut signed_again = payment();
    signed_again.transaction.inputs[0].witness = bitcoin2050_primitives::Witness::default();
    assert_ne!(signed_again.transaction, payment().transaction);
    assert_eq!(signed_again.coins_to(&address_of(0)).unwrap(), coins);
    assert_eq!(fs::read_to_string(&till.0).unwrap(), format!("{} 1.25 cheese\n", coins[0]));
}

/// Two sales paid by one transaction, at two addresses: both count.
#[test]
fn neutral_the_other_payments_still_count() {
    let till = Till::new("others");
    for output in [0, 1] {
        let coins = payment().coins_to(&address_of(output)).unwrap();
        assert_eq!(count_once(&till.0, &coins, "paid"), Ok(()), "{output}");
    }
    assert_eq!(fs::read_to_string(&till.0).unwrap().lines().count(), 2);
}

#[test]
fn breaking_a_file_that_is_no_list_is_left_as_it_is() {
    let till = Till::new("no-list");
    let coins = [format!("{}:0", TXID.trim())];
    for text in ["{\"pos\":1}", "fd0b:0 1.25\n"] {
        fs::write(&till.0, text).unwrap();
        let words = "this is no payment, and nothing was written in this file";
        let words = format!("{}, line 1: {words}", till.0.display());
        assert_eq!(count_once(&till.0, &coins, "paid"), Err(words), "{text}");
        assert_eq!(fs::read_to_string(&till.0).unwrap(), text);
    }
}

/// Opened in an editor, and saved with its mark at the start, an empty line, and no last end of line.
#[test]
fn neutral_a_list_that_an_editor_saved_still_counts() {
    let till = Till::new("editor");
    let [old, new] = [7, 0].map(|output| [format!("{}:{output}", TXID.trim())]);
    fs::write(
        &till.0,
        format!("\u{feff}{} paid\r\n\r\n{} paid", old[0], old[0].replace(":7", ":8")),
    )
    .unwrap();
    let refused = count_once(&till.0, &old, "paid").unwrap_err();
    assert!(refused.ends_with("line 1: this payment was counted already"), "{refused}");
    assert_eq!(count_once(&till.0, &new, "paid"), Ok(()));
    let refused = count_once(&till.0, &new, "paid").unwrap_err();
    assert!(refused.ends_with("line 4: this payment was counted already"), "{refused}");
}

/// Somebody opened the list in a spreadsheet, that wrote it again in capitals, or with a zero in front of a number.
#[test]
fn breaking_a_payment_written_in_another_way_is_still_counted_once() {
    let till = Till::new("capitals");
    let coins = [format!("{}:1", TXID.trim())];
    for line in [coins[0].to_uppercase(), format!("{}:01", TXID.trim())] {
        let list = format!("{line} 1.25 cheese\n");
        fs::write(&till.0, &list).unwrap();
        let words = format!("{}, line 1: this payment was counted already", till.0.display());
        assert_eq!(count_once(&till.0, &coins, "1.25 cheese"), Err(words));
        assert_eq!(fs::read_to_string(&till.0).unwrap(), list);
        // Another output of the same payment is another sale.
        assert_eq!(count_once(&till.0, &[format!("{}:10", TXID.trim())], "paid"), Ok(()));
    }
}

/// Eight tills are shown the same payment at the same moment, forty times.
#[test]
fn derived_one_till_out_of_eight_counts_it() {
    let till = Till::new("eight");
    let start = std::sync::Barrier::new(8);
    for payment in 0..40 {
        let coins = [format!("{}:{payment}", TXID.trim())];
        let shown = || {
            start.wait();
            count_once(&till.0, &coins, "paid")
        };
        let told: Vec<Result<(), String>> = std::thread::scope(|scope| {
            let tills: Vec<_> = (0..8).map(|_| scope.spawn(shown)).collect();
            tills.into_iter().map(|till| till.join().unwrap()).collect()
        });
        assert_eq!(told.iter().filter(|told| told.is_ok()).count(), 1, "{told:?}");
    }
    assert_eq!(fs::read_to_string(&till.0).unwrap().lines().count(), 40);
}

#[test]
fn neutral_an_address_that_is_not_paid_receives_nothing() {
    let another = "bcrt1qqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqdku202";
    let words = format!("this transaction pays nothing to {another}");
    assert_eq!(why(payment().amount_to(another)), words);
}

#[test]
fn inverse_every_transaction_of_the_blocks_has_a_proof_that_leads_to_its_block() {
    let chain = chain();
    for (height, line) in BLOCKS.lines().enumerate() {
        for transaction in Block::decode_exact(&hex::decode(line).unwrap()).unwrap().transactions {
            let proof = prove(BLOCKS, &transaction.txid()).unwrap();
            let payment = Payment { transaction, proof };
            assert_eq!(payment.confirmations(&chain).unwrap(), 123 - height);
        }
    }
}

#[test]
fn derived_each_new_block_adds_one_confirmation() {
    assert_eq!(payment().confirmations(&chain_up_to(113)).unwrap(), 1);
    assert_eq!(payment().confirmations(&chain_up_to(114)).unwrap(), 2);
}

/// The smallest transaction has 64 bytes. Cut in two, it looks like two hashes of a proof, and its last half like a payment.
#[test]
fn breaking_a_proof_that_goes_through_a_transaction_is_refused() {
    let small = [
        [2, 0, 0, 0, 1].as_slice(),      // the version, one input
        &[7; 36],                        // the coin that it spends
        &[0, 0xff, 0xff, 0xff, 0xff, 1], // no script, the sequence, one output
        &1_000_u64.to_le_bytes(),
        &[4, 0x51, 0x51, 0x51, 0x51], // a script of four bytes
        &[0; 4],
    ]
    .concat();
    assert_eq!(small.len(), 64);
    let half =
        |range: std::ops::Range<usize>| Hash256::from_bytes(small[range].try_into().unwrap());
    let false_payment = Txid::from_hash(half(32..64));
    let siblings = vec![half(0..32), Hash256::double_sha256(b"another")];
    let trick = MerkleProof::from_parts(1, siblings).unwrap();
    assert!(has_a_transaction_on_its_way(&false_payment, &trick));

    let honest = MerkleProof::from_parts(1, vec![Hash256::double_sha256(b"one")]).unwrap();
    assert!(!has_a_transaction_on_its_way(&false_payment, &honest));
}

/// Two programs that write in one log: no line is in the middle of another.
#[cfg(unix)]
#[test]
fn derived_an_error_leaves_in_one_piece() {
    let first = one_piece::first_piece_of(|| {
        command_line::ended("till", Err("prices.csv: line 7 has no price".into()))
    });
    assert_eq!(first, "till: prices.csv: line 7 has no price\n");
}
