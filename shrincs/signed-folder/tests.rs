use std::fs;
use std::path::PathBuf;

use keys::make_keys;
#[cfg(unix)]
use list::Rights;
use list::{Differences, File, Files};

use super::*;

/// A folder of three files, signed, and its keys beside. Removed at the end.
struct Archive(PathBuf);

impl Archive {
    fn new(name: &str) -> Archive {
        let name = format!("signed-folder-{}-{name}", std::process::id());
        let archive = Archive(std::env::temp_dir().join(name));
        fs::create_dir_all(archive.at("photos/été")).unwrap();
        fs::write(archive.at("photos/été/sea.raw"), "the sea").unwrap();
        fs::write(archive.at("photos/été/a list.txt"), "one photo").unwrap();
        fs::write(archive.at("photos/empty"), "").unwrap();
        make_keys(&archive.at("secret"), &archive.at("public")).unwrap();
        assert_eq!(archive.sign(), Ok(3));
        archive
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Signs again, as a user who first puts the old list away.
    fn sign(&self) -> Result<usize, String> {
        fs::remove_file(self.at("signed")).ok();
        let structure = structure_of_keys().unwrap();
        let secret_key = read_secret_key(&self.at("secret"), structure).unwrap();
        let signed = sign(&secret_key, &self.at("photos"), &self.at("signed"));
        signed.map(|content| content.files.len()).map_err(|error| error.to_string())
    }

    fn files(&self) -> Files {
        content_of(&self.at("photos")).unwrap().files
    }

    /// What is not as it was signed.
    fn check(&self) -> Result<Vec<String>, String> {
        let public_key = fs::read(self.at("public")).unwrap();
        let folder = self.at("photos");
        let signed = self.at("signed");
        let signed = read_signed(&public_key, &signed).map_err(|error| error.to_string())?;
        let content = content_of(&folder).map_err(|error| error.to_string())?;
        let Differences { contents, rights } = differences(&signed, &content.files);
        Ok([contents, rights].concat())
    }

    /// What the program answers.
    fn run_check(&self) -> Result<String, String> {
        self.run_check_with(&[])
    }

    fn run_check_with(&self, options: &[&str]) -> Result<String, String> {
        let places = ["public", "photos", "signed"].map(|name| self.at(name).into_os_string());
        let options: Vec<OsString> = options.iter().map(OsString::from).collect();
        let answer = run(&[vec!["check".into()], places.to_vec(), options].concat());
        let folder = self.at("photos").display().to_string();
        let alone = |text: String| text.replace(&folder, "photos");
        answer.map(alone).map_err(|error| alone(error.to_string()))
    }
}

impl Drop for Archive {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn passing_a_folder_is_as_it_was_signed() {
    assert_eq!(Archive::new("passing").check(), Ok(Vec::new()));
}

#[test]
fn breaking_each_difference_is_named() {
    let archive = Archive::new("differences");
    fs::write(archive.at("photos/été/sea.raw"), "the see").unwrap();
    fs::rename(archive.at("photos/empty"), archive.at("photos/void")).unwrap();
    let expected = ["removed: empty", "changed: été/sea.raw", "added: void"];
    assert_eq!(archive.check().unwrap(), expected);
}

/// Someone who changes a file and its line in the list cannot sign the list.
#[test]
fn breaking_a_list_that_was_changed_is_refused() {
    let archive = Archive::new("list");
    let path = archive.at("signed");
    let list = fs::read_to_string(&path).unwrap();
    let refused = |why: &str| Err(format!("{}: {why}", path.display()));
    fs::write(&path, list.replace("empty", "other")).unwrap();
    let not_this = "this signature is not that of this message, in this context, by this key";
    assert_eq!(archive.check(), refused(not_this));
    fs::write(&path, list.lines().next().unwrap()).unwrap();
    assert_eq!(archive.check(), refused("this is not a list that was signed here"));
    fs::write(&path, list).unwrap();
    assert_eq!(archive.check(), Ok(Vec::new()));
}

/// The list of a supplier, the files of a user: signing writes over none of them, and writes nothing in the folder.
#[test]
fn neutral_signing_leaves_the_folder_as_it_is() {
    let archive = Archive::new("neutral");
    fs::write(archive.at("photos/SHA256SUMS"), "of the supplier").unwrap();
    let before = archive.files();
    assert_eq!(archive.sign(), Ok(4));
    assert_eq!(archive.files(), before);

    let signed = fs::read(archive.at("signed")).unwrap();
    let words = |verb: &str, key: &str, list: &str| {
        let places = [key, "photos", list].map(|name| archive.at(name).into_os_string());
        [vec![OsString::from(verb)], places.to_vec()].concat()
    };
    let refusal = run(&words("sign", "secret", "signed")).unwrap_err().to_string();
    assert!(refusal.ends_with("there is a file of this name already: take another name"));
    assert_eq!(fs::read(archive.at("signed")).unwrap(), signed);
    let inside = run(&words("sign", "secret", "photos/signed")).unwrap_err().to_string();
    assert!(inside.ends_with("put the signed list beside the folder, not in it"), "{inside}");
    assert!(run(&words("check", "public", "signed")).unwrap().ends_with("4 files, all as signed"));
}

#[test]
fn inverse_the_keys_that_this_program_makes_sign_and_check() {
    let archive = Archive::new("own-keys");
    let place = |name: &str| archive.at(name).into_os_string();
    let [secret, public, signed] = ["my.secret", "my.public", "my.signed"].map(place);
    let made = run(&["keygen".into(), secret.clone(), public.clone()]).unwrap();
    let expected = format!(
        "{}: keep it for yourself\n{}: give it to those who verify",
        secret.display(),
        public.display()
    );
    assert_eq!(made, expected);
    run(&["sign".into(), secret, place("photos"), signed.clone()]).unwrap();
    let checked = run(&["check".into(), public, place("photos"), signed]).unwrap();
    assert!(checked.ends_with("files, all as signed"), "{checked}");
}

#[test]
fn breaking_the_command_that_finds_a_difference_fails() {
    let archive = Archive::new("exit");
    fs::write(archive.at("photos/empty"), "no longer").unwrap();
    let places = ["public", "photos", "signed"].map(|name| archive.at(name).into_os_string());
    let error = run(&[vec!["check".into()], places.to_vec()].concat()).unwrap_err().to_string();
    let expected =
        format!("changed: empty\n{}: this is not what was signed", archive.at("photos").display());
    assert_eq!(error, expected);
    assert_eq!(run(&["check".into()]).unwrap_err().to_string(), USAGE);
}

#[cfg(unix)]
#[test]
fn breaking_what_a_list_cannot_say_is_not_signed() {
    let archive = Archive::new("cannot-say");
    let link = archive.at("photos/link");
    std::os::unix::fs::symlink(archive.at("secret"), &link).unwrap();
    let expected = format!("{}: a link, or something else that is not a file", link.display());
    assert_eq!(archive.check(), Err(expected.clone()));
    assert_eq!(archive.sign(), Err(expected));
    fs::remove_file(link).unwrap();

    let two_lines = archive.at("photos/a\nb");
    fs::write(&two_lines, "").unwrap();
    let expected = format!("{}: this name cannot be written in a list", two_lines.display());
    assert_eq!(archive.sign(), Err(expected));
}

/// Forty names of an old archive had a `\\`: each was told alone, and it took forty tries to sign the folder.
#[cfg(unix)]
#[test]
fn breaking_all_that_a_list_cannot_say_is_told_at_once() {
    let archive = Archive::new("all-at-once");
    let names = ["photos/a\\b", "photos/été/c\\d"].map(|name| archive.at(name));
    for name in &names {
        fs::write(name, "").unwrap();
    }
    let link = archive.at("photos/link");
    std::os::unix::fs::symlink(archive.at("secret"), &link).unwrap();
    let refused = "this name cannot be written in a list";
    let expected = [
        format!("{}: {refused}", names[0].display()),
        format!("{}: a link, or something else that is not a file", link.display()),
        format!("{}: {refused}", names[1].display()),
    ];
    assert_eq!(archive.sign(), Err(expected.join("\n")));
}

#[test]
fn inverse_a_file_put_back_is_good_again() {
    let archive = Archive::new("inverse");
    let path = archive.at("photos/été/sea.raw");
    fs::remove_file(&path).unwrap();
    assert_eq!(archive.check().unwrap(), ["removed: été/sea.raw"]);
    fs::write(&path, "the sea").unwrap();
    assert_eq!(archive.check(), Ok(Vec::new()));
}

/// A USB key writes "é" as "e" and an accent, and macOS adds files of its own. Not a byte of the papers changed.
#[test]
fn neutral_a_copy_on_a_usb_key_is_as_it_was_signed() {
    let archive = Archive::new("usb-key");
    let files = archive.files();
    let as_the_key_writes = |name: &String| name.replace('\u{e9}', "e\u{301}");
    let copied: Files =
        files.iter().map(|(name, file)| (as_the_key_writes(name), file.clone())).collect();
    assert_ne!(copied, files);
    assert_eq!(differences(&files, &copied), Differences::default());

    for name in [".DS_Store", "._empty", "Thumbs.db"] {
        fs::write(archive.at("photos").join(name), "of the system").unwrap();
    }
    fs::create_dir(archive.at("photos/System Volume Information")).unwrap();
    fs::write(archive.at("photos/System Volume Information/log"), "of the system").unwrap();
    assert_eq!(archive.check(), Ok(Vec::new()));
}

/// What a disk holds: names, and what stands for the SHA-256 of each file.
fn disk(files: &[(&str, &str)]) -> Files {
    let file = |sha256: &str| File { sha256: sha256.to_owned(), rights: None };
    files.iter().map(|(name, sha256)| ((*name).to_owned(), file(sha256))).collect()
}

fn contents_changed(signed: &Files, found: &Files) -> Vec<String> {
    differences(signed, found).contents
}

const ONE_LETTER: &str = "propri\u{e9}t\u{e9}.pdf";
const LETTER_AND_ACCENT: &str = "proprie\u{301}te\u{301}.pdf";

/// A false deed goes beside the true one, under a name that looks the same. Most disks of Linux and Windows keep both.
#[test]
fn breaking_a_second_file_whose_name_looks_the_same_is_named() {
    let same = "another name looks the same";
    let first = format!(r"{ONE_LETTER}, written propri\u{{e9}}t\u{{e9}}.pdf: {same}");
    let second = format!(r"{LETTER_AND_ACCENT}, written proprie\u{{301}}te\u{{301}}.pdf: {same}");
    let one = disk(&[(ONE_LETTER, "true")]);
    let with_a_false_one = disk(&[(ONE_LETTER, "true"), (LETTER_AND_ACCENT, "false")]);
    assert_eq!(contents_changed(&one, &with_a_false_one), [format!("added: {second}")]);
    // The names change places.
    let swapped = disk(&[(ONE_LETTER, "false"), (LETTER_AND_ACCENT, "true")]);
    assert_eq!(
        contents_changed(&one, &swapped),
        [format!("changed: {first}"), format!("added: {second}")]
    );

    // Both were signed, and one is no longer the same.
    let both = disk(&[(ONE_LETTER, "one"), (LETTER_AND_ACCENT, "two")]);
    let changed = disk(&[(ONE_LETTER, "one"), (LETTER_AND_ACCENT, "false")]);
    assert_eq!(contents_changed(&both, &changed), [format!("changed: {second}")]);
    assert_eq!(
        contents_changed(&both, &disk(&[(ONE_LETTER, "one")])),
        [format!("removed: {second}")]
    );
    assert_eq!(contents_changed(&both, &both), Vec::<String>::new());

    // Neither has the writing that was signed: one is the true file, and the other was added.
    let mixed = "propri\u{e9}te\u{301}.pdf";
    let copied = disk(&[(LETTER_AND_ACCENT, "false"), (mixed, "true")]);
    assert_eq!(contents_changed(&one, &copied), [format!("added: {second}")]);
}

/// The same, with a true folder. A disk that takes the two names for one keeps the last file: that is a change.
#[test]
fn breaking_a_false_paper_beside_the_true_one_is_never_silent() {
    let archive = Archive::new("same-look");
    fs::write(archive.at("photos").join(ONE_LETTER), "the true deed").unwrap();
    archive.sign().unwrap();
    assert_eq!(archive.check(), Ok(Vec::new()));
    fs::write(archive.at("photos").join(LETTER_AND_ACCENT), "a false deed").unwrap();
    let keeps_both = archive.files().len() == 5;
    let found = archive.check().unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with(if keeps_both { "added: " } else { "changed: " }), "{found:?}");
}

/// Whoever wants a paper to go unseen gives it such a name: the program says which files it did not look at.
#[test]
fn derived_what_is_left_aside_is_told() {
    let archive = Archive::new("aside");
    for name in ["photos/._deed.pdf", "photos/été/.DS_Store"] {
        fs::write(archive.at(name), "a false deed").unwrap();
    }
    fs::create_dir(archive.at("photos/.Trashes")).unwrap();
    fs::write(archive.at("photos/.Trashes/deed.pdf"), "a false deed").unwrap();
    let aside = [".Trashes", "._deed.pdf", "été/.DS_Store"]
        .map(|name| format!("left aside, as a file of the system: {name}\n"))
        .concat();
    assert_eq!(archive.run_check(), Ok(format!("{aside}photos: 3 files, all as signed")));
    fs::remove_file(archive.at("photos/empty")).unwrap();
    let refused = format!("{aside}removed: empty\nphotos: this is not what was signed");
    assert_eq!(archive.run_check(), Err(refused));
}

/// The system writes files `._name`, and its folders at the root of a disk. Anywhere else, they are those of somebody.
#[test]
fn breaking_a_folder_with_the_name_of_a_file_of_the_system_is_looked_at() {
    let archive = Archive::new("system-names");
    let folders = [".DS_Store", "._papers", "été/System Volume Information"];
    for folder in folders {
        let folder = archive.at("photos").join(folder);
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("deed.pdf"), "a false deed").unwrap();
    }
    let added = folders.map(|folder| format!("added: {folder}/deed.pdf"));
    assert_eq!(archive.check().unwrap(), added);
}

/// A USB key that is not in is an empty folder.
#[test]
fn breaking_a_folder_without_a_file_is_not_signed() {
    let archive = Archive::new("nothing");
    fs::create_dir_all(archive.at("key/photos")).unwrap();
    fs::write(archive.at("key/.DS_Store"), "of the system").unwrap();
    let secret_key = read_secret_key(&archive.at("secret"), structure_of_keys().unwrap()).unwrap();
    let signed = list::sign(&secret_key, &archive.at("key"), &archive.at("of-nothing"));
    let refusal = signed.err().unwrap().to_string();
    assert!(refusal.ends_with("key: there is no file in it, and nothing was signed"), "{refusal}");
    assert!(!archive.at("of-nothing").exists());
}

/// `sha256sum -c` takes `-` for the keyboard, and waits there for ever.
#[test]
fn neutral_a_file_named_as_the_keyboard_is_signed_like_another() {
    let archive = Archive::new("keyboard");
    let folder = archive.at("strange");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("-"), "a dash").unwrap();
    let secret_key = read_secret_key(&archive.at("secret"), structure_of_keys().unwrap()).unwrap();
    let signed = archive.at("strange-signed");
    let content = list::sign(&secret_key, &folder, &signed).unwrap();
    assert!(fs::read_to_string(&signed).unwrap().lines().next().unwrap().ends_with("  ./-"));
    let public_key = fs::read(archive.at("public")).unwrap();
    assert_eq!(list::read_signed(&public_key, &signed).unwrap(), content.files);
}

#[cfg(unix)]
fn give(archive: &Archive, name: &str, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let path = archive.at("photos").join(name);
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// Not a byte of the file has changed, and a program that anybody starts is there, with the rights of the administrator perhaps.
#[cfg(unix)]
#[test]
fn breaking_a_file_that_may_run_and_could_not_is_named() {
    let archive = Archive::new("rights");
    give(&archive, "empty", 0o755);
    archive.sign().unwrap();
    assert_eq!(archive.check(), Ok(Vec::new()));
    give(&archive, "empty", 0o4755);
    give(&archive, "été/sea.raw", 0o744);
    let expected = "runs with the rights of its owner now: empty\nmay run now: été/sea.raw";
    let words = "the files are as signed, and not the right to run them. A USB key gives it to every file: \
                 to leave it aside, add the word `contents`";
    assert_eq!(archive.run_check(), Err(format!("{expected}\nphotos: {words}")));
    fs::write(archive.at("photos/been"), "").unwrap();
    let both = format!("added: been\n{expected}\nphotos: this is not what was signed");
    assert_eq!(archive.run_check(), Err(both));
}

#[cfg(unix)]
#[test]
fn inverse_a_program_that_no_longer_runs_is_named() {
    let archive = Archive::new("no-longer");
    give(&archive, "empty", 0o6755);
    give(&archive, "été/sea.raw", 0o700);
    archive.sign().unwrap();
    give(&archive, "empty", 0o755);
    give(&archive, "été/sea.raw", 0o600);
    let expected =
        ["runs no more with the rights of its owner: empty", "may not run any more: été/sea.raw"];
    assert_eq!(archive.check().unwrap(), expected);
}

/// The key of a notary gives every file the right to run, and says nothing of it.
#[cfg(unix)]
#[test]
fn neutral_the_rights_are_left_aside_when_somebody_asks() {
    let archive = Archive::new("contents");
    for name in ["empty", "été/sea.raw", "été/a list.txt"] {
        give(&archive, name, 0o777);
    }
    let good = "photos: 3 files, all as signed. Nobody looked at the right to run them";
    assert_eq!(archive.run_check_with(&["contents"]), Ok(good.to_owned()));
    assert_eq!(archive.run_check_with(&["content"]), Err(USAGE.to_owned()));
    fs::write(archive.at("photos/empty"), "no longer").unwrap();
    let refused = "changed: empty\nphotos: this is not what was signed";
    assert_eq!(archive.run_check_with(&["contents"]), Err(refused.to_owned()));
}

/// A list that was signed under Windows, which has no such right, or by the first version of this program.
#[cfg(unix)]
#[test]
fn neutral_a_list_without_the_rights_is_still_good() {
    let archive = Archive::new("without");
    let list = fs::read_to_string(archive.at("signed")).unwrap();
    let old: String = list.lines().take(3).map(|line| format!("{line}\n")).collect();
    let key = read_secret_key(&archive.at("secret"), structure_of_keys().unwrap()).unwrap();
    let signature = bitcoin2050_shrincs::sign_stateless(old.as_bytes(), list::CONTEXT, &key, None);
    let signature = bitcoin2050_primitives::hex::encode(signature.unwrap().as_bytes());
    fs::write(archive.at("signed"), format!("{old}# signature {signature}\n")).unwrap();
    let good = "photos: 3 files, all as signed. Nobody looked at the right to run them";
    assert_eq!(archive.run_check(), Ok(good.to_owned()));
}

/// A list that was signed under Linux says who may run what, and Windows does not know: whoever checks learns it.
#[cfg(windows)]
#[test]
fn neutral_a_list_with_the_rights_is_good_where_there_are_none() {
    let archive = Archive::new("with");
    let list = fs::read_to_string(archive.at("signed")).unwrap();
    let mut lines: Vec<&str> = list.lines().take(3).collect();
    lines.extend(["# The right to run was looked at.", "# may run: empty"]);
    let list: String = lines.iter().map(|line| format!("{line}\n")).collect();
    let key = read_secret_key(&archive.at("secret"), structure_of_keys().unwrap()).unwrap();
    let signature = bitcoin2050_shrincs::sign_stateless(list.as_bytes(), list::CONTEXT, &key, None);
    let signature = bitcoin2050_primitives::hex::encode(signature.unwrap().as_bytes());
    fs::write(archive.at("signed"), format!("{list}# signature {signature}\n")).unwrap();
    let good = "photos: 3 files, all as signed. Nobody looked at the right to run them";
    assert_eq!(archive.run_check(), Ok(good.to_owned()));
}

#[cfg(unix)]
#[test]
fn derived_the_rights_are_in_the_list_for_whoever_reads_it() {
    let archive = Archive::new("in-the-list");
    give(&archive, "empty", 0o711);
    give(&archive, "été/sea.raw", 0o2755);
    archive.sign().unwrap();
    let list = fs::read_to_string(archive.at("signed")).unwrap();
    let lines: Vec<&str> = list.lines().skip(3).take(3).collect();
    let expected = [
        "# The right to run was looked at.",
        "# may run: empty",
        "# runs with the rights of its owner: été/sea.raw",
    ];
    assert_eq!(lines, expected);
    let rights: Vec<_> = archive.files().into_values().map(|file| file.rights.unwrap()).collect();
    assert_eq!(rights, [Rights::Run, Rights::Read, Rights::RunAsItsOwner]);
}

/// The lines of `sha256sum`: the SHA-256 of nothing is known to all.
#[test]
fn derived_the_list_is_that_of_sha256sum() {
    let archive = Archive::new("derived");
    let list = fs::read_to_string(archive.at("signed")).unwrap();
    let nothing = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    let (list, signature) = list.trim_end().rsplit_once('\n').unwrap();
    assert_eq!(signature.len(), "# signature ".len() + 2 * 5_777);
    let sums = list.lines().filter(|line| !line.starts_with('#'));
    let names: Vec<&str> = sums.map(|line| &line[66..]).collect();
    assert_eq!(names, ["empty", "été/a list.txt", "été/sea.raw"]);
    assert!(list.starts_with(&format!("{nothing}  empty\n")));
}
