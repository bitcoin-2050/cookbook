use std::fs::{self, File};
use std::path::PathBuf;

use bitcoin2050_zstd::CompressionLevel;
use bitcoin2050_zstd::stream::write::Encoder;
use tar::{Builder, EntryType, Header};

use super::*;

#[path = "../shared/test_folder.rs"]
mod test_folder;

/// A folder with an album to archive.
struct Album(test_folder::TestFolder);

impl Album {
    fn new(name: &str) -> Self {
        let folder = test_folder::TestFolder::new(&format!("tar-{name}"));
        fs::create_dir_all(folder.join("album/été/empty")).unwrap();
        folder.write("album/list.txt", b"two pictures\n");
        folder.write("album/été/sea.raw", &picture());
        folder.write(&format!("album/été/{}", "n".repeat(180)), b"a long name");
        Self(folder)
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn create(&self) -> PathBuf {
        let archive = self.at("album.tar.zst");
        create(&self.at("album"), &archive).unwrap();
        archive
    }

    fn names(&self) -> Vec<String> {
        self.0.names()
    }
}

/// Bytes that nothing shortens: one that changes is seen by the checksum alone.
fn picture() -> Vec<u8> {
    let numbers = (1..50_000_u64).map(|pixel| pixel.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    numbers
        .flat_map(|number| (number ^ (number >> 29)).wrapping_mul(number).to_le_bytes())
        .collect()
}

const EVERYTHING: &str = "";

fn extract(archive: &Path, folder: &Path, name: &Path) -> Result<u64, String> {
    super::extract(archive, folder, name).map(|extracted| extracted.count)
}

#[test]
fn passing_a_folder_comes_back_with_its_files() {
    let folder = Album::new("passing");
    let archive = folder.create();
    assert_eq!(extract(&archive, &folder.at("back"), Path::new(EVERYTHING)), Ok(6));
    let back = folder.at("back/album");
    assert_eq!(fs::read(back.join("list.txt")).unwrap(), b"two pictures\n");
    assert!(fs::read(back.join("été/sea.raw")).unwrap() == picture());
    assert_eq!(fs::read(back.join("été").join("n".repeat(180))).unwrap(), b"a long name");
    assert!(back.join("été/empty").is_dir());
    assert_eq!(folder.names(), ["album", "album.tar.zst", "back"]);
}

#[test]
fn passing_a_part_comes_out_alone() {
    let folder = Album::new("part");
    let archive = folder.create();
    assert_eq!(extract(&archive, &folder.at("one"), Path::new("album/list.txt")), Ok(1));
    assert_eq!(fs::read_dir(folder.at("one/album")).unwrap().count(), 1);
    assert_eq!(extract(&archive, &folder.at("some"), Path::new("album/été")), Ok(4));
    assert_eq!(fs::read_dir(folder.at("some/album")).unwrap().count(), 1);
}

/// A log is written while the folder is packed: the archive said its size, then held more, and nobody could open it. The eight photos were lost with it.
#[test]
fn passing_a_file_that_grows_meanwhile_loses_nothing() {
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, Ordering};

    let folder = test_folder::TestFolder::new("tar-grows");
    let source = folder.join("server");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("photo.jpg"), picture()).unwrap();
    let mut log = File::create(source.join("server.log")).unwrap();
    log.write_all(&vec![b'a'; 20_000_000]).unwrap();
    let is_packed = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !is_packed.load(Ordering::Relaxed) {
                log.write_all(&[b'b'; 4_096]).unwrap();
            }
        });
        let packed = create(&source, &folder.join("server.tar.zst"));
        is_packed.store(true, Ordering::Relaxed);
        packed.unwrap();
    });

    extract(&folder.join("server.tar.zst"), &folder.join("again"), Path::new("")).unwrap();
    let again = folder.join("again/server");
    assert_eq!(fs::read(again.join("photo.jpg")).unwrap(), picture());
    let log = fs::read(again.join("server.log")).unwrap();
    assert!(log.len() >= 20_000_000 && log.starts_with(&[b'a'; 4_096]));
}

/// One bit of the picture, the checksum, the end: nothing of a damaged archive stays, and `list` tells it too.
#[test]
fn breaking_a_damaged_archive_leaves_nothing() {
    let folder = Album::new("damaged");
    let archive = folder.create();
    let good = fs::read(&archive).unwrap();
    let mut one_bit = good.clone();
    one_bit[good.len() / 2] ^= 1;
    let mut checksum = good.clone();
    checksum[good.len() - 1] ^= 1;
    let cut = good[..good.len() - 1].to_vec();
    let before = folder.names();
    let start = format!("{}: this archive is damaged, or is something else (", archive.display());
    let reasons = [
        (one_bit, "content checksum"),
        (checksum, "content checksum"),
        (cut, "the input is cut"),
        (good[..good.len() / 2].to_vec(), "the input is cut"),
        (Vec::new(), "input holds no frame"),
        (b"PK a zip".to_vec(), "this is no zstd frame: unknown magic number"),
    ];
    for (bytes, reason) in reasons {
        fs::write(&archive, bytes).unwrap();
        let extracted = extract(&archive, &folder.at("back"), Path::new(EVERYTHING)).unwrap_err();
        let listed = list(&archive).unwrap_err();
        for error in [extracted, listed] {
            assert!(error.starts_with(&format!("{start}{reason}")), "{error}");
        }
        assert_eq!(folder.names(), before);
    }
}

/// An archive made on purpose, whose file climbs out of the folder.
#[test]
fn breaking_a_file_does_not_leave_the_folder() {
    let folder = Album::new("outside");
    let mut header = Header::new_gnu();
    let climbing = b"../stolen";
    header.as_gnu_mut().unwrap().name[..climbing.len()].copy_from_slice(climbing);
    header.set_size(4);
    header.set_entry_type(EntryType::Regular);
    header.set_cksum();
    let bad = folder.at("bad.tar.zst");
    write_with(&bad, |builder| builder.append(&header, &b"gone"[..]));
    let expected = format!("{}: a file would go outside of the folder", bad.display());
    assert_eq!(extract(&bad, &folder.at("back"), Path::new(EVERYTHING)), Err(expected));
    assert_eq!(folder.names(), ["album", "bad.tar.zst"]);
}

#[test]
fn breaking_what_cannot_be_done_says_why() {
    let folder = Album::new("why");
    let archive = folder.create();
    let nothing = format!("{}: album/moon: nothing has this name in it", archive.display());
    assert_eq!(extract(&archive, &folder.at("back"), Path::new("album/moon")), Err(nothing));
    let inside = folder.at("album/été/album.tar.zst");
    let itself = "the archive would hold itself: put it outside of the folder";
    let expected = format!("{}: {itself}", inside.display());
    assert_eq!(create(&folder.at("album"), &inside), Err(expected));
    let error = create(&folder.at("absent"), &folder.at("new.tar.zst")).unwrap_err();
    assert!(error.starts_with(&format!("{}: ", folder.at("absent").display())), "{error}");
    assert_eq!(folder.names(), ["album", "album.tar.zst"]);
}

/// It said that nothing had this name, and nobody had given any.
#[test]
fn breaking_an_empty_archive_is_told_as_such() {
    let folder = Album::new("empty");
    let archive = folder.at("empty.tar.zst");
    write_with(&archive, |_| Ok(()));
    let expected = format!("{}: this archive is empty", archive.display());
    assert_eq!(extract(&archive, &folder.at("back"), Path::new(EVERYTHING)), Err(expected));
    assert_eq!(folder.names(), ["album", "empty.tar.zst"]);
}

/// `tar` writes a file that has two names once. The second one alone is worth nothing, and the error said "failed to unpack".
#[test]
fn breaking_the_second_name_of_a_file_does_not_come_alone() {
    let folder = Album::new("two-names");
    let archive = folder.at("two.tar.zst");
    write_with(&archive, |builder| {
        let mut header = Header::new_gnu();
        header.set_size(3);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append_data(&mut header, "album/sea.raw", &b"sea"[..])?;
        header.set_size(0);
        header.set_entry_type(EntryType::Link);
        builder.append_link(&mut header, "best/one.raw", "album/sea.raw")
    });
    let reason = "best/one.raw is a second name of album/sea.raw: take the folder that holds both, or everything";
    let expected = format!("{}: {reason}", archive.display());
    assert_eq!(extract(&archive, &folder.at("back"), Path::new("best")), Err(expected));
    assert_eq!(extract(&archive, &folder.at("back"), Path::new(EVERYTHING)), Ok(2));
    assert_eq!(fs::read(folder.at("back/best/one.raw")).unwrap(), b"sea");
}

/// The error named `back.8ebb0f5c2d617a93.unfinished/h`, a folder that nobody made.
#[test]
fn breaking_a_second_name_of_a_file_that_is_not_there_is_named() {
    let folder = Album::new("second-name-alone");
    for (number, (other, reason)) in [
        ("../../outside", "it is outside of the folder"),
        ("/etc/hosts", "it is outside of the folder"),
        ("album/moon", "and it is not in the archive before it"),
    ]
    .iter()
    .enumerate()
    {
        let archive = folder.at(&format!("{number}.tar.zst"));
        write_with(&archive, |builder| {
            let mut header = Header::new_gnu();
            header.set_size(0);
            header.set_entry_type(EntryType::Link);
            builder.append_link(&mut header, "h", other)
        });
        let expected = format!("{}: h is a second name of {other}: {reason}", archive.display());
        assert_eq!(extract(&archive, &folder.at("back"), Path::new(EVERYTHING)), Err(expected));
    }
    assert!(!folder.at("back").exists());
}

/// Two files of one name: `tar` says so with the name of a folder that is there for an instant.
#[test]
fn breaking_an_error_names_the_file_as_the_archive_does() {
    let folder = Album::new("one-name");
    let archive = folder.at("twice.tar.zst");
    write_with(&archive, |builder| {
        let mut header = Header::new_gnu();
        header.set_size(3);
        header.set_mode(0o644);
        builder.append_data(&mut header, "sea", &b"sea"[..])?;
        builder.append_data(&mut header, "sea/shell", &b"one"[..])
    });
    let error = extract(&archive, &folder.at("back"), Path::new(EVERYTHING)).unwrap_err();
    assert!(error.starts_with(&format!("{}: sea/shell: ", archive.display())), "{error}");
    assert!(!error.contains(".unfinished"), "{error}");
}

/// A pipe and a screen became empty files, without a word.
#[test]
fn neutral_what_is_no_file_is_named_and_left_out() {
    let folder = Album::new("devices");
    let archive = folder.at("devices.tar.zst");
    write_with(&archive, |builder| {
        let mut header = Header::new_gnu();
        header.set_size(0);
        header.set_mode(0o644);
        for (name, kind) in
            [("pipe", EntryType::Fifo), ("screen", EntryType::Char), ("disk", EntryType::Block)]
        {
            header.set_entry_type(kind);
            builder.append_data(&mut header, name, &b""[..])?;
        }
        header.set_entry_type(EntryType::Regular);
        builder.append_data(&mut header, "list", &b""[..])
    });
    let extracted = super::extract(&archive, &folder.at("back"), Path::new(EVERYTHING)).unwrap();
    assert_eq!(extracted.count, 1);
    assert_eq!(extracted.left_out, ["pipe", "screen", "disk"].map(PathBuf::from));
    let names: Vec<_> = fs::read_dir(folder.at("back")).unwrap().collect();
    assert_eq!(names.len(), 1);
}

/// An archive that `create` would not make.
fn write_with(
    archive: &Path,
    fill: impl FnOnce(&mut Builder<Encoder<'static, File>>) -> std::io::Result<()>,
) {
    let encoder = Encoder::new(File::create(archive).unwrap(), CompressionLevel::DEFAULT);
    let mut builder = Builder::new(encoder);
    fill(&mut builder).unwrap();
    builder.into_inner().unwrap().finish().unwrap();
}

#[test]
fn neutral_what_is_already_there_is_not_touched() {
    let folder = Album::new("neutral");
    let archive = folder.create();
    let before = fs::read(&archive).unwrap();
    let refused =
        |path: &Path| Err(format!("{}: there is something of this name already", path.display()));
    assert_eq!(create(&folder.at("album"), &archive), refused(&archive));
    assert!(fs::read(&archive).unwrap() == before);
    let album = folder.at("album");
    let extracted = extract(&archive, &album, Path::new(EVERYTHING)).map(|_| ());
    assert_eq!(extracted, refused(&album));
}

/// Links, the right to run, and a folder where nobody may write: as they were.
#[cfg(unix)]
#[test]
fn inverse_links_and_rights_come_back() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let folder = Album::new("inverse");
    let set_mode = |name: &str, mode| {
        fs::set_permissions(folder.at(name), fs::Permissions::from_mode(mode)).unwrap();
    };
    symlink("list.txt", folder.at("album/link")).unwrap();
    set_mode("album/list.txt", 0o750);
    set_mode("album/été", 0o555);
    let archive = folder.create();
    let extracted = extract(&archive, &folder.at("back"), Path::new(EVERYTHING));
    let mode = |name: &str| fs::metadata(folder.at(name)).unwrap().permissions().mode() & 0o777;
    let modes = extracted.is_ok().then(|| (mode("back/album/list.txt"), mode("back/album/été")));
    // So that the folders can be removed.
    set_mode("album/été", 0o755);
    if extracted.is_ok() {
        set_mode("back/album/été", 0o755);
    }
    assert_eq!(extracted, Ok(7));
    assert_eq!(modes, Some((0o750, 0o555)));
    assert_eq!(fs::read_link(folder.at("back/album/link")).unwrap(), Path::new("list.txt"));
}

#[test]
fn derived_the_list_gives_every_name_and_size() {
    let folder = Album::new("derived");
    let mut listed = list(&folder.create()).unwrap();
    listed.sort_by(|one, other| one.1.cmp(&other.1));
    let long = format!("album/été/{}", "n".repeat(180));
    let expected = [
        (0, "album"),
        (13, "album/list.txt"),
        (0, "album/été"),
        (0, "album/été/empty"),
        (11, long.as_str()),
        (picture().len() as u64, "album/été/sea.raw"),
    ];
    assert_eq!(listed, expected.map(|(bytes, name)| (bytes, PathBuf::from(name))));
}
