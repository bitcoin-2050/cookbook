use super::*;
use demonstration::version;
use test_folder::{TestFolder, refusal};
use update::{Version, random_key};

#[path = "../shared/test_folder.rs"]
mod test_folder;

const CHANGED: &str = "this update was changed, or somebody else made it";

/// Version 2 of a program that has this content.
fn second(content: &[u8]) -> Version<&[u8]> {
    Version { number: 2, content }
}

/// The version that a user has, one before it.
fn first(content: &[u8]) -> Version<&[u8]> {
    Version { number: 1, content }
}

#[test]
fn passing_the_update_gives_the_new_version() {
    let (key, older, newer) = (random_key().unwrap(), version(0), version(20));
    let update = make(&older, &second(&newer), &key).unwrap();
    let applied = apply(&first(&older), &update, &key.public_key()).unwrap();
    assert!(applied.content == newer);
    assert_eq!(applied.number, 2);
}

#[test]
fn breaking_an_update_that_is_not_ours_is_refused() {
    let (ours, theirs) = (random_key().unwrap(), random_key().unwrap());
    let older = version(0);
    let refused = |update: &[u8]| refusal(apply(&first(&older), update, &ours.public_key()));
    let update = make(&older, &second(&version(20)), &ours).unwrap();
    // One bit of each part: the number, the two versions, the signature, what changed.
    for place in [0, 3, 4, 44, 74, 154, 5_804, 5_854, update.len() - 1] {
        let mut changed = update.clone();
        changed[place] ^= 1;
        assert_eq!(refused(&changed), CHANGED, "byte {place}");
    }
    let virus = make(&older, &second(b"a virus"), &theirs).unwrap();
    assert_eq!(refused(&virus), CHANGED);
    assert_eq!(refused(&update[..update.len() - 1]), CHANGED);
    assert_eq!(refused(b"short"), "this is not an update");
}

#[test]
fn breaking_another_version_is_refused() {
    let key = random_key().unwrap();
    let update = make(&version(0), &second(&version(20)), &key).unwrap();
    let expected = "this update is for another version than yours";
    for own_version in [version(5), version(20), Vec::new()] {
        assert_eq!(refusal(apply(&first(&own_version), &update, &key.public_key())), expected);
    }
}

/// Version 2 had a hole, and version 3 went back to what version 1 was. Whoever holds the site gives the update to version 2 once more: it is signed,
/// and it starts from the very content that the user has.
#[test]
fn breaking_an_old_update_does_not_bring_an_old_version_back() {
    let key = random_key().unwrap();
    let (good, faulty) = (version(0), version(20));
    let to_the_faulty_one = make(&good, &second(&faulty), &key).unwrap();
    let apply_as = |number| {
        let own = Version { number, content: good.as_slice() };
        apply(&own, &to_the_faulty_one, &key.public_key())
    };
    assert_eq!(apply_as(1).unwrap().number, 2);
    for number in [2, 3, 5] {
        let expected = format!("this update gives version 2, and you have version {number}");
        assert_eq!(refusal(apply_as(number)), expected);
    }
}

#[test]
fn breaking_a_number_that_is_not_one_is_told() {
    for wrong in ["", "-1", "1.4.2", "v2", "4294967296"] {
        let expected = format!("{wrong}: the number of a version is 1, 2, 3");
        assert_eq!(refusal(read_number(&wrong.into())), expected);
    }
    let none = Version { number: 0, content: b"newer".as_slice() };
    let error = refusal(make(b"older", &none, &random_key().unwrap()));
    assert_eq!(error, "the first number is 1");
}

/// A program with its pictures: from 128 MB on, `make` worked for minutes, then said that the version was too large.
#[test]
fn passing_a_version_of_more_than_128_megabytes_is_updated() {
    let key = random_key().unwrap();
    let older = version(0).repeat(170);
    let mut newer = older.clone();
    newer.splice(70_000_000..70_000_000, *b"a line that is new");
    assert!(newer.len() > 128 << 20);
    let update = make(&older, &second(&newer), &key).unwrap();
    assert!(update.len() < 20_000, "{}", update.len());
    assert!(apply(&first(&older), &update, &key.public_key()).unwrap().content == newer);
}

/// Known at once, and not after an hour of work.
#[test]
fn breaking_a_version_that_nobody_would_accept_is_not_made() {
    let too_long = vec![0; (1 << 30) + 1];
    let error = refusal(make(b"older", &second(&too_long), &random_key().unwrap()));
    assert_eq!(error, "a version of 1073741825 bytes, 1073741824 at most");
}

#[test]
fn neutral_a_version_without_a_change_takes_nearly_nothing() {
    let (key, older) = (random_key().unwrap(), version(0));
    let update = make(&older, &second(&older), &key).unwrap();
    assert!(update.len() < 6_100, "{}", update.len());
    assert!(apply(&first(&older), &update, &key.public_key()).unwrap().content == older);
}

/// What was in an older version comes back under a new number.
#[test]
fn inverse_one_goes_back_to_the_older_version_the_same_way() {
    let (key, older, newer) = (random_key().unwrap(), version(0), version(20));
    let back = make(&newer, &Version { number: 3, content: &older }, &key).unwrap();
    let applied = apply(&second(&newer), &back, &key.public_key()).unwrap();
    assert!(applied.number == 3 && applied.content == older);
}

#[test]
fn derived_an_update_follows_what_changed_and_not_the_size() {
    let (key, older, newer) = (random_key().unwrap(), version(0), version(20));
    let update = make(&older, &second(&newer), &key).unwrap();
    assert!(update.len() < newer.len() / 100, "{}", update.len());
}

/// One bit in the two bytes that say the shape of the key asks for hours of work: none of it is done.
#[test]
fn breaking_a_damaged_key_is_refused_at_once() {
    let folder = TestFolder::new("send-update-damaged-key");
    let (secret, public) = (folder.join("my.secret"), folder.join("my.public"));
    new_keys(&secret, &public).unwrap();
    let mut bytes = fs::read(&secret).unwrap();
    (bytes[64], bytes[65]) = (1, 30);
    fs::write(&secret, bytes).unwrap();
    let expected = format!("{}: this key is damaged", secret.display());
    assert_eq!(refusal(read_secret_key(&secret)), expected);
}

#[test]
fn derived_the_keys_come_back_from_their_files() {
    let folder = TestFolder::new("update-keys");
    let (secret, public) = (folder.join("shop.secret"), folder.join("shop.public"));
    new_keys(&secret, &public).unwrap();
    let update = make(b"older", &second(b"newer"), &read_secret_key(&secret).unwrap()).unwrap();
    let applied = apply(&first(b"older"), &update, &read_public_key(&public).unwrap()).unwrap();
    assert_eq!(applied.content, b"newer");

    let there = format!("{}: there is something of this name already", secret.display());
    assert_eq!(refusal(new_keys(&secret, &folder.join("other.public"))), there);
    assert_eq!(folder.names(), ["shop.public", "shop.secret"]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&secret).unwrap().permissions().mode() & 0o777, 0o600);
        // A copy that another account can read signs nothing: whoever has it sends any program to your users.
        fs::set_permissions(&secret, fs::Permissions::from_mode(0o644)).unwrap();
        let shown = secret.display();
        let expected = format!("{shown}: others can read this key: chmod 600 {shown}");
        assert_eq!(update::read_secret_key(&secret).err().unwrap().to_string(), expected);
    }
}

#[test]
fn derived_the_demonstration_shows_each_refusal() {
    let lines = demonstration::run().unwrap();
    let outcomes: Vec<&str> = lines[1..].iter().map(|line| line[34..].trim()).collect();
    let refused = format!("refused, {CHANGED}");
    let another = "refused, this update gives version 2, and you have version 2";
    assert_eq!(outcomes, ["the new version, whole", &refused, &refused, another]);
}
