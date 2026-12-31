use bitcoin2050_primitives::{SerializedAmount, Transaction, hex};
use bitcoin2050_script::SpentOutput;

use super::*;

const CUSTOMER: &str = "bcrt1qjy4eldg62rj0sdh42sykakh0hw9u06wcdycesa";
const OURS: &str = "bcrt1qcaffqvzjv09lxg86nfgwa80h9k5zerm64hurqs";
const NOW: Now = Now { height: 122, seconds: 1_800_000_000 };

fn read(text: &str) -> Vec<Transaction> {
    let decode = |line: &str| Transaction::decode_exact(&hex::decode(line.trim()).unwrap());
    text.lines().map(|line| decode(line).unwrap()).collect()
}

/// The withdrawal of the sample: 1.25 for the customer, the change for us, 3,450 satoshis for the miner.
fn withdrawal() -> Transaction {
    read(include_str!("../../sample/transaction.hex")).remove(0)
}

fn coins() -> Vec<SpentOutput> {
    coins_of(&withdrawal(), &read(include_str!("../../sample/parents.hex"))).unwrap()
}

fn order(outputs: &[&str]) -> Order {
    Order::read("0.0001", outputs).unwrap()
}

fn customer(amount: &str) -> String {
    format!("{CUSTOMER}={amount}")
}

/// The faults of a withdrawal, against the order that was given.
fn faults(withdrawal: &Transaction, outputs: &[&str]) -> Vec<String> {
    check(withdrawal, &coins(), &order(outputs), &NOW).unwrap().faults
}

/// The faults, without those of the signatures: a test that changes an amount breaks them all.
fn faults_of_the_money(withdrawal: &Transaction, outputs: &[&str]) -> Vec<String> {
    let mut faults = faults(withdrawal, outputs);
    faults.retain(|fault| !fault.contains("the signature is wrong"));
    faults
}

#[test]
fn passing_the_withdrawal_that_was_asked_for_has_no_fault() {
    let order = order(&[&customer("1.25"), OURS]);
    let verdict = check(&withdrawal(), &coins(), &order, &NOW).unwrap();
    assert_eq!(verdict.faults, [""; 0]);
    assert_eq!(verdict.fee, Some(SerializedAmount(3_450)));
}

#[test]
fn breaking_another_amount_another_address_or_another_fee_is_said() {
    let refused = faults(&withdrawal(), &[&customer("1.2"), OURS]);
    assert_eq!(refused, [format!("{CUSTOMER} receives 1.25000000, not 1.20000000")]);

    // The change goes to somebody else: the customer sees nothing, and we lose it.
    let refused = faults(&withdrawal(), &[&customer("1.25")]);
    assert_eq!(refused, ["output 0: 0.99992870 goes to an address that nobody asked for"]);

    let order = Order::read("0.00003449", &[&customer("1.25"), OURS]).unwrap();
    let refused = check(&withdrawal(), &coins(), &order, &NOW).unwrap().faults;
    assert_eq!(refused, ["its fee is 0.00003450, more than 0.00003449"]);
}

#[test]
fn breaking_a_withdrawal_changed_after_its_signature_is_refused() {
    let mut changed = withdrawal();
    changed.lock_time += 1;
    let words = "its script answers no: most often, the signature is wrong, or of another transaction or amount";
    let expected: Vec<String> = (0..3).map(|input| format!("input {input}: {words}")).collect();
    assert_eq!(faults(&changed, &[&customer("1.25"), OURS]), expected);
}

#[test]
fn breaking_a_coin_spent_twice_or_made_up_amounts_are_refused() {
    let outputs = [&*customer("1.25"), OURS];
    let mut twice = withdrawal();
    twice.inputs[2] = twice.inputs[0].clone();
    let refused = faults_of_the_money(&twice, &outputs);
    let words = "no block would take it: it spends the same coin twice (bad-txns-inputs-duplicate)";
    assert!(refused.contains(&words.to_owned()), "{refused:?}");

    for (change, why) in [
        (i64::MAX, "an output holds more than all the bitcoins (bad-txns-vout-toolarge)"),
        (-1, "an output holds less than nothing (bad-txns-vout-negative)"),
        (1_000_000_000, "it pays more than it spends (bad-txns-in-belowout)"),
    ] {
        let mut too_much = withdrawal();
        too_much.outputs[0].value.0 = change;
        let refused = faults_of_the_money(&too_much, &outputs);
        assert_eq!(refused, [format!("no block would take it: {why}")], "{change}");
    }
}

/// Everything goes to the miner: with a limit that is large enough, only the missing outputs tell it.
#[test]
fn breaking_a_withdrawal_that_pays_nobody_is_refused() {
    let mut nobody = withdrawal();
    nobody.outputs.clear();
    let order = Order::read("0.99999999", &[OURS]).unwrap();
    let refused = check(&nobody, &coins(), &order, &NOW).unwrap().faults;
    let words = "no block would take it: it pays nobody, it has no output (bad-txns-vout-empty)";
    assert!(refused.contains(&words.to_owned()), "{refused:?}");
}

/// Signed for later: the signatures are good, and every node refuses it today.
#[test]
fn breaking_a_withdrawal_that_must_wait_does_not_leave() {
    let outputs = [&*customer("1.25"), OURS];
    let with = |lock_time: u32, sequence: u32| {
        let mut waiting = withdrawal();
        waiting.lock_time = lock_time;
        waiting.inputs[0].sequence = sequence;
        faults_of_the_money(&waiting, &outputs)
    };
    assert_eq!(with(1_122, 0xffff_fffd), ["it cannot leave before block 1122, and this is 122"]);
    assert_eq!(with(122, 0xffff_fffd), [""; 0]);
    let an_hour_ago = 1_800_000_000 - 3_600;
    let words = format!("it cannot leave before {an_hour_ago} seconds after 1970");
    assert_eq!(with(an_hour_ago, 0xffff_fffd), [words]);
    assert_eq!(with(an_hour_ago - 7_200, 0xffff_fffd), [""; 0]);
    let words = "input 0: its coin must be 144 blocks old, ask your node";
    assert_eq!(with(0, 144), [words]);
    let words = "input 0: its coin must be 7 times 512 seconds old, ask your node";
    assert_eq!(with(0, 7 | 1 << 22), [words]);
}

/// Everything is as it was asked, and the withdrawal would stay on the first node: too small a fee or an amount, another version.
#[test]
fn breaking_what_nodes_would_not_relay_does_not_leave() {
    let relayed = |change: &dyn Fn(&mut Transaction)| {
        let mut changed = withdrawal();
        change(&mut changed);
        let sent = changed.outputs[1].value.to_decimal();
        faults_of_the_money(&changed, &[&customer(&sent), OURS])
    };
    let fee = "the nodes would not relay it: its fee is 0.00000000, 0.00000035 at least (min relay fee not met)";
    assert_eq!(relayed(&|changed| changed.outputs[0].value.0 += 3_450), [fee]);
    // One satoshi for ten virtual bytes, rounded up.
    assert_eq!(relayed(&|changed| changed.outputs[0].value.0 += 3_450 - 35), [""; 0]);

    let dust =
        "the nodes would not relay it: output 1 holds 0.00000293, 0.00000294 at least (dust)";
    let pays = |sats| {
        move |changed: &mut Transaction| {
            changed.outputs[0].value.0 += changed.outputs[1].value.0 - sats;
            changed.outputs[1].value.0 = sats;
        }
    };
    assert_eq!(relayed(&pays(293)), [dust]);
    assert_eq!(relayed(&pays(294)), [""; 0]);

    for version in [4, 0, -1] {
        let words = format!(
            "the nodes would not relay it: its version is {version}, and they know 1, 2 and 3 (version)"
        );
        assert_eq!(relayed(&|changed| changed.version = version), [words]);
    }
}

/// Nodes read the version without its sign: `-1` is a large one, and the wait counts.
#[test]
fn breaking_a_wait_counts_in_a_version_below_zero() {
    let mut waiting = withdrawal();
    (waiting.version, waiting.lock_time, waiting.inputs[0].sequence) = (-1, 0, 50_000);
    let refused = faults_of_the_money(&waiting, &[&customer("1.25"), OURS]);
    assert_eq!(refused[0], "input 0: its coin must be 50000 blocks old, ask your node");
}

#[test]
fn breaking_an_order_that_means_nothing_is_refused() {
    let words = |fee: &str, outputs: &[&str]| Order::read(fee, outputs).err().unwrap();
    // Written in satoshis, this would let ten thousand bitcoins of fee go.
    assert_eq!(words("10000", &[]), "10000: the largest fee is in bitcoins, such as 0.0001");
    assert_eq!(words("0.0001", &["nobody=1"]), "nobody is not an address");
    assert!(words("0.0001", &[&customer("a lot")]).starts_with("a lot: "));
    let both = "an address is both ours and that of a customer";
    assert_eq!(words("0.0001", &[CUSTOMER, &customer("1.25")]), both);
}

#[test]
fn breaking_a_file_of_two_transactions_is_refused() {
    let file = std::env::temp_dir().join(format!("check-withdrawal-{}", std::process::id()));
    let one = include_str!("../../sample/transaction.hex");
    let name = file.display().to_string();
    let said = |text: String| {
        std::fs::write(&file, text).unwrap();
        read_one(&name).err()
    };
    assert_eq!(said(format!("{one}\n\n")), None);
    assert_eq!(
        said(format!("{one}{one}")),
        Some(format!("{name}: it holds 2 transactions, give one"))
    );
    assert_eq!(said("\n".to_owned()), Some(format!("{name}: there is no transaction in it")));
    let cut = said(format!("{one}\n{}", &one[..100])).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert!(cut.starts_with(&format!("{name}, line 3: this is not a transaction: ")), "{cut}");
}

#[test]
fn neutral_an_address_of_ours_that_receives_nothing_is_no_fault() {
    let outputs = [&*customer("1.25"), OURS, "bcrt1qqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqdku202"];
    assert_eq!(faults(&withdrawal(), &outputs), [""; 0]);
}

/// One satoshi moved from the change to the customer: the sum is the same, and it is seen.
#[test]
fn inverse_what_leaves_one_output_and_enters_another_is_seen() {
    let mut moved = withdrawal();
    moved.outputs[0].value.0 -= 1;
    moved.outputs[1].value.0 += 1;
    let refused = faults_of_the_money(&moved, &[&customer("1.25"), OURS]);
    assert_eq!(refused, [format!("{CUSTOMER} receives 1.25000001, not 1.25000000")]);
}

/// Two withdrawals of one customer in the same transaction, in one output or in two.
#[test]
fn derived_two_orders_for_one_address_are_added_up() {
    let outputs = [&*customer("1"), &customer("0.25"), OURS];
    assert_eq!(faults(&withdrawal(), &outputs), [""; 0]);
    let mut in_two = withdrawal();
    in_two.outputs[1].value.0 = 100_000_000;
    let mut other = in_two.outputs[1].clone();
    other.value.0 = 25_000_000;
    in_two.outputs.push(other);
    assert_eq!(faults_of_the_money(&in_two, &outputs), [""; 0]);
}
