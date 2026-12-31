use std::fs;
use std::path::PathBuf;

use keys::make_keys;

use super::*;

const NOT_THIS: &str = "this signature is not that of this message, in this context, by this key";

/// The safe, two computers that sign, a thief, and a product. Removed at the end.
struct Company(PathBuf);

impl Company {
    fn new(name: &str) -> Self {
        let name = format!("safe-key-{}-{name}", std::process::id());
        let company = Self(std::env::temp_dir().join(name));
        fs::create_dir_all(&company.0).unwrap();
        for name in ["main", "first", "second", "thief"] {
            let public = company.at(&format!("{name}.public"));
            make_keys(&company.at(name), &public).unwrap();
        }
        fs::write(company.at("release"), "what we made").unwrap();
        company.run(&["certify", "main", "1", "first.public", "certificate-1"]).unwrap();
        company.run(&["certify", "main", "2", "second.public", "certificate-2"]).unwrap();
        company
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Runs a command whose words are files of this folder, but for the first and the numbers.
    fn run(&self, words: &[&str]) -> Result<String, String> {
        let is_plain = |place: usize, word: &str| place == 0 || word.parse::<u32>().is_ok();
        let arguments: Vec<OsString> = (0..)
            .zip(words)
            .map(
                |(place, word)| {
                    if is_plain(place, word) { word.into() } else { self.at(word).into() }
                },
            )
            .collect();
        let folder = format!("{}{}", self.0.display(), std::path::MAIN_SEPARATOR);
        let alone = |text: String| text.replace(&folder, "");
        run(&arguments).map(alone).map_err(|error| alone(error.to_string()))
    }

    fn accept(&self, certificate: &str) -> Result<String, String> {
        self.run(&["accept", "main.public", certificate, "product"])
    }

    fn secret_key(&self, name: &str) -> bitcoin2050_shrincs::SecretKey {
        read_secret_key(&self.at(name), structure_of_keys().unwrap()).unwrap()
    }

    /// Whether the product takes the release with a signature made by this key.
    fn takes_the_release_of(&self, name: &str) -> Result<String, String> {
        let signature = self.at(&format!("release-{name}.sig"));
        fs::remove_file(&signature).ok();
        let key = self.secret_key(name);
        signing::sign(&key, &self.at("release"), &signature).unwrap();
        self.run(&["verify", "main.public", "product", "release", &format!("release-{name}.sig")])
    }
}

impl Drop for Company {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn passing_the_key_of_today_signs_until_another_one_is_named() {
    let company = Company::new("passing");
    assert_eq!(company.accept("certificate-1").unwrap(), "product: key 1 is trusted from now on");
    let good = company.takes_the_release_of("first");
    assert_eq!(good.unwrap(), "release: a good signature of key 1");
    company.accept("certificate-2").unwrap();
    let good = company.takes_the_release_of("second");
    assert_eq!(good.unwrap(), "release: a good signature of key 2");
}

/// The first computer is stolen, with its key.
#[test]
fn breaking_a_stolen_key_signs_nothing_once_another_one_is_named() {
    let company = Company::new("stolen");
    company.accept("certificate-1").unwrap();
    company.accept("certificate-2").unwrap();
    let refused = Err(format!("release: {NOT_THIS}"));
    assert_eq!(company.takes_the_release_of("first"), refused);
    // The thief sends the old certificate again.
    let older = Err("key 1 is not newer than key 2, trusted today".to_owned());
    assert_eq!(company.accept("certificate-1"), older);
    assert_eq!(company.takes_the_release_of("first"), refused);
}

#[test]
fn breaking_only_the_main_key_names_another_one() {
    let company = Company::new("only-main");
    company.accept("certificate-1").unwrap();
    // The thief of the first key names their own.
    company.run(&["certify", "first", "9", "thief.public", "false"]).unwrap();
    assert_eq!(company.accept("false"), Err(format!("false: {NOT_THIS}")));
    // They change the number of a true certificate, or write straight in the product.
    let mut changed = fs::read(company.at("certificate-1")).unwrap();
    changed[3] = 9;
    fs::write(company.at("changed"), &changed).unwrap();
    assert_eq!(company.accept("changed"), Err(format!("changed: {NOT_THIS}")));
    // One of the two files is not enough to lead the product astray: it still has the true certificate.
    fs::write(company.at("product/certificate"), &changed).unwrap();
    assert_eq!(company.takes_the_release_of("thief"), Err(format!("release: {NOT_THIS}")));
    assert!(company.takes_the_release_of("first").is_ok());
    fs::write(company.at("product/certificate.copy"), &changed).unwrap();
    let kept = Path::new("product").join("certificate");
    assert_eq!(
        company.takes_the_release_of("thief"),
        Err(format!("{}: {NOT_THIS}", kept.display()))
    );
    // A signature of the main key made for something else names nobody.
    let main_key = company.secret_key("main");
    signing::sign(&main_key, &company.at("thief.public"), &company.at("other")).unwrap();
    let other = fs::read(company.at("other")).unwrap();
    let content = [&9_u32.to_be_bytes()[..], &fs::read(company.at("thief.public")).unwrap()];
    fs::write(company.at("false"), [&content.concat()[..], &other].concat()).unwrap();
    assert_eq!(company.accept("false"), Err(format!("false: {NOT_THIS}")));
}

#[test]
fn breaking_what_is_no_certificate_is_told() {
    let company = Company::new("no-certificate");
    let refused = Err("release: this is not a whole certificate".to_owned());
    assert_eq!(company.accept("release"), refused);
    let nobody = Err("no key is trusted yet: accept a certificate".to_owned());
    assert_eq!(company.takes_the_release_of("first"), nobody);
    let not_a_key = company.run(&["certify", "main", "3", "release", "third"]);
    assert_eq!(not_a_key, Err("release: this is not a public key: one has 48 bytes".to_owned()));
    assert_eq!(company.run(&["certify", "main"]), Err(USAGE.to_owned()));
}

/// A finger that slips: after the last number, no other key can ever take the place of a stolen one.
#[test]
fn breaking_a_number_that_leaves_none_after_it_is_not_certified() {
    let company = Company::new("too-far");
    for number in ["1001", "4294967295"] {
        let refused = company.run(&["certify", "main", number, "second.public", "far"]);
        let words = "is too far: after such a slip, no other key could follow. Take 1000 at most";
        assert_eq!(refused, Err(format!("key {number} {words}")));
        assert!(!company.at("far").exists());
    }
    company.run(&["certify", "main", "1000", "second.public", "last"]).unwrap();
    assert_eq!(company.accept("last").unwrap(), "product: key 1000 is trusted from now on");
}

#[cfg(unix)]
#[test]
fn breaking_a_lock_that_is_a_link_is_refused_and_touches_no_file() {
    let company = Company::new("lock");
    fs::create_dir(company.at("product")).unwrap();
    let refused = Err("product/lock: a link is in the place of this file".to_owned());
    for target in ["release", "not-there"] {
        std::os::unix::fs::symlink(company.at(target), company.at("product/lock")).unwrap();
        assert_eq!(company.accept("certificate-1"), refused);
        fs::remove_file(company.at("product/lock")).unwrap();
    }
    assert_eq!(fs::read(company.at("release")).unwrap(), b"what we made");
    assert!(!company.at("not-there").exists());
}

#[test]
fn neutral_a_certificate_refused_changes_nothing() {
    let company = Company::new("neutral");
    company.accept("certificate-2").unwrap();
    let before = fs::read(company.at("product/certificate")).unwrap();
    company.accept("certificate-1").unwrap_err();
    assert!(fs::read(company.at("product/certificate")).unwrap() == before);
}

/// The certificate comes with each release, as the page says: the second one is not refused for it.
#[test]
fn passing_the_certificate_of_today_may_come_with_each_release() {
    let company = Company::new("each-release");
    for _ in 0..3 {
        let trusted = company.accept("certificate-1").unwrap();
        assert_eq!(trusted, "product: key 1 is trusted from now on");
        let good = company.takes_the_release_of("first");
        assert_eq!(good.unwrap(), "release: a good signature of key 1");
        fs::remove_file(company.at("release-first.sig")).unwrap();
    }
    // Another key under the number of today is refused: which one is newer?
    company.run(&["certify", "main", "1", "second.public", "same-number"]).unwrap();
    let refused = Err("key 1 is not newer than key 1, trusted today".to_owned());
    assert_eq!(company.accept("same-number"), refused);
}

#[test]
fn inverse_the_certificate_gives_back_the_key_that_was_certified() {
    let company = Company::new("inverse");
    company.accept("certificate-1").unwrap();
    let main_public_key = read_public_key(&company.at("main.public")).unwrap();
    let folder = company.at("product");
    let product = Product { main_public_key: &main_public_key, folder: &folder };
    let trusted = product.trusted().unwrap().unwrap();
    let first = fs::read(company.at("first.public")).unwrap();
    assert_eq!((trusted.number, trusted.public_key), (1, first));
}

#[test]
fn derived_a_certificate_is_the_number_the_key_and_one_signature() {
    let company = Company::new("derived");
    let size = fs::metadata(company.at("certificate-1")).unwrap().len();
    assert_eq!(size, 4 + 48 + 5_777);
}

/// The disk of an alarm loses a bit, after twenty years: it trusted no key any more, and nobody could change it from afar.
#[test]
fn neutral_a_certificate_that_the_disk_damaged_is_read_from_its_copy() {
    let company = Company::new("one-bit");
    company.accept("certificate-1").unwrap();
    company.accept("certificate-2").unwrap();
    let kept = company.at("product/certificate");
    let whole = fs::read(&kept).unwrap();
    for place in [0, 3, 4, 51, 52, 3_000, whole.len() - 1] {
        let mut changed = whole.clone();
        changed[place] ^= 1;
        fs::write(&kept, changed).unwrap();
        let good = company.takes_the_release_of("second");
        assert_eq!(good.unwrap(), "release: a good signature of key 2", "byte {place}");
        // The copy is as new as the other one: the stolen key does not come back with it.
        assert_eq!(company.takes_the_release_of("first"), Err(format!("release: {NOT_THIS}")));
    }
    // The certificate comes with each release, and mends this file.
    company.accept("certificate-2").unwrap();
    assert!(fs::read(&kept).unwrap() == whole);
}

/// The power goes between the two files. The copy was the older one, and the day when the first file is damaged, the stolen key came back with it.
#[test]
fn breaking_a_cut_between_the_two_files_leaves_no_older_copy() {
    let company = Company::new("between");
    company.accept("certificate-1").unwrap();
    // Nothing can be written in the place of the certificate: the program stops there.
    fs::create_dir(company.at("product/certificate.being-written")).unwrap();
    company.accept("certificate-2").unwrap_err();
    let is = |name: &str, certificate: &str| {
        fs::read(company.at("product").join(name)).unwrap()
            == fs::read(company.at(certificate)).unwrap()
    };
    assert!(is("certificate", "certificate-1"));
    assert!(is("certificate.copy", "certificate-2"));
}
