use bitcoin2050_primitives::{SerializedAmount, hex};

use super::*;

const ADDRESS: &str = "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq";

fn refusal(typed: &str) -> String {
    read_payment(typed).unwrap_err()
}

#[test]
fn passing_a_link_gives_the_address_and_the_amount_to_the_satoshi() {
    let payment = read_payment(&format!("bitcoin:{ADDRESS}?amount=0.29&label=My%20shop")).unwrap();
    assert_eq!(payment.address, ADDRESS);
    assert_eq!(payment.amount, Some(SerializedAmount(29_000_000)));
    assert_eq!(payment.script.len(), 22);
}

/// The place of the address is empty, and the options have two (BIP 321). The first one that can be paid is taken.
#[test]
fn passing_an_address_among_the_options_is_read() {
    let another = "bc1p5cyxnuxmeuwuvkwfem96lqzszd02n6xdcjrs20cac6yqjjwudpxqkedrcr";
    let read = |link: &str| read_payment(link).map(|payment| payment.address);
    assert_eq!(read(&format!("bitcoin:?bc={ADDRESS}&bc={another}")), Ok(ADDRESS.to_owned()));
    assert_eq!(read(&format!("bitcoin:?amount=1&BC={another}")), Ok(another.to_owned()));
    let not_paid_yet = "bc1zw508d6qejxtdg4y5r3zarvaryvaxxpcs";
    assert_eq!(read(&format!("bitcoin:?bc={not_paid_yet}&bc={ADDRESS}")), Ok(ADDRESS.to_owned()));
    // The one in its place comes first, as for whoever reads no option.
    assert_eq!(read(&format!("bitcoin:{ADDRESS}?bc={another}")), Ok(ADDRESS.to_owned()));
    let payment = read_payment(&format!("bitcoin:?bc={ADDRESS}&amount=0.29")).unwrap();
    assert_eq!(payment.amount, Some(SerializedAmount(29_000_000)));
}

/// With an address that is wrong and no other one, the customer hears about that address.
#[test]
fn breaking_a_wrong_address_among_the_options_has_its_words() {
    let letter = "A letter of this address is wrong or missing. Copy it again, whole.";
    assert_eq!(refusal("bitcoin:?bc=bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdd"), letter);
    let none = "This link has no Bitcoin address. Ask for one.";
    assert_eq!(refusal("bitcoin:?lno=lno1&label=bc"), none);
    let asked = format!("bitcoin:?bc={ADDRESS}&req-date=5");
    assert_eq!(refusal(&asked), "This link asks for something that we cannot do.");
}

#[test]
fn breaking_each_mistake_has_its_words() {
    let letter = "A letter of this address is wrong or missing. Copy it again, whole.";
    assert_eq!(refusal("bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdd"), letter);
    assert_eq!(refusal("1BvBMSEYstWetqTFn5Au4m4GFg7xJaNVN3"), letter);
    assert_eq!(refusal("mary@example.com"), "This is not a Bitcoin address.");
    assert_eq!(refusal(" "), "Type an address.");
    assert_eq!(
        refusal("tb1qw508d6qejxtdg4y5r3zarvary0c5xw7kxpjzsx"),
        "This address is for tests: real bitcoins sent there would be lost."
    );
    for link in ["bitcoin:", "BITCOIN:?LIGHTNING=LNBC1", "bitcoin:?amount=1"] {
        assert_eq!(refusal(link), "This link has no Bitcoin address. Ask for one.", "{link}");
    }
    let no_number = "The amount is wrong: not an amount: write digits and a point, such as 0.015.";
    let too_large = "The amount is wrong: an amount too large for a transaction.";
    for (options, words) in [
        ("amount=0,29", no_number),
        ("amount=.", no_number),
        ("amount=0", "The amount is wrong: a payment is above zero."),
        ("amount=-5", "The amount is wrong: a payment is above zero."),
        ("amount=21000001", too_large),
        ("amount=1&amount=2", "This link has two amounts."),
        ("amount=1&req-date=5", "This link asks for something that we cannot do."),
    ] {
        assert_eq!(refusal(&format!("bitcoin:{ADDRESS}?{options}")), words, "{options}");
    }
}

/// The first two are of versions that no rule reads yet (BIP 350), the last one is open to everybody by design.
#[test]
fn breaking_an_address_that_no_key_protects_is_refused() {
    for address in ["bc1zw508d6qejxtdg4y5r3zarvaryvaxxpcs", "bc1sw50qgdz25j", "bc1pfeessrawgf"] {
        assert_eq!(
            refusal(address),
            "Anybody could take what is paid to this address. Give another one.",
            "{address}"
        );
    }
}

#[test]
fn neutral_capitals_spaces_and_unknown_options_change_nothing() {
    let plain = read_payment(ADDRESS).unwrap();
    let capitals = format!(" BITCOIN:{}\n", ADDRESS.to_uppercase());
    assert_eq!(read_payment(&capitals).unwrap(), plain);
    assert_eq!(read_payment(&format!("bitcoin:{ADDRESS}?label=a?b&colour=red")).unwrap(), plain);
}

/// BIP 21 allows it, and many people write it.
#[test]
fn neutral_an_amount_may_start_or_end_with_its_point() {
    for (typed, satoshis) in
        [(".5", 50_000_000), ("5.", 500_000_000), ("21000000", 21 * 10_i64.pow(14))]
    {
        let payment = read_payment(&format!("bitcoin:{ADDRESS}?amount={typed}")).unwrap();
        assert_eq!(payment.amount, Some(SerializedAmount(satoshis)), "{typed}");
    }
}

/// A program wrote nine digits, and the last one is a zero: it is a whole number of satoshis. With another digit there, it is none.
#[test]
fn neutral_zeros_beyond_the_satoshi_change_no_amount() {
    let read = |amount: &str| read_payment(&format!("bitcoin:{ADDRESS}?amount={amount}"));
    for (typed, satoshis) in [
        ("6686552.165334790", 668_655_216_533_479),
        ("0.2900000000000", 29_000_000),
        ("1.", 100_000_000),
    ] {
        assert_eq!(read(typed).unwrap().amount, Some(SerializedAmount(satoshis)), "{typed}");
    }
    for typed in ["0.123456789", "0.1234567800001", "0.12345678é0"] {
        assert!(read(typed).unwrap_err().starts_with("The amount is wrong: "), "{typed}");
    }
}

#[test]
fn inverse_what_was_understood_typed_again_is_understood_the_same() {
    let payment = read_payment("bitcoin:1BvBMSEYstWetqTFn5Au4m4GFg7xJaNVN2?amount=20.3").unwrap();
    let amount = payment.amount.unwrap().to_decimal();
    let again = format!("bitcoin:{}?amount={amount}", payment.address);
    assert_eq!(read_payment(&again).unwrap(), payment);
}

/// BIP 173 gives this address and the script that pays it.
#[test]
fn derived_the_script_is_that_of_the_specification() {
    let payment = read_payment("BC1QW508D6QEJXTDG4Y5R3ZARVARY0C5XW7KV8F3T4").unwrap();
    assert_eq!(hex::encode(&payment.script), "0014751e76e8199196d454941c45d1b3a323f1433bd6");
}

/// A QR code in capitals takes less room. Its amount counts too, or the customer would pay what they like.
#[test]
fn neutral_a_link_all_in_capitals_keeps_its_amount() {
    let link = format!("bitcoin:{ADDRESS}?amount=0.29&label=shop");
    assert_eq!(read_payment(&link.to_uppercase()).unwrap(), read_payment(&link).unwrap());
    let refused = format!("bitcoin:{ADDRESS}?req-date=5").to_uppercase();
    assert_eq!(refusal(&refused), "This link asks for something that we cannot do.");
}
