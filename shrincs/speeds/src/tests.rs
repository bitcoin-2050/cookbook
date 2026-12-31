use super::*;

/// The sizes that the page shows: a public key, and a signature.
const SIZES: [(&str, usize, usize); 5] = [
    ("short-shrincs", 48, 548),
    ("shrincs", 48, 5_777),
    ("slh-dsa-128s", 32, 7_856),
    ("ml-dsa-44", 1_312, 2_420),
    ("ed25519", 32, 64),
];

fn refusal(words: &[&str]) -> String {
    run(words).unwrap_err().to_string()
}

#[test]
fn passing_each_scheme_checks_what_it_signed() {
    for (_, scheme) in SCHEMES {
        scheme.sign(2).unwrap().check(3).unwrap();
    }
}

/// In the words of each crate, for another signature, then for another key.
const REFUSALS: [[&str; 2]; 5] = [
    [
        "SHRINCS signature refused: it does not lead to the stateful root of the key",
        "SHRINCS signature refused: the grinding counter 21 does not give the constant sum",
    ],
    ["SHRINCS signature refused: it does not lead to the stateless root of the key"; 2],
    ["signature error"; 2],
    ["signature error"; 2],
    ["a bad signature"; 2],
];

#[test]
fn breaking_a_signature_or_a_key_that_was_changed_is_refused() {
    for ((name, scheme), [other_signature, other_key]) in SCHEMES.into_iter().zip(REFUSALS) {
        let Signed { public_key, signature, .. } = scheme.sign(1).unwrap();
        let changed = |bytes: &[u8], place: usize| {
            let mut bytes = bytes.to_vec();
            bytes[place] ^= 1;
            bytes
        };
        let refusal = |public_key, signature| {
            Signed { scheme, public_key, signature }.check(1).unwrap_err().to_string()
        };
        let middle = signature.len() / 2;
        let refused = refusal(public_key.clone(), changed(&signature, middle));
        assert_eq!(refused, other_signature, "{name}");
        assert_eq!(refusal(changed(&public_key, 5), signature), other_key, "{name}");
    }
}

#[test]
fn breaking_a_word_that_is_none_of_these_is_told() {
    assert_eq!(refusal(&["check"]), USAGE);
    assert_eq!(refusal(&["sign", "rsa", "1"]), format!("rsa: no scheme of this name. {USAGE}"));
    assert_eq!(refusal(&["sign", "ed25519", "few"]), "invalid digit found in string");
    let nothing = Signed::from_text("").unwrap_err().to_string();
    assert_eq!(nothing, "this is not a file that `make` wrote");
}

/// The rivals and this crate are given the same bytes to sign, whatever their number.
#[test]
fn neutral_the_first_signature_does_not_depend_on_how_many_follow() {
    for (name, scheme) in SCHEMES {
        assert_eq!(scheme.sign(1).unwrap(), scheme.sign(3).unwrap(), "{name}");
    }
}

#[test]
fn inverse_what_is_written_in_a_file_is_read_back() {
    let signed = Scheme::Ed25519.sign(1).unwrap();
    assert_eq!(Signed::from_text(&signed.to_text("ed25519")).unwrap(), signed);
}

#[test]
fn derived_the_sizes_are_those_of_the_page() {
    let page = include_str!("../../README.md");
    for ((name, public_key, signature), (_, scheme)) in SIZES.into_iter().zip(SCHEMES) {
        let signed = scheme.sign(1).unwrap();
        assert_eq!((signed.public_key.len(), signed.signature.len()), (public_key, signature));
        let with_a_comma = |count: usize| match (count / 1_000, count % 1_000) {
            (0, small) => small.to_string(),
            (thousands, rest) => format!("{thousands},{rest:03}"),
        };
        let cells = format!("| {} | {} |", with_a_comma(public_key), with_a_comma(signature));
        assert!(page.contains(&cells), "{name}: {cells}");
    }
}
