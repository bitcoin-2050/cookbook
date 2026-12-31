use bitcoin2050_primitives::{Block, Sha256, Transaction, hex, ripemd160};
use bitcoin2050_script::SpentOutput;

use super::*;

fn transactions() -> Vec<Transaction> {
    let blocks = include_str!("../../sample/blocks.hex").lines();
    blocks
        .flat_map(|line| Block::decode_exact(&hex::decode(line).unwrap()).unwrap().transactions)
        .collect()
}

/// The transactions of the sample that spend something: every kind of address is there.
fn payments() -> Vec<Transaction> {
    transactions().into_iter().filter(|transaction| !transaction.is_coinbase()).collect()
}

fn verdicts_of(transaction: &Transaction) -> Vec<Verdict> {
    let coins = coins_of(transaction, &transactions()).unwrap();
    judge(&SignatureVerifier::new(), transaction, &coins).unwrap()
}

#[test]
fn passing_every_payment_of_the_sample_is_valid() {
    assert!(payments().len() >= 9);
    for payment in payments() {
        assert!(verdicts_of(&payment).iter().all(|verdict| *verdict == Verdict::Valid));
    }
}

/// The signature covers what is paid: one satoshi more, and it is that of another transaction.
#[test]
fn breaking_a_payment_changed_after_its_signature_is_refused() {
    for mut payment in payments() {
        payment.outputs[0].value.0 += 1;
        let verdicts = verdicts_of(&payment);
        let is_refused = |verdict| matches!(verdict, &Verdict::Refused(_));
        assert!(verdicts.iter().all(is_refused), "{verdicts:?}");
    }
}

#[test]
fn breaking_a_coin_that_is_missing_is_named() {
    let payment = &payments()[0];
    let error = coins_of(payment, &[]).unwrap_err().to_string();
    let missing = payment.inputs[0].previous_output.txid;
    assert_eq!(error, format!("transaction {missing} is missing"));

    let mut astray = payment.clone();
    astray.inputs[0].previous_output.output_index = 40;
    let error = coins_of(&astray, &transactions()).unwrap_err().to_string();
    assert_eq!(error, "it spends an output that does not exist");
}

#[test]
fn neutral_transactions_that_it_does_not_spend_change_nothing() {
    let payment = &payments()[0];
    let is_spent = |parent: &Transaction| {
        payment.inputs.iter().any(|input| input.previous_output.txid == parent.txid())
    };
    let needed: Vec<Transaction> = transactions().into_iter().filter(is_spent).collect();
    assert_eq!(coins_of(payment, &needed).unwrap(), coins_of(payment, &transactions()).unwrap());
}

/// A block takes a script that leaves something behind, and nodes do not pass it on.
#[test]
fn neutral_what_a_block_takes_and_nodes_do_not_relay_is_told_apart() {
    let mut payment = payments().remove(0);
    let mut coins = coins_of(&payment, &transactions()).unwrap();
    // A coin that anybody can spend, of a kind that no wallet makes: `1 1`.
    coins[0].script_pubkey = vec![0x51, 0x51];
    payment.inputs[0].witness.edit(Vec::clear);
    payment.inputs[0].script_sig.clear();
    let verdict = judge(&SignatureVerifier::new(), &payment, &coins).unwrap().remove(0);
    let words = verdict.to_string();
    assert!(
        words.starts_with("valid, not relayed: ") && words.ends_with("(CLEANSTACK)"),
        "{words}"
    );
}

/// A coin that this witness opens, without a signature.
fn verdict_of_input(script_pubkey: Vec<u8>, witness: Vec<Vec<u8>>) -> String {
    verdict_of_scripts(script_pubkey, &[], witness)
}

fn verdict_of_scripts(script_pubkey: Vec<u8>, script_sig: &[u8], witness: Vec<Vec<u8>>) -> String {
    let mut payment = payments().remove(0);
    payment.inputs.truncate(1);
    payment.inputs[0].script_sig = script_sig.to_vec();
    payment.inputs[0].witness.edit(|items| *items = witness);
    let coins = [SpentOutput { amount_sats: 100_000_000, script_pubkey }];
    judge(&SignatureVerifier::new(), &payment, &coins).unwrap().remove(0).to_string()
}

/// Every script says yes here, and yet nodes keep the transaction for themselves: `valid` alone would say the contrary.
#[test]
fn breaking_an_input_that_nodes_would_keep_is_not_said_valid() {
    let of_script = |script: &[u8]| [&[0, 32], Sha256::digest(script).as_slice()].concat();
    // `2DROP DROP 1`, and three items that it does not look at.
    let (drops, one) = (vec![0x6d, 0x75, 0x51], vec![1_u8]);
    let with = |items: Vec<Vec<u8>>| {
        verdict_of_input(of_script(&drops), [items, vec![drops.clone()]].concat())
    };
    assert_eq!(with(vec![one.clone(), one.clone(), vec![7; 80]]), "valid");
    let words = "valid, not relayed: its witness has an item of more than 80 bytes (bad-witness-nonstandard)";
    assert_eq!(with(vec![one.clone(), one.clone(), vec![7; 81]]), words);

    // A push and DROP, many times, and 1: a short script, and one of more than 3,600 bytes.
    let long = |drops: usize| [[0x57, 0x75].repeat(drops), vec![0x51]].concat();
    let pushes = |script: Vec<u8>| verdict_of_input(of_script(&script), vec![script]);
    let larger = |count: usize| [&[0x4d, 8, 2][..], &[7; 520], &[0x75]].concat().repeat(count);
    let long_script = [larger(7), long(1)].concat();
    assert_eq!(pushes(long(200)), "valid");
    let words =
        "valid, not relayed: its script has more than 3,600 bytes (bad-witness-nonstandard)";
    assert_eq!(pushes(long_script), words);

    // A hundred items, and one more. The script drops them two by two.
    let drops = |pairs: usize| [vec![0x6d; pairs], vec![0x51]].concat();
    let dropped = |pairs: usize| {
        let items = vec![vec![7]; 2 * pairs];
        verdict_of_input(of_script(&drops(pairs)), [items, vec![drops(pairs)]].concat())
    };
    assert_eq!(dropped(50), "valid");
    let words = "valid, not relayed: its witness has more than 100 items (bad-witness-nonstandard)";
    assert_eq!(dropped(51), words);

    // An anchor is there for whoever wants to add a fee, and takes nothing.
    let anchor = vec![0x51, 2, 0x4e, 0x73];
    assert_eq!(verdict_of_input(anchor.clone(), vec![]), "valid");
    let words =
        "valid, not relayed: an anchor is spent without a witness (bad-witness-nonstandard)";
    assert_eq!(verdict_of_input(anchor, vec![one]), words);
    // `1` alone: any input opens it, and it is no address.
    let words = "valid, not relayed: its coin is at no kind of address that they know (bad-txns-nonstandard-inputs)";
    assert_eq!(verdict_of_input(vec![0x51], vec![]), words);
}

/// A coin of taproot that anybody opens by a script, `DROP 1`, under the key whose secret is 1.
#[test]
fn breaking_a_taproot_input_that_nodes_would_keep_is_not_said_valid() {
    let program = "51200167903066e3314c4e04cfddc3649dbac70c81d367f1818f4df5759a3255b0d4";
    let control = "c179be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798";
    let opened = |item_bytes: usize, annex: &[Vec<u8>]| {
        let items = vec![vec![7; item_bytes], vec![0x75, 0x51], hex::decode(control).unwrap()];
        verdict_of_input(hex::decode(program).unwrap(), [items, annex.to_vec()].concat())
    };
    assert_eq!(opened(80, &[]), "valid");
    let words = "valid, not relayed: its witness has an item of more than 80 bytes (bad-witness-nonstandard)";
    assert_eq!(opened(81, &[]), words);
    let words = "valid, not relayed: its witness has an annex, that nothing uses yet (bad-witness-nonstandard)";
    assert_eq!(opened(80, &[vec![0x50, 1]]), words);
}

/// The script behind an old address in `3…`: too many signatures to check, or too much to push.
#[test]
fn breaking_an_old_script_that_nodes_would_keep_is_not_said_valid() {
    let opened = |redeem: &[u8], items: &[u8]| {
        let hash = ripemd160(&Sha256::digest(redeem));
        let script = [&[0xa9, 20][..], &hash, &[0x87]].concat();
        verdict_of_scripts(script, &[items, &[redeem.len() as u8], redeem].concat(), vec![])
    };
    // `1 IF 1 ELSE CHECKSIG CHECKSIG … ENDIF`: they count, run or not.
    let checks =
        |count: usize| [&[0x51, 0x63, 0x51, 0x67][..], &vec![0xac; count], &[0x68]].concat();
    assert_eq!(opened(&checks(15), &[]), "valid");
    let words = "valid, not relayed: its script checks more than 15 signatures (bad-txns-nonstandard-inputs)";
    assert_eq!(opened(&checks(16), &[]), words);

    let item = [&[0x4d, 8, 2][..], &[7; 520]].concat();
    assert_eq!(opened(&[0x6d, 0x51], &item.repeat(2)), "valid");
    let words = "valid, not relayed: its input script has more than 1,650 bytes (scriptsig-size)";
    assert_eq!(opened(&[0x6d, 0x6d, 0x51], &item.repeat(4)), words);
}

/// `NOP` before the signature of an old address: it does nothing, and it is not signed. A block takes it.
#[test]
fn breaking_an_input_script_that_does_more_than_push_is_not_relayed() {
    let is_old = |payment: &Transaction| {
        let script = &coins_of(payment, &transactions()).unwrap()[0].script_pubkey;
        script.starts_with(&[0x76, 0xa9])
    };
    let mut payment = payments().into_iter().find(is_old).unwrap();
    payment.inputs[0].script_sig.insert(0, 0x61);
    let words =
        "valid, not relayed: its input script does more than push items (scriptsig-not-pushonly)";
    assert_eq!(verdicts_of(&payment)[0].to_string(), words);
}

/// The fee, the amounts and the version are those of the whole.
#[test]
fn breaking_the_whole_is_judged_too() {
    let payment = payments().remove(0);
    let coins = coins_of(&payment, &transactions()).unwrap();
    let judged = |change: &dyn Fn(&mut Transaction)| {
        let mut changed = payment.clone();
        change(&mut changed);
        let verdicts = judge_the_whole(&changed, &coins);
        verdicts.iter().map(Verdict::to_string).collect::<Vec<_>>()
    };
    assert_eq!(judged(&|_| {}), [""; 0]);
    let words = "refused: it pays more than it spends (bad-txns-in-belowout)";
    assert_eq!(judged(&|changed| changed.outputs[0].value.0 += 100_000_000_000), [words]);
    let words = "refused: it pays nobody, it has no output (bad-txns-vout-empty)";
    assert_eq!(judged(&|changed| changed.outputs.clear()), [words]);
    let words = "refused: an output holds less than nothing (bad-txns-vout-negative)";
    assert_eq!(judged(&|changed| changed.outputs[0].value.0 = -1), [words]);
    let words = "refused: an output holds more than all the bitcoins (bad-txns-vout-toolarge)";
    assert_eq!(judged(&|changed| changed.outputs[0].value.0 = 2_100_000_000_000_001), [words]);
    let words = "refused: it pays more than all the bitcoins (bad-txns-txouttotal-toolarge)";
    let twice_all_of_them = |changed: &mut Transaction| {
        changed.outputs[0].value.0 = 2_100_000_000_000_000;
        changed.outputs.push(changed.outputs[0].clone());
    };
    assert_eq!(judged(&twice_all_of_them), [words]);
    let words = "refused: it spends the same coin twice (bad-txns-inputs-duplicate)";
    assert_eq!(judged(&|changed| changed.inputs.push(changed.inputs[0].clone())), [words]);
    let words = "valid, not relayed: its version is 9, and they know 1, 2 and 3 (version)";
    assert_eq!(judged(&|changed| changed.version = 9), [words]);
    let words = "valid, not relayed: output 0 goes to no kind of address (scriptpubkey)";
    assert_eq!(judged(&|changed| changed.outputs[0].script_pubkey = vec![0x51].into()), [words]);
}

/// Too small, too large, or too long to check. The size that counts is without the signatures, or with a quarter of them.
#[test]
fn breaking_a_transaction_of_another_size_is_not_relayed() {
    let payment = payments().remove(0);
    let coins = coins_of(&payment, &transactions()).unwrap();
    let judged = |version: i32, scripts: Vec<Vec<u8>>| {
        let mut changed = payment.clone();
        changed.version = version;
        changed.inputs.truncate(1);
        let output = |script: Vec<u8>| {
            let mut output = payment.outputs[0].clone();
            (output.value.0, output.script_pubkey) = (1_000, script.into());
            output
        };
        changed.outputs = scripts.into_iter().map(output).collect();
        judge_the_whole(&changed, &coins).iter().map(Verdict::to_string).collect::<Vec<_>>()
    };
    let note =
        |size: u32| [&[0x6a, 0x4e], &size.to_le_bytes()[..], &vec![7; size as usize]].concat();
    let multisig = [&[0x51, 33, 2][..], &[7; 32], &[0x51, 0xae]].concat();

    let words = "valid, not relayed: it has 64 bytes, 65 at least (tx-size-small)";
    assert_eq!(judged(2, vec![vec![0x51, 2, 0x4e, 0x73]]), [words]);
    assert_eq!(judged(2, vec![vec![0x6a, 0x01, 7, 0x01, 8]]), [""; 0]);

    assert_eq!(judged(2, vec![note(99_000)]), [""; 0]);
    let heavy = judged(2, vec![note(100_000)]);
    assert!(heavy[0].ends_with("units, 400000 at most (tx-size)"), "{heavy:?}");

    assert_eq!(judged(3, vec![note(9_000)]), [""; 0]);
    let words = "valid, not relayed: its version is 3, and it has more than 10000 virtual bytes (TRUC-violation)";
    assert_eq!(judged(3, vec![note(11_000)]), [words]);

    // Outside of the witnesses, a CHECKMULTISIG counts for twenty signatures, and each of them for four.
    assert_eq!(judged(2, vec![multisig.clone(); 200]), [""; 0]);
    let words =
        "valid, not relayed: it has too many signatures to check (bad-txns-too-many-sigops)";
    assert_eq!(judged(2, vec![multisig; 201]), [words]);
}

/// What nodes know: a bare key, some keys, a note. Another number of keys, or another form, is unknown to them.
#[test]
fn neutral_the_old_kinds_of_outputs_are_still_relayed() {
    let mut payment = payments().remove(0);
    let coins = coins_of(&payment, &transactions()).unwrap();
    let key = [&[33, 2][..], &[7; 32]].concat();
    let keys = |required: u8, count: u8| {
        [&[0x50 + required], key.repeat(count.into()).as_slice(), &[0x50 + count, 0xae]].concat()
    };
    let note = [&[0x6a, 4][..], b"note"].concat();
    let mut is_relayed = |script: Vec<u8>| {
        payment.outputs[0].script_pubkey = script.into();
        judge_the_whole(&payment, &coins).is_empty()
    };
    for script in [[key.as_slice(), &[0xac]].concat(), keys(1, 1), keys(2, 3), note] {
        assert!(is_relayed(script.clone()), "{}", hex::encode(&script));
    }
    let two_and_a_half = [&[0x52], key.as_slice(), &key[..20], &[0x52, 0xae]].concat();
    for script in [keys(3, 2), keys(2, 4), two_and_a_half, vec![0x6a, 0x61], key.clone()] {
        assert!(!is_relayed(script.clone()), "{}", hex::encode(&script));
    }
}

#[test]
fn inverse_putting_the_amount_back_makes_it_valid_again() {
    let mut payment = payments().remove(0);
    payment.outputs[0].value.0 += 1;
    assert_ne!(verdicts_of(&payment)[0], Verdict::Valid);
    payment.outputs[0].value.0 -= 1;
    assert_eq!(verdicts_of(&payment)[0], Verdict::Valid);
}

#[test]
fn derived_there_is_one_verdict_for_each_input() {
    for payment in payments() {
        assert_eq!(verdicts_of(&payment).len(), payment.inputs.len());
    }
}

/// The page says what comes on the screen when an amount of its sample is changed.
#[test]
fn derived_the_refusal_of_the_page_is_that_of_its_sample() {
    let sample = |name: &str| format!("{}/../sample/{name}", env!("CARGO_MANIFEST_DIR"));
    let mut payment = read_one(&sample("transaction.hex")).unwrap();
    let parents = read_transactions(&sample("parents.hex")).unwrap();
    let coins = coins_of(&payment, &parents).unwrap();
    payment.outputs[0].value.0 += 1;
    let page = include_str!("../README.md");
    for verdict in judge(&SignatureVerifier::new(), &payment, &coins).unwrap() {
        let said = verdict.to_string();
        assert!(page.contains(&format!("each of them says `{said}`")), "{said}");
    }
}

/// The reason is a sentence for people, then the name that every node gives.
#[test]
fn derived_a_refusal_is_said_in_words() {
    let payment = &mut payments()[0];
    payment.outputs[0].value.0 += 1;
    let expected = "refused: a wrong signature: it was made for another transaction, another amount or by another key (SCHNORR_SIG)";
    assert_eq!(verdicts_of(payment)[0].to_string(), expected);
}
