use std::fs;
use std::path::PathBuf;

use super::*;

/// A folder of photos, removed at the end.
struct Photos(PathBuf);

impl Photos {
    /// The sea twice, a hill three times, and a tree of the same size as the hill.
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("find-duplicates-{}-{name}", std::process::id()));
        fs::create_dir_all(folder.join("telephone/2026")).unwrap();
        let photos = Self(folder);
        for name in ["sea.jpg", "telephone/2026/IMG_0001.jpg"] {
            photos.write(name, &[1; 5_000]);
        }
        for name in ["hill.jpg", "hill (1).jpg", "telephone/IMG_0002.jpg"] {
            photos.write(name, &[2; 3_000]);
        }
        photos.write("tree.jpg", &[3; 3_000]);
        photos
    }

    fn write(&self, name: &str, content: &[u8]) {
        fs::write(self.0.join(name), content).unwrap();
    }

    fn duplicates(&self) -> Vec<Copies> {
        duplicates_in(&self.0, |path, error| panic!("{}: {error}", path.display())).unwrap()
    }

    fn copies(&self, size_bytes: u64, names: &[&str]) -> Copies {
        Copies { size_bytes, paths: names.iter().map(|name| self.0.join(name)).collect() }
    }
}

impl Drop for Photos {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn passing_the_copies_are_found_whatever_their_names() {
    let photos = Photos::new("passing");
    let expected = [
        photos.copies(3_000, &["hill (1).jpg", "hill.jpg", "telephone/IMG_0002.jpg"]),
        photos.copies(5_000, &["sea.jpg", "telephone/2026/IMG_0001.jpg"]),
    ];
    assert_eq!(photos.duplicates(), expected);
}

#[test]
fn breaking_a_folder_that_is_not_there_is_named() {
    let nowhere = Path::new("no-such-folder");
    let error = duplicates_in(nowhere, |_, _| ()).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
    assert!(error.to_string().starts_with("no-such-folder: "), "{error}");
}

/// Permissions of Unix: a file that its owner may not read.
#[cfg(unix)]
#[test]
fn breaking_a_file_that_cannot_be_read_is_told_and_the_others_found() {
    use std::os::unix::fs::PermissionsExt;
    let photos = Photos::new("breaking");
    let closed = photos.0.join("tree.jpg");
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
    let mut told = Vec::new();
    let found = duplicates_in(&photos.0, |path, error| told.push((path.to_owned(), error.kind())));
    assert_eq!(found.unwrap().len(), 2);
    assert_eq!(told, [(closed, io::ErrorKind::PermissionDenied)]);
}

/// A whole disk has a folder that its system keeps closed, `lost+found` or `.Trashes`.
#[cfg(unix)]
#[test]
fn breaking_a_folder_that_is_closed_is_told_and_the_others_searched() {
    use std::os::unix::fs::PermissionsExt;
    let photos = Photos::new("closed");
    let closed = photos.0.join("lost+found");
    fs::create_dir(&closed).unwrap();
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
    let mut told = Vec::new();
    let found = duplicates_in(&photos.0, |path, error| told.push((path.to_owned(), error.kind())));
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(told, [(closed, io::ErrorKind::PermissionDenied)]);
    assert_eq!(found.unwrap(), photos.duplicates());
}

/// The same size, and one byte that differs: at the start, or at the very end.
#[test]
fn neutral_files_that_look_alike_are_not_copies() {
    let photos = Photos::new("neutral");
    let before = photos.duplicates();
    let mut other = vec![1; 5_000];
    other[4_999] = 0;
    photos.write("another sea.jpg", &other);
    photos.write("empty", b"");
    photos.write("also empty", b"");
    assert_eq!(photos.duplicates(), before);
}

/// Two names of one file take the room of one: there is nothing to get back.
#[test]
fn neutral_a_second_name_of_a_file_is_not_a_copy() {
    let photos = Photos::new("names");
    let before = photos.duplicates();
    for (name, second) in [("tree.jpg", "a tree.jpg"), ("sea.jpg", "the sea.jpg")] {
        fs::hard_link(photos.0.join(name), photos.0.join(second)).unwrap();
    }
    assert_eq!(photos.duplicates(), before);
}

#[test]
fn inverse_without_the_copies_nothing_is_wasted() {
    let photos = Photos::new("inverse");
    for copies in photos.duplicates() {
        for path in &copies.paths[1..] {
            fs::remove_file(path).unwrap();
        }
    }
    assert_eq!(photos.duplicates(), []);
    let mut output = Vec::new();
    print(&photos.duplicates(), &mut output).unwrap();
    assert_eq!(output, b"0 bytes to get back\n");
}

#[test]
fn derived_the_total_is_the_size_of_all_the_copies_but_one() {
    let photos = Photos::new("derived");
    let mut output = Vec::new();
    print(&photos.duplicates(), &mut output).unwrap();
    let output = String::from_utf8(output).unwrap();
    assert!(output.ends_with("\n11000 bytes to get back\n"), "{output}");
}
