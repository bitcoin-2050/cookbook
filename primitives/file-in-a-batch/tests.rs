use std::io;
use std::path::PathBuf;
use std::process::Command;

use bitcoin2050_primitives::{Hash256, Sha256, Txid, hex};

use super::*;

/// Eleven contracts, one of them in a folder inside: an odd number at two levels of the tree. Removed at the end.
struct Office {
    folder: PathBuf,
    sealed: Sealed,
}

impl Office {
    fn new(test: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("file-in-a-batch-{}-{test}", std::process::id()));
        fs::create_dir_all(folder.join("batch/2026")).unwrap();
        for name in names() {
            fs::write(folder.join("batch").join(&name), format!("contract {name}")).unwrap();
        }
        let sealed = Sealed::of_folder(&folder.join("batch")).unwrap();
        Self { folder, sealed }
    }

    fn contract(&self, name: &str) -> PathBuf {
        self.folder.join("batch").join(name)
    }

    /// Whether the proof made for `name` is right for the file at `path`.
    fn proves(&self, name: &str, path: &Path) -> bool {
        self.sealed.prove(name).unwrap().is_right(path, &self.sealed.line()).unwrap()
    }
}

impl Drop for Office {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn names() -> Vec<String> {
    let mut names: Vec<String> = (0..10).map(|number| format!("contract-{number}.pdf")).collect();
    names.insert(0, "2026/lease.pdf".to_owned());
    names
}

#[test]
fn passing_each_file_is_proved_against_the_published_line() {
    let office = Office::new("passing");
    assert_eq!(office.sealed.file_count(), 11);
    for name in names() {
        assert!(office.proves(&name, &office.contract(&name)), "{name}");
    }
}

#[test]
fn breaking_what_is_no_proof_and_no_list_is_refused() {
    let start =
        format!("a proof that a file was in a sealed batch, version 1\n{}", "0f".repeat(32));
    for (text, refusal) in [
        (String::new(), "this is not a proof"),
        ("a photo".to_owned(), "this is not a proof"),
        (start.replace("version 1", "version 2"), "this is not a proof"),
        (format!("{start}\n0 1\n{}", "\n".repeat(5_000)), "this is not a proof"),
        (start.clone(), "this proof is damaged"),
        (format!("{start}\nfirst\n"), "this proof is damaged"),
        (format!("{start}0f\n0 1\n"), "this proof is damaged"),
        (format!("{start}\n0\n"), "this proof is damaged"),
        (format!("{start}\n3 3\n"), "this proof is damaged"),
        (format!("{start}\n0 2\n0f0f"), "a hash has 64 hexadecimal digits, not 4"),
        (format!("{start}\n5 9\n"), "this proof is of no batch"),
    ] {
        assert_eq!(Proof::from_text(&text), Err(refusal.to_owned()), "{text:?}");
    }

    let office = Office::new("breaking");
    for name in ["contract-11.pdf", "lease.pdf", ""] {
        let refusal = format!("{name}: no such file was sealed");
        assert_eq!(office.sealed.prove(name), Err(refusal));
    }
    let list = office.sealed.to_string();
    for line_count in 0..13 {
        let cut = list.lines().take(line_count).collect::<Vec<_>>().join("\n");
        assert_eq!(Sealed::from_text(&cut), Err(DAMAGED_LIST.to_owned()), "{line_count}");
    }
    let without_a_name = list.replacen(" contract-0.pdf", "", 1);
    assert_eq!(Sealed::from_text(&without_a_name), Err("line 3: not a sealed file".to_owned()));
}

const DAMAGED_LIST: &str =
    "this is not a list of sealed files, or it is damaged: take another copy";

/// The disk that kept the list for ten years changed one letter. A proof made with it would be given to somebody, and be worth nothing.
#[test]
fn breaking_a_list_with_one_letter_changed_gives_no_proof() {
    let office = Office::new("damaged");
    let list = office.sealed.to_string();
    assert!(list.is_ascii());
    for place in 0..list.len() - 1 {
        // all but the end of the last line
        let mut damaged = list.clone().into_bytes();
        damaged[place] ^= 1;
        let refusal = Sealed::from_text(&String::from_utf8(damaged).unwrap()).unwrap_err();
        let is_told = refusal == DAMAGED_LIST || refusal.ends_with(": not a sealed file");
        assert!(is_told, "letter {place}: {refusal}");
    }
}

/// It came by mail, or somebody opened it in an editor.
#[test]
fn neutral_spaces_and_empty_lines_around_a_proof_change_nothing() {
    let office = Office::new("spaces");
    let proof = office.sealed.prove("contract-4.pdf").unwrap();
    let text = proof.to_string();
    let spaced = text.replace('\n', "  \r\n\r\n");
    for text in [format!("\n{text}\n\n"), format!("  {spaced}"), text.trim_end().to_owned()] {
        assert_eq!(Proof::from_text(&text).as_ref(), Ok(&proof), "{text:?}");
    }
    let list = office.sealed.to_string();
    for list in [format!("{list}\n\n"), list.replace('\n', "\r\n")] {
        assert_eq!(Sealed::from_text(&list).as_ref(), Ok(&office.sealed));
    }
}

#[test]
fn neutral_a_list_that_is_there_is_not_replaced() {
    let office = Office::new("there");
    let list = office.folder.join("list");
    let list = list.to_str().unwrap();
    write(list, "first").unwrap();
    let words = "there is a file of this name already: take another name";
    assert_eq!(write(list, "second"), Err(format!("{list}: {words}")));
    assert_eq!(fs::read_to_string(list).unwrap(), "first");
}

/// A row of the tree with an odd number of hashes takes its last one twice. The proof of the last file, moved by one place, would lead to the same line: "I
/// was the twelfth" of eleven. And nobody makes the batch larger or smaller than it was.
#[test]
fn breaking_a_file_has_one_place_in_its_batch() {
    let office = Office::new("place");
    let (last, line) = ("contract-9.pdf", office.sealed.line());
    let is_right = |text: &str| {
        Proof::from_text(text).map(|proof| proof.is_right(&office.contract(last), &line).unwrap())
    };
    let proof = office.sealed.prove(last).unwrap();
    assert_eq!(proof.place(), "11 of 11");
    let text = proof.to_string();
    assert!(text.contains("\n10 11\n"));
    assert_eq!(is_right(&text), Ok(true));
    for lie in ["11 12", "11 16", "10 12", "10 16", "9 11", "0 11"] {
        assert_eq!(is_right(&text.replace("\n10 11\n", &format!("\n{lie}\n"))), Ok(false), "{lie}");
    }
    assert_eq!(
        is_right(&text.replace("\n10 11\n", "\n11 11\n")),
        Err("this proof is damaged".to_owned())
    );
}

/// The messages of a day, each on its line, and one of them shown alone.
#[test]
fn passing_what_is_sealed_need_not_be_files() {
    let day = "08:02 all is quiet\n08:40 a ship to the north\n09:15 it has left\n";
    let lines: Vec<&str> = day.lines().collect();
    let names = (1..=lines.len()).map(|number| number.to_string()).collect();
    let line_of = |name: &str| lines[name.parse::<usize>().unwrap() - 1].as_bytes();
    let sealed = Sealed::of(names, |name| Ok(line_of(name))).unwrap();
    let proof = sealed.prove("2").unwrap();
    assert_eq!(proof.place(), "2 of 3");
    assert!(proof.is_right_for(line_of("2"), &sealed.line()).unwrap());
    assert!(!proof.is_right_for(line_of("3"), &sealed.line()).unwrap());

    // The same when the bytes are made on the way.
    let names = (1..=lines.len()).map(|number| number.to_string()).collect();
    let made = |name: &str| line_of(name).to_vec();
    let sealed = Sealed::of(names, |name| Ok(io::Cursor::new(made(name)))).unwrap();
    assert!(sealed.prove("2").unwrap().is_right_for(line_of("2"), &sealed.line()).unwrap());

    let seal = |names: &[&str]| {
        let names = names.iter().map(|name| (*name).to_owned()).collect();
        Sealed::of(names, |_| Ok(&b"text"[..])).unwrap_err().to_string()
    };
    assert_eq!(seal(&[]), "there is nothing to seal");
    let words = "give each a name of its own, of one line";
    assert_eq!(seal(&["1", "2", "1"]), format!("\"1\": {words}"));
    assert_eq!(seal(&["1\n2"]), format!("\"1\\n2\": {words}"));
}

/// The newspaper has the line already when somebody asks for the proof of the diploma that was left out.
#[cfg(unix)]
#[test]
fn breaking_what_cannot_be_sealed_is_not_left_out_in_silence() {
    use std::os::unix::fs::symlink;
    let office = Office::new("links");
    let batch = office.folder.join("batch");
    let elsewhere = office.folder.join("diploma.pdf");
    fs::write(&elsewhere, "a diploma").unwrap();
    symlink(&elsewhere, batch.join("diploma.pdf")).unwrap();
    let sealed = Sealed::of_folder(&batch).unwrap();
    assert_eq!(sealed.file_count(), 12);
    let proof = sealed.prove("diploma.pdf").unwrap();
    assert!(proof.is_right(&elsewhere, &sealed.line()).unwrap());

    let last_year = batch.join("last year");
    for target in [office.folder.as_path(), Path::new("nowhere")] {
        symlink(target, &last_year).unwrap();
        let words = "this is no file, nor a link to one: put the file here, or take this away";
        let refusal = Sealed::of_folder(&batch).unwrap_err().to_string();
        assert_eq!(refusal, format!("{}: {words}", last_year.display()));
        fs::remove_file(&last_year).unwrap();
    }
}

/// Three years later the folder has other files, and some have changed: the list is enough to make a proof.
#[test]
fn neutral_a_folder_that_changed_since_still_has_its_proofs() {
    let office = Office::new("neutral");
    let given = office.folder.join("given.pdf");
    fs::copy(office.contract("contract-4.pdf"), &given).unwrap();
    fs::write(office.contract(".DS_Store"), b"written by the system").unwrap();
    fs::remove_file(office.contract("contract-3.pdf")).unwrap();
    assert!(office.proves("contract-4.pdf", &given));
}

#[test]
fn inverse_a_file_changed_by_one_byte_is_not_in_the_batch() {
    let office = Office::new("inverse");
    let contract = office.contract("contract-4.pdf");
    fs::write(&contract, b"contract contract-5.pdf").unwrap();
    assert!(!office.proves("contract-4.pdf", &contract));
    // Nor is another file of the batch, with this proof.
    assert!(!office.proves("contract-4.pdf", &office.contract("contract-3.pdf")));
}

#[test]
fn inverse_the_list_and_the_proof_are_read_back_as_they_were() {
    let office = Office::new("read-back");
    let list = office.sealed.to_string();
    assert!(list.starts_with(&format!("{}\n", office.sealed.line())));
    assert_eq!(Sealed::from_text(&list).unwrap(), office.sealed);
    let proof = office.sealed.prove("2026/lease.pdf").unwrap();
    assert_eq!(Proof::from_text(&proof.to_string()).unwrap(), proof);
}

/// Two hashes side by side are what the tree hashes above them. The first one given as a salt, and the second one as a file, they
/// must not pass for a file of the batch.
#[test]
fn derived_two_hashes_of_the_tree_are_no_file_of_the_batch() {
    let office = Office::new("derived");
    let list = office.sealed.to_string();
    let hash_at = |line: usize| -> Txid {
        list.lines().nth(line).unwrap().split(' ').nth(1).unwrap().parse().unwrap()
    };
    let (first, second) = (hash_at(1), hash_at(2));
    let forged = office.folder.join("forged.pdf");
    fs::write(&forged, second.as_hash().as_bytes()).unwrap();

    // The proof of the first file, one step higher: the way up from the two hashes.
    let proof = office.sealed.prove("2026/lease.pdf").unwrap().to_string();
    let mut lines: Vec<&str> = proof.lines().collect();
    let as_a_salt = hex::encode(first.as_hash().as_bytes());
    lines[1] = &as_a_salt;
    lines.remove(3);
    let above = Proof::from_text(&lines.join("\n")).unwrap();
    assert!(!above.is_right(&forged, &office.sealed.line()).unwrap());
}

/// What somebody needs to check a proof with a program of their own, in ten years: twice the SHA-256 of the mark, the salt, the place, how many there are,
/// and the file.
#[test]
fn derived_the_hash_of_a_file_is_made_of_what_the_proof_says() {
    let office = Office::new("format");
    let list = office.sealed.to_string();
    for (position, name) in (0_u32..).zip(names()) {
        let line = list.lines().nth(position as usize + 1).unwrap();
        let salt = hex::decode(line.split(' ').next().unwrap()).unwrap();
        let place = [position.to_be_bytes(), 11_u32.to_be_bytes()].concat();
        let content = fs::read(office.contract(&name)).unwrap();
        let hashed = [b"a file of a sealed batch\n", &salt[..], &place, &content].concat();
        assert!(line.contains(&Hash256::double_sha256(&hashed).to_string()), "{name}");
    }
}

/// What a page of paper says is enough to check a proof: a program of another language, that has the standard library alone, says yes and no as we do.
#[test]
fn inverse_a_program_in_python_judges_every_proof_as_we_do() {
    let Some(python) = python::python() else { return };
    let office = Office::new("python");
    let program = concat!(env!("CARGO_MANIFEST_DIR"), "/file-in-a-batch/check_proof.py");
    let (proof_file, content) = (office.folder.join("proof"), office.folder.join("content"));
    for count in [1, 2, 3, 5, 8, 11] {
        let names: Vec<String> = names().into_iter().take(count).collect();
        let last = &names[count - 1];
        let open = |name: &str| fs::File::open(office.contract(name));
        let sealed = Sealed::of(names.clone(), open).unwrap();
        let line = sealed.line().to_string();
        let proof = sealed.prove(last).unwrap().to_string();
        let place = |count: usize, out_of: usize| format!("\n{} {out_of}\n", count - 1);
        let one_more = proof.replace(&place(count, count), &place(count, count + 1));
        let contract = fs::read(office.contract(last)).unwrap();
        for (proof, content_now, is_right) in [
            (proof.clone(), contract.clone(), true),
            (proof.clone(), [&contract[..], b" "].concat(), false),
            (one_more, contract, false),
        ] {
            fs::write(&proof_file, &proof).unwrap();
            fs::write(&content, content_now).unwrap();
            let ours = Proof::from_text(&proof).unwrap().is_right(&content, &sealed.line());
            assert_eq!(ours.unwrap(), is_right, "{proof}");
            let mut theirs = Command::new(python);
            let theirs = theirs.arg(program).args([&content, &proof_file]).arg(&line).output();
            let theirs = theirs.unwrap();
            assert_eq!(theirs.status.code(), Some(i32::from(!is_right)), "{theirs:?}");
        }
    }
}

/// Whoever receives a proof sees hashes of other files. A right guess of what one of them says does not show.
#[test]
fn derived_a_guess_about_another_file_cannot_be_checked() {
    let office = Office::new("guess");
    let proof = office.sealed.prove("contract-0.pdf").unwrap().to_string();
    let mark = b"a file of a sealed batch\n".as_slice();
    for name in names() {
        let mut hasher = Sha256::new();
        hasher.update(mark);
        hasher.update(format!("contract {name}").as_bytes());
        let guess = Hash256::from_first_sha256_pass(hasher).to_string();
        assert!(!proof.contains(&guess), "{name}");
    }
    let again = Sealed::of_folder(&office.folder.join("batch")).unwrap();
    assert_ne!(again.line(), office.sealed.line());
}
