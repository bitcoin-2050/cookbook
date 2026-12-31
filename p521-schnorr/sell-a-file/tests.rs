use std::fs;
use std::io::Write as _;
use std::path::PathBuf;

use bitcoin2050_p521_schnorr::{PUBLIC_KEY_BYTES, SECRET_KEY_BYTES, SIGNATURE_BYTES};
use bitcoin2050_primitives::{Sha256, hex};
use keys::{make_keys, random_key, write_secret_key};
use signing::sign;

use super::*;

const PRICE: &str = "pay 5.00 to Ana";

/// A folder with a photo and a buyer, removed at the end.
struct Market(PathBuf);

impl Market {
    /// The seller has made an offer.
    fn new(name: &str) -> Self {
        Self::selling(name, b"the only photo of the sea at noon")
    }

    fn selling(name: &str, content: &[u8]) -> Self {
        let name = format!("sell-a-file-{}-{name}", std::process::id());
        let market = Self(std::env::temp_dir().join(name));
        fs::create_dir_all(&market.0).unwrap();
        make_keys(&market.at("ana"), &market.at("ana.pub")).unwrap();
        make_keys(&market.at("buyer"), &market.at("buyer.pub")).unwrap();
        fs::write(market.at("photo"), content).unwrap();
        market.run(&["offer", "ana", "photo", PRICE, "shop"]).unwrap();
        market
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Runs a command. Its words are files of this folder, but for the first one and for the order.
    fn run(&self, words: &[&str]) -> Result<String, String> {
        let is_text = |place: usize, word: &str| place == 0 || word.starts_with("pay ");
        let arguments: Vec<OsString> = (0..)
            .zip(words)
            .map(
                |(place, word)| {
                    if is_text(place, word) { word.into() } else { self.at(word).into() }
                },
            )
            .collect();
        let folder = format!("{}{}", self.0.display(), std::path::MAIN_SEPARATOR);
        let alone = |text: String| text.replace(&folder, "").replace('\\', "/");
        run(&arguments).map(alone).map_err(|error| alone(error.to_string()))
    }

    fn promise(&self) -> Result<String, String> {
        self.run(&["promise", "buyer", "ana.pub", "shop/offer", PRICE, "promise"])
    }

    fn cash(&self) -> Result<String, String> {
        self.run(&["cash", "buyer.pub", "shop", "promise", "paid"])
    }

    fn open(&self) -> Result<Vec<u8>, String> {
        self.run(&["open", "shop/offer", "promise", "paid", "opened"])?;
        Ok(fs::read(self.at("opened")).unwrap())
    }

    fn change(&self, name: &str, change: impl Fn(&mut Vec<u8>)) {
        let mut bytes = fs::read(self.at(name)).unwrap();
        change(&mut bytes);
        fs::write(self.at(name), bytes).unwrap();
    }
}

impl Drop for Market {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn passing_the_seller_is_paid_and_the_buyer_opens_the_file() {
    // Nothing, a little, one whole piece, and more than two.
    for size in [0, 33, 1 << 20, (2 << 20) + 5] {
        let content: Vec<u8> = (0..=250).cycle().take(size).collect();
        let market = Market::selling(&format!("passing-{size}"), &content);
        assert!(market.run(&["read", "ana.pub", "shop/offer"]).unwrap().starts_with(PRICE));
        market.promise().unwrap();
        market.cash().unwrap();
        assert!(market.open().unwrap() == content, "{size}");
    }
}

/// The bank knows nothing of the sale: it sees an ordinary signature of the buyer.
#[test]
fn passing_the_signed_order_is_an_ordinary_signature() {
    let market = Market::new("bank");
    let told = market.promise().unwrap();
    let expected =
        "promise: for the seller alone, who may cash it from now on. Keep it: it opens the file";
    assert_eq!(told, expected);
    market.cash().unwrap();
    let order = market.run(&["read", "ana.pub", "shop/offer"]).unwrap();
    let checked = market.run(&["check", "buyer.pub", "shop/offer", "paid"]);
    assert_eq!(checked.unwrap(), format!("the buyer signed: {order}"));
    let buyer = read_public_key(&market.at("buyer.pub")).unwrap();
    check(&buyer, &text_to_sign(&order), &market.at("paid")).unwrap();
}

/// Ana lost the line, or her computer stopped, after each of the steps: whoever does a step again has the same thing, and nobody pays twice.
#[test]
fn neutral_a_step_done_twice_changes_nothing() {
    let market = Market::new("twice");
    market.promise().unwrap();
    let again = market.promise().unwrap_err();
    assert_eq!(again, "promise: there is a file of this name already: take another name");
    market.cash().unwrap();
    let paid = fs::read(market.at("paid")).unwrap();
    fs::remove_file(market.at("paid")).unwrap();
    market.cash().unwrap();
    assert_eq!(fs::read(market.at("paid")).unwrap(), paid);
    let opened = market.open().unwrap();
    fs::remove_file(market.at("opened")).unwrap();
    assert_eq!(market.open().unwrap(), opened);
}

#[test]
fn breaking_an_offer_that_makes_no_sense_is_told_with_its_file() {
    let market = Market::new("no-sense");
    let order = fs::read(market.at("shop/offer/order")).unwrap();
    fs::write(market.at("shop/offer/order"), b"\xff\xfe").unwrap();
    assert_eq!(market.promise(), Err("shop/offer/order: this is not an order".to_owned()));
    fs::write(market.at("shop/offer/order"), order).unwrap();
    market.change("shop/offer/lock", |bytes| bytes[0] = 7);
    let refusal = market.promise().unwrap_err();
    assert!(refusal.starts_with("shop/offer/lock: "), "{refusal}");
}

#[test]
fn breaking_an_offer_that_was_changed_gets_no_promise() {
    let market = Market::new("changed-offer");
    market.change("shop/offer/file.encrypted", |bytes| bytes[3] ^= 1);
    assert_eq!(market.promise(), Err("this order is for another file".to_owned()));
    let no_proof = Err("the seller does not show that they can open this file".to_owned());
    market.change("shop/offer/order", |bytes| bytes[4] = b'9');
    assert_eq!(market.promise(), no_proof);
    assert!(!market.at("promise").exists());
}

/// Somebody on the way made an offer with the same words, for a file of theirs: the buyer paid Ana, and got what the stranger sent.
#[test]
fn breaking_an_offer_of_a_stranger_with_the_same_words_gets_no_promise() {
    let market = Market::new("stranger");
    make_keys(&market.at("eve"), &market.at("eve.pub")).unwrap();
    fs::write(market.at("junk"), b"nothing of what Ana sells").unwrap();
    market.run(&["offer", "eve", "junk", PRICE, "their-shop"]).unwrap();
    let not_hers = Err(
        "this offer is not signed by this seller: somebody may have put another one in its place"
            .to_owned(),
    );
    let promise = |offer| market.run(&["promise", "buyer", "ana.pub", offer, PRICE, "promise"]);
    assert_eq!(market.run(&["read", "ana.pub", "their-shop/offer"]), not_hers);
    assert_eq!(promise("their-shop/offer"), not_hers);
    // With the signature of Ana, that was made for another offer.
    fs::copy(market.at("shop/offer/signature"), market.at("their-shop/offer/signature")).unwrap();
    assert_eq!(promise("their-shop/offer"), not_hers);
    // Or with her file and her order, under a lock of theirs: they would cash the promise, and she would open nothing.
    fs::copy(market.at("shop/offer/file.encrypted"), market.at("their-shop/offer/file.encrypted"))
        .unwrap();
    let order = fs::read_to_string(market.at("shop/offer/order")).unwrap();
    let secret = read_secret_key(&market.at("their-shop/lock.secret")).unwrap();
    let proof = sign(&secret, format!("I can open this file v2\n{order}").as_bytes()).unwrap();
    fs::write(market.at("their-shop/offer/order"), order).unwrap();
    market.change("their-shop/offer/lock", |bytes| {
        bytes[PUBLIC_KEY_BYTES..].copy_from_slice(&proof);
    });
    assert_eq!(promise("their-shop/offer"), not_hers);
    // Or without a signature at all.
    fs::remove_file(market.at("their-shop/offer/signature")).unwrap();
    assert_eq!(promise("their-shop/offer"), not_hers);
    assert!(!market.at("promise").exists());
}

/// Every file below a folder, with what it holds.
fn files_below(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files_below(&path));
        } else {
            let content = fs::read(&path).unwrap();
            found.push((path, content));
        }
    }
    found
}

/// With their rights: a secret that others may read is refused.
fn copy_all(from: &Path, to: &Path) {
    for (path, _) in files_below(from) {
        let copy = to.join(path.strip_prefix(from).unwrap());
        fs::create_dir_all(copy.parent().unwrap()).unwrap();
        fs::copy(path, copy).unwrap();
    }
}

/// A buyer who received the whole folder of the seller did the step of the seller alone, and opened the file for nothing.
#[test]
fn breaking_what_is_sent_to_the_buyer_opens_nothing_before_they_pay() {
    let market = Market::new("sent-too-much");
    let seller = read_secret_key(&market.at("ana")).unwrap();
    let stall = market.at("stall");
    let to_send = make_offer(&seller, &market.at("photo"), PRICE, &stall).unwrap();

    let mut secret = [0; SECRET_KEY_BYTES];
    read_secret_key(&stall.join("lock.secret")).unwrap().write_to(&mut secret).unwrap();
    for (path, content) in files_below(&to_send) {
        for form in [&secret[..], hex::encode(&secret).as_bytes()] {
            let is_there = content.windows(form.len()).any(|part| part == form);
            assert!(!is_there, "{} has the secret", path.display());
        }
    }

    // The buyer promises, then does the step of the seller with what they received.
    copy_all(&to_send, &market.at("thief/offer"));
    market.run(&["promise", "buyer", "ana.pub", "thief/offer", PRICE, "promise"]).unwrap();
    let refusal = market.run(&["cash", "buyer.pub", "thief", "promise", "paid"]).unwrap_err();
    assert!(refusal.starts_with("thief/lock.secret: "), "{refusal}");
    assert!(!market.at("paid").exists());

    // The rest of the folder is all that they lacked.
    copy_all(&stall, &market.at("whole"));
    market.run(&["cash", "buyer.pub", "whole", "promise", "paid"]).unwrap();
}

/// `sell-a-file offer . …` accused `file.encrypted`, that nobody had seen and that was gone.
#[test]
fn breaking_the_file_that_cannot_be_read_is_the_one_that_is_told() {
    let market = Market::new("not-read");
    fs::create_dir(market.at("album")).unwrap();
    let refusal = market.run(&["offer", "ana", "album", PRICE, "new-shop"]).unwrap_err();
    assert!(refusal.starts_with("album: "), "{refusal}");
    assert!(!market.at("new-shop").exists());
}

/// Ana asks for more than she said.
#[test]
fn breaking_the_buyer_promises_what_they_typed_and_nothing_else() {
    let market = Market::new("another-price");
    let agreed =
        market.run(&["promise", "buyer", "ana.pub", "shop/offer", "pay 5.00 to Bob", "promise"]);
    let refusal = agreed.unwrap_err();
    assert!(
        refusal.starts_with("the seller asks for something else: pay 5.00 to Ana, "),
        "{refusal}"
    );
    assert!(!market.at("promise").exists());
}

/// A lock whose secret the seller does not have would take the money and open nothing.
#[test]
fn breaking_a_lock_without_its_secret_gets_no_promise() {
    let market = Market::new("other-lock");
    let another = random_key().unwrap().public_key().to_bytes();
    market.change("shop/offer/lock", |bytes| bytes[..PUBLIC_KEY_BYTES].copy_from_slice(&another));
    let refused = "the seller does not show that they can open this file".to_owned();
    assert_eq!(market.promise(), Err(refused));
}

#[test]
fn breaking_a_promise_for_something_else_is_not_cashed() {
    let market = Market::new("other-promise");
    let lock = fs::read(market.at("shop/offer/lock")).unwrap();
    let lock = bitcoin2050_p521_schnorr::PublicKey::from_bytes(&lock[..PUBLIC_KEY_BYTES]).unwrap();
    let buyer = read_secret_key(&market.at("buyer")).unwrap();
    let promised = buyer.presign(&text_to_sign("pay 0.05 to Ana"), &lock, &[7; 32]).unwrap();
    let bytes = [&buyer.public_key().to_bytes()[..], &promised.to_bytes()].concat();
    let write = |file: &mut fs::File| file.write_all(hex::encode(&bytes).as_bytes());
    files::write_new(&market.at("promise"), files::Readers::OwnerOnly, write).unwrap();
    assert_eq!(market.cash(), Err("promise: the pre-signature does not match".to_owned()));
    assert!(!market.at("paid").exists());
    fs::write(market.at("promise"), "80ab").unwrap();
    assert_eq!(market.cash(), Err("promise: this is not a promise".to_owned()));
}

/// The buyer types the name of the signed order twice.
#[test]
fn breaking_the_signed_order_in_the_place_of_the_promise_is_told_as_such() {
    let market = Market::new("order-for-promise");
    market.promise().unwrap();
    market.cash().unwrap();
    let refusal = market.run(&["open", "shop/offer", "paid", "paid", "opened"]).unwrap_err();
    assert_eq!(refusal, "paid: this is not a promise");
}

/// It came by mail, and the program that saved it let all the accounts of the computer read it.
#[cfg(unix)]
#[test]
fn breaking_a_promise_that_others_can_read_is_refused() {
    use std::os::unix::fs::PermissionsExt;

    let market = Market::selling("open-promise", b"a photograph");
    market.promise().unwrap();
    let let_read = |mode| {
        fs::set_permissions(market.at("promise"), fs::Permissions::from_mode(mode)).unwrap();
    };
    let advice = "promise: others can read this promise: chmod 600 promise";
    let_read(0o644);
    assert_eq!(market.cash(), Err(advice.to_owned()));
    let_read(0o600);
    market.cash().unwrap();
    let_read(0o644);
    assert_eq!(market.open(), Err(advice.to_owned()));
    let_read(0o600);
    assert_eq!(market.open().unwrap(), b"a photograph");
}

/// Anybody has the offer, and draws a key: the seller who cashed their promise had a signature that no bank pays, and they had the photo.
#[test]
fn breaking_a_promise_of_somebody_else_is_not_cashed() {
    let market = Market::new("thief");
    make_keys(&market.at("thief"), &market.at("thief.pub")).unwrap();
    market.run(&["promise", "thief", "ana.pub", "shop/offer", PRICE, "promise"]).unwrap();
    let not_theirs = "promise: this promise is not that of this buyer: nobody pays for it, and to cash it would give the file away";
    assert_eq!(market.cash(), Err(not_theirs.to_owned()));
    // With the name of the buyer in front of what they signed themselves.
    let digits = fs::read_to_string(market.at("promise")).unwrap();
    let buyer = fs::read_to_string(market.at("buyer.pub")).unwrap();
    let start = 2 * PUBLIC_KEY_BYTES;
    fs::write(market.at("promise"), format!("{}{}", buyer.trim(), &digits[start..])).unwrap();
    assert_eq!(market.cash(), Err("promise: the pre-signature does not match".to_owned()));
    assert!(!market.at("paid").exists());
}

/// The seller writes an order that shows 100 euros and says 5 €, or 5 and says more: neither of them signs it.
#[test]
fn breaking_an_order_that_does_not_read_as_it_shows_is_refused() {
    let market = Market::new("hidden");
    let refusal = |shown: &str| {
        format!(
            "this text has characters that nobody sees, or that turn the others around: {shown}. Write it again without them"
        )
    };
    let price = "pay 5 \u{20ac}\u{202e}001 to Ana";
    let made = market.run(&["offer", "ana", "photo", price, "their-shop"]);
    assert_eq!(made, Err(refusal("pay 5 \u{20ac}<U+202E>001 to Ana")));
    assert!(!market.at("their-shop").exists());

    // Another program made this offer, and signed it as it should.
    let secret = read_secret_key(&market.at("shop/lock.secret")).unwrap();
    let order = fs::read_to_string(market.at("shop/offer/order")).unwrap();
    let order = order.replace("5.00", "5\u{200b}.00");
    let proof = sign(&secret, format!("I can open this file v2\n{order}").as_bytes()).unwrap();
    fs::write(market.at("shop/offer/order"), &order).unwrap();
    market.change("shop/offer/lock", |bytes| bytes[PUBLIC_KEY_BYTES..].copy_from_slice(&proof));
    let refused = market.run(&["read", "ana.pub", "shop/offer"]).unwrap_err();
    assert_eq!(refused, refusal(&order.replace('\u{200b}', "<U+200B>")));
}

/// The secret is the right one, and the file was never encrypted with it.
#[test]
fn breaking_a_seller_who_cheats_on_the_file_is_told() {
    let market = Market::new("cheat");
    let secret = read_secret_key(&market.at("shop/lock.secret")).unwrap();
    let junk = vec![0; 60];
    let order = format!("{PRICE}, for the encrypted file {}", hex::encode(&Sha256::digest(&junk)));
    let proof = sign(&secret, format!("I can open this file v2\n{order}").as_bytes()).unwrap();
    fs::write(market.at("shop/offer/file.encrypted"), junk).unwrap();
    fs::write(market.at("shop/offer/order"), &order).unwrap();
    market.change("shop/offer/lock", |bytes| bytes[PUBLIC_KEY_BYTES..].copy_from_slice(&proof));
    let lock = fs::read(market.at("shop/offer/lock")).unwrap();
    let ana = read_secret_key(&market.at("ana")).unwrap();
    let signature = sign(&ana, &sale::signed_by_the_seller(&lock, &order)).unwrap();
    fs::write(market.at("shop/offer/signature"), hex::encode(&signature)).unwrap();
    market.promise().unwrap();
    market.cash().unwrap();
    let cheated = "opened: the seller cheated: their secret does not open the file".to_owned();
    assert_eq!(market.open(), Err(cheated));
    assert!(!market.at("opened").exists());
}

#[test]
fn breaking_what_is_not_a_signed_order_opens_nothing() {
    let market = Market::new("not-signed");
    market.promise().unwrap();
    for (bytes, expected) in [
        (&b"\xff\xfe"[..], "paid: this is no signature: a line of 262 digits"),
        (&b"0g"[..], "paid: this is no signature: a line of 262 digits"),
        (&b""[..], "a signature has 131 bytes, not 0"),
    ] {
        fs::write(market.at("paid"), bytes).unwrap();
        assert_eq!(market.open(), Err(expected.to_owned()));
    }
    assert!(!market.at("opened").exists());
}

/// A file cut between two pieces, or whose pieces were exchanged, does not open.
#[test]
fn breaking_pieces_that_were_moved_or_cut_off_do_not_open() {
    use chacha20poly1305::{ChaCha20Poly1305, Key, KeyInit};
    let cipher = ChaCha20Poly1305::new(&Key::from([7; 32]));
    let content = vec![5; (2 << 20) + 9];
    let mut encrypted = Vec::new();
    pieces::encrypt(&cipher, &mut content.as_slice(), &mut encrypted).unwrap();
    let piece = (1 << 20) + 16;
    let exchanged =
        [&encrypted[piece..2 * piece], &encrypted[..piece], &encrypted[2 * piece..]].concat();
    for damaged in [&encrypted[..2 * piece], &encrypted[..piece], &encrypted[..40], &exchanged, b""]
    {
        let mut opened = Vec::new();
        let error = pieces::decrypt(&cipher, &mut &*damaged, &mut opened).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    }
    let mut opened = Vec::new();
    pieces::decrypt(&cipher, &mut encrypted.as_slice(), &mut opened).unwrap();
    assert!(opened == content);
}

/// Before the order is cashed, the promise opens nothing and pays nothing.
#[test]
fn neutral_a_promise_alone_is_worth_nothing() {
    let market = Market::new("neutral");
    market.promise().unwrap();
    let promise = fs::read_to_string(market.at("promise")).unwrap();
    let bytes = hex::decode(&promise.trim()[2 * PUBLIC_KEY_BYTES..]).unwrap();
    // The number of the promise, read as that of a signature.
    let mut false_signature = [0; SIGNATURE_BYTES];
    false_signature[..PUBLIC_KEY_BYTES].copy_from_slice(&bytes[..PUBLIC_KEY_BYTES]);
    false_signature[0] |= bytes[PUBLIC_KEY_BYTES] << 1;
    false_signature[PUBLIC_KEY_BYTES..].copy_from_slice(&bytes[PUBLIC_KEY_BYTES + 1..]);
    fs::write(market.at("paid"), hex::encode(&false_signature)).unwrap();
    let not_signed = "paid: this is not a signature of this message by this key".to_owned();
    assert_eq!(market.run(&["check", "buyer.pub", "shop/offer", "paid"]), Err(not_signed));
    let refused = "the signature does not hold the secret of the adaptor point".to_owned();
    assert_eq!(market.open(), Err(refused));
}

#[test]
fn neutral_an_offer_that_cannot_be_made_leaves_nothing() {
    let market = Market::new("no-offer");
    let nowhere = market.run(&["offer", "ana", "nowhere", PRICE, "new-shop"]).unwrap_err();
    assert!(nowhere.starts_with("nowhere: "), "{nowhere}");
    assert!(!market.at("new-shop").exists());
    // The signature of the buyer does not say where a line ends, nor how wide a column is.
    for order in ["pay 5.00\nto Bob", "pay 5\u{2028}1 to Bob", "pay 5   1 to Bob"] {
        let refused = "the order is one line, `pay 5.00 to Ana` for example".to_owned();
        assert_eq!(market.run(&["offer", "ana", "photo", order, "new-shop"]), Err(refused));
    }
    let long =
        market.run(&["offer", "ana", "photo", &format!("pay {}", "a".repeat(997)), "new-shop"]);
    assert_eq!(long, Err("the order has 1000 bytes at most".to_owned()));
    let longest =
        market.run(&["offer", "ana", "photo", &format!("pay {}", "a".repeat(996)), "long-shop"]);
    assert!(longest.is_ok(), "{longest:?}");
    let taken = "shop: there is a file of this name already: take another name".to_owned();
    assert_eq!(market.run(&["offer", "ana", "photo", PRICE, "shop"]), Err(taken));
    assert_eq!(market.run(&["offer"]), Err(USAGE.to_owned()));
}

#[test]
fn inverse_what_the_buyer_learns_is_the_secret_of_the_seller() {
    use bitcoin2050_p521_schnorr::adaptor::PreSignature;
    let market = Market::new("inverse");
    market.promise().unwrap();
    market.cash().unwrap();
    let read_hex = |name: &str| {
        let line = fs::read_to_string(market.at(name)).unwrap();
        let digits = line.split_whitespace().find(|word| *word != "secret"); // then a check, for a secret
        hex::decode(digits.unwrap()).unwrap()
    };
    let promised = PreSignature::from_bytes(&read_hex("promise")[PUBLIC_KEY_BYTES..]).unwrap();
    let kept = read_secret_key(&market.at("shop/lock.secret")).unwrap();
    let learned = promised.extract(kept.public_key(), &read_hex("paid")).unwrap();
    write_secret_key(&market.at("learned"), &learned).unwrap();
    assert_eq!(read_hex("learned"), read_hex("shop/lock.secret"));
}

#[test]
fn derived_two_sales_of_one_file_share_nothing() {
    let market = Market::new("two-sales");
    market.run(&["offer", "ana", "photo", PRICE, "other-shop"]).unwrap();
    for name in ["lock.secret", "offer/lock", "offer/file.encrypted", "offer/order"] {
        let first = fs::read(market.at("shop").join(name)).unwrap();
        assert_ne!(first, fs::read(market.at("other-shop").join(name)).unwrap(), "{name}");
    }
}

/// Whoever has the promise, the offer and the signed order opens the file as the buyer does.
#[cfg(unix)]
#[test]
fn derived_nobody_else_reads_the_secret_of_the_lock_nor_the_promise() {
    use std::os::unix::fs::PermissionsExt;
    let market = Market::new("private");
    market.promise().unwrap();
    for name in ["shop/lock.secret", "promise"] {
        let mode = fs::metadata(market.at(name)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{name}");
    }
}
