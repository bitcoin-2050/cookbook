use std::fs;
use std::io::{self, Read};
use std::thread;

use bitcoin2050_primitives::{Sha256, hex};

use super::*;
use key::COPY_FILE;
use test_folder::{TestFolder, refusal};

#[path = "../../zstd/shared/test_folder.rs"]
mod test_folder;

fn long_file() -> Vec<u8> {
    (0..40_000_u32).flat_map(u32::to_le_bytes).collect()
}

fn taken(uploads: &Uploads, name: &str) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    uploads.take(name, &mut bytes)?;
    Ok(bytes)
}

#[test]
fn passing_a_file_comes_back_after_the_program_started_again() {
    let folder = TestFolder::new("uploads-passing");
    let name = Uploads::open(&folder).unwrap().add(&long_file()[..]).unwrap();
    assert!(taken(&Uploads::open(&folder).unwrap(), &name).unwrap() == long_file());
}

/// The database of the customer writes its SHA-256 in capitals.
#[test]
fn neutral_a_name_in_capitals_is_the_same_name() {
    let folder = TestFolder::new("uploads-capitals");
    let uploads = Uploads::open(&folder).unwrap();
    let name = uploads.add(&b"a photo"[..]).unwrap();
    assert_eq!(taken(&uploads, &name.to_uppercase()).unwrap(), b"a photo");
}

#[test]
fn breaking_a_lost_key_is_never_replaced() {
    let folder = TestFolder::new("uploads-key");
    Uploads::open(&folder).unwrap().add(&b"a photo"[..]).unwrap();
    let key = folder.join(KEY_FILE);
    fs::remove_file(&key).unwrap();
    let copy = folder.join(COPY_FILE);
    let expected = format!("{} is gone: copy {} in its place", key.display(), copy.display());
    assert_eq!(refusal(Uploads::open(&folder)), expected);
    fs::remove_file(copy).unwrap();
    let expected = format!("{} is gone: bring it back from a copy", key.display());
    assert_eq!(refusal(Uploads::open(&folder)), expected);
    assert!(!key.exists());
}

/// A disk that lost the key gives zeros: what comes would be written as it is.
#[test]
fn breaking_a_key_of_zeros_is_refused() {
    let folder = TestFolder::new("uploads-zeros");
    let key = folder.write(KEY_FILE, &[0; 8]);
    let expected =
        format!("{} holds zeros, which mask nothing: bring it back from a copy", key.display());
    assert_eq!(refusal(Uploads::open(&folder)), expected);
}

/// Somebody asks for a key that is there, and good: no file begins as those that are known, and the answer was that the key cannot be found.
#[test]
fn neutral_a_key_that_is_there_is_not_said_to_be_lost() {
    let folder = TestFolder::new("uploads-there");
    let uploads = Uploads::open(&folder).unwrap();
    uploads.add(&b"a message without any known start"[..]).unwrap();
    let said = refusal(put_back(&folder, find_key(&folder, None).unwrap()));
    let words = "is there, and it is the key of this: nothing is lost";
    assert_eq!(said, format!("{} {words}", folder.join(KEY_FILE).display()));
}

/// One bit of the key changes on the disk. An empty upload, right with every key, said that nothing was lost, and what came next was masked with the wrong one.
#[test]
fn breaking_a_damaged_key_is_told_and_takes_no_upload() {
    let folder = TestFolder::new("uploads-bit");
    let uploads = Uploads::open(&folder).unwrap();
    for sent in [&b""[..], b"ok", b"a message without any known start", b"another one of these"] {
        uploads.add(sent).unwrap();
    }
    let key_file = folder.join(KEY_FILE);
    let good = fs::read(&key_file).unwrap();
    let mut damaged = good.clone();
    damaged[7] ^= 1;
    fs::write(&key_file, damaged).unwrap();
    let original = folder.write("sent/message.txt", b"a message without any known start");
    let find = || refusal(put_back(&folder, find_key(&folder, Some(&original)).unwrap()));
    let refused = refusal(Uploads::open(&folder));
    assert!(refused.contains("are not the same any more"), "{refused}");
    assert!(find().contains("was changed by the disk, and its copy is good: copy "), "{}", find());
    // A folder of before has no copy: the uploads themselves say it.
    fs::remove_file(folder.join(COPY_FILE)).unwrap();
    let words = "is not the key of what is here: bring it back from a copy, or remove it and find the good one with `find-key`";
    assert_eq!(refusal(Uploads::open(&folder)), format!("{} {words}", key_file.display()));
    assert!(refusal(find_key(&folder, None)).starts_with("no file here begins as those"));
    assert!(find().contains("is there, and it is another key"), "{}", find());
    fs::write(&key_file, good).unwrap();
    Uploads::open(&folder).unwrap();
}

/// What a power cut leaves most of the time. The folder said the size of the key, and not that a good copy was beside it.
#[test]
fn breaking_an_empty_key_is_told_with_what_mends_it() {
    let folder = TestFolder::new("uploads-empty-key");
    let name = Uploads::open(&folder).unwrap().add(&b"a photo of a cat"[..]).unwrap();
    let (key, copy) = (folder.join(KEY_FILE), folder.join(COPY_FILE));
    let original = folder.write("sent/photo", b"a photo of a cat");
    let find = || put_back(&folder, find_key(&folder, Some(&original)).unwrap());
    fs::write(&key, "").unwrap();
    let empty = format!("obfuscation key {} holds 0 bytes, not 8", key.display());
    let in_its_place = format!("copy {} in its place", copy.display());
    assert_eq!(refusal(Uploads::open(&folder)), format!("{empty}: {in_its_place}"));
    assert_eq!(refusal(find()), format!("{empty}, and its copy is good: {in_its_place}"));
    fs::remove_file(&copy).unwrap();
    assert_eq!(refusal(Uploads::of_before(&folder)), format!("{empty}: bring it back from a copy"));
    let once_more = "remove it, then say this again, and the key is back";
    assert_eq!(refusal(find()), format!("{empty}: {once_more}"));
    fs::remove_file(&key).unwrap();
    find().unwrap();
    assert_eq!(taken(&Uploads::open(&folder).unwrap(), &name).unwrap(), b"a photo of a cat");
}

/// The disk lost the copy of the key, and not the key. An empty copy alone counts as none: another program is writing it.
#[test]
fn breaking_a_damaged_copy_of_the_key_is_told() {
    let folder = TestFolder::new("uploads-copy");
    let name = Uploads::open(&folder).unwrap().add(&b"a photo"[..]).unwrap();
    let copy = folder.join(COPY_FILE);
    for damaged in [&[0; 8][..], &[1, 2, 3, 4], &[7; 9]] {
        fs::write(&copy, damaged).unwrap();
        let refused = refusal(Uploads::open(&folder));
        assert!(refused.contains("are not the same any more"), "{damaged:?}: {refused}");
    }
    fs::write(&copy, []).unwrap();
    assert_eq!(taken(&Uploads::open(&folder).unwrap(), &name).unwrap(), b"a photo");
}

/// The same bit, in an upload: the key is good, and the file is sent again.
#[test]
fn neutral_uploads_that_the_disk_changed_keep_no_server_from_starting() {
    let folder = TestFolder::new("uploads-changed");
    let uploads = Uploads::open(&folder).unwrap();
    let change = |name: &str| {
        let path = folder.join(name);
        let mut bytes = fs::read(&path).unwrap();
        bytes[9] ^= 1;
        fs::write(&path, bytes).unwrap();
    };
    let first = uploads.add(&b"the first upload"[..]).unwrap();
    change(&first);
    // It is the only one, then the smallest of three.
    Uploads::open(&folder).unwrap().add(&b"the first upload"[..]).unwrap();
    assert_eq!(taken(&uploads, &first).unwrap(), b"the first upload");
    uploads.add(&b"the second upload, that is longer"[..]).unwrap();
    change(&uploads.add(&b"a third one"[..]).unwrap());
    change(&first);
    Uploads::open(&folder).unwrap();
}

/// The key is lost for good, and one of the files is a picture, or the customer still has one.
#[test]
fn passing_a_lost_key_is_found_again() {
    let image = [&b"\x89PNG\r\n\x1a\n"[..], &long_file()].concat();
    let folder = TestFolder::new("uploads-find");
    let uploads = Uploads::open(&folder).unwrap();
    let text = uploads.add(&b"a message without any known start"[..]).unwrap();
    uploads.add(&b"short"[..]).unwrap();
    let key = fs::read(folder.join(KEY_FILE)).unwrap();
    let lose = || fs::remove_file(folder.join(KEY_FILE)).unwrap();

    lose();
    let words = "no file here begins as those that are known: give one of them as it was sent";
    assert_eq!(refusal(find_key(&folder, None)), words);
    let original = folder.write("sent/message.txt", b"a message without any known start");
    let other = folder.write("sent/other.txt", b"another message, that never came here");
    let words = format!("{}: this file is not in the folder", other.display());
    assert_eq!(refusal(find_key(&folder, Some(&other))), words);
    put_back(&folder, find_key(&folder, Some(&original)).unwrap()).unwrap();
    assert_eq!(fs::read(folder.join(KEY_FILE)).unwrap(), key);

    // An image that somebody copied here in plain, under its own name, is not masked with zeros.
    let in_plain = folder.write(&hex::encode(&Sha256::digest(&image)), &image);
    lose();
    assert!(refusal(find_key(&folder, None)).starts_with("no file here begins as those"));
    assert!(
        refusal(find_key(&folder, Some(&in_plain))).starts_with("no file here begins as those")
    );
    fs::remove_file(in_plain).unwrap();
    fs::write(folder.join(KEY_FILE), &key).unwrap();

    uploads.add(&image[..]).unwrap();
    lose();
    put_back(&folder, find_key(&folder, None).unwrap()).unwrap();
    assert_eq!(fs::read(folder.join(KEY_FILE)).unwrap(), key);
    assert_eq!(taken(&uploads, &text).unwrap(), b"a message without any known start");
    // A key that is there is never replaced.
    let error = refusal(put_back(&folder, bitcoin2050_obfuscation::ObfuscationKey::NONE));
    assert!(error.starts_with(&folder.join(KEY_FILE).display().to_string()), "{error}");
    assert_eq!(fs::read(folder.join(KEY_FILE)).unwrap(), key);
}

#[test]
fn breaking_a_damaged_file_and_a_bad_name_are_refused() {
    let folder = TestFolder::new("uploads-breaking");
    let uploads = Uploads::open(&folder).unwrap();
    let name = uploads.add(&b"a photo"[..]).unwrap();
    for bad in ["../../etc/passwd", "", &name[1..], &name.replace(&name[..1], "g")] {
        let expected = format!("{bad}: a name is 64 digits, from 0 to f");
        assert_eq!(refusal(taken(&uploads, bad)), expected);
    }

    let path = folder.join(&name);
    let mut damaged = fs::read(&path).unwrap();
    damaged[3] ^= 1;
    fs::write(&path, damaged).unwrap();
    let expected = format!("{}: the disk has changed it, or this is another key", path.display());
    assert_eq!(refusal(taken(&uploads, &name)), expected);
    // Sent again, it is good again.
    uploads.add(&b"a photo"[..]).unwrap();
    assert_eq!(taken(&uploads, &name).unwrap(), b"a photo");
}

#[test]
fn breaking_a_folder_typed_wrong_is_not_made() {
    let folder = TestFolder::new("uploads-wrong");
    let wrong = folder.join("uplaods");
    let error = refusal(Uploads::of_before(&wrong));
    assert!(error.starts_with(&format!("{}: ", wrong.display())), "{error}");
    assert!(folder.names().is_empty());
}

/// A client that leaves half way: nothing of its file is kept.
#[test]
fn neutral_an_upload_that_stops_leaves_the_folder_as_it_was() {
    struct Leaves(bool);
    impl Read for Leaves {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if std::mem::replace(&mut self.0, true) {
                return Err(io::Error::new(io::ErrorKind::ConnectionReset, "the client left"));
            }
            buffer[..5].copy_from_slice(b"half ");
            Ok(5)
        }
    }
    let folder = TestFolder::new("uploads-neutral");
    let uploads = Uploads::open(&folder).unwrap();
    let name = uploads.add(&b"a photo"[..]).unwrap();
    assert_eq!(refusal(uploads.add(Leaves(false))), "the client left");
    assert_eq!(folder.names(), [name.as_str(), KEY_FILE, COPY_FILE]);
}

/// A server that crashes in the middle of its uploads, and starts again, filled the disk little by little.
#[test]
fn derived_what_a_crash_cut_goes_away_at_the_next_start() {
    let folder = TestFolder::new("uploads-crash");
    let name = Uploads::open(&folder).unwrap().add(&b"a photo"[..]).unwrap();
    folder.write("upload.0123456789abcdef.unfinished", &long_file());
    Uploads::open(&folder).unwrap();
    assert_eq!(folder.names(), [name.as_str(), KEY_FILE, COPY_FILE]);
}

/// Another program starts while a large file comes to this one.
#[test]
fn neutral_an_upload_that_is_still_coming_is_not_taken_for_a_cut_one() {
    /// Between two pieces, the other program starts.
    struct Slow<'folder>(io::Take<io::Repeat>, &'folder Path);
    impl Read for Slow<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            Uploads::open(self.1).unwrap();
            self.0.read(buffer)
        }
    }
    let folder = TestFolder::new("uploads-slow");
    let uploads = Uploads::open(&folder).unwrap();
    for _ in 0..2 {
        let name = uploads.add(Slow(io::repeat(7).take(300_000), &folder)).unwrap();
        assert!(taken(&uploads, &name).unwrap() == vec![7; 300_000]);
        assert_eq!(folder.names(), [name.as_str(), KEY_FILE, COPY_FILE]);
    }
}

/// Two programs in two containers often have the same process number: nothing here is named after it.
#[test]
fn inverse_the_same_file_sent_by_many_at_once_is_kept_once() {
    let folder = TestFolder::new("uploads-inverse");
    let names: Vec<String> = thread::scope(|scope| {
        let send = || Uploads::open(&folder).unwrap().add(&long_file()[..]).unwrap();
        let senders: Vec<_> = (0..8).map(|_| scope.spawn(send)).collect();
        senders.into_iter().map(|sender| sender.join().unwrap()).collect()
    });
    assert_eq!(folder.names(), [names[0].as_str(), KEY_FILE, COPY_FILE]);
    assert!(taken(&Uploads::open(&folder).unwrap(), &names[7]).unwrap() == long_file());
}

/// An antivirus looks for runs of bytes that it knows. None of the file is left, and its name is still what `sha256sum` says.
#[test]
fn derived_nothing_of_the_file_can_be_read_on_the_disk() {
    let folder = TestFolder::new("uploads-derived");
    let sent = b"the bytes that an antivirus would know, whatever they are";
    let name = Uploads::open(&folder).unwrap().add(&sent[..]).unwrap();
    assert_eq!(name, hex::encode(&Sha256::digest(sent)));
    let on_disk = fs::read(folder.join(&name)).unwrap();
    assert_eq!(on_disk.len(), sent.len());
    for known in sent.windows(8) {
        assert!(!on_disk.windows(8).any(|run| run == known));
    }
}
