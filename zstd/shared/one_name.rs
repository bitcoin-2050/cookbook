//! For the tests: programs that finish the same file at once, on a disk where a file has one name.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;
use std::sync::Barrier;
use std::thread;

const PROGRAMS: u8 = 4;
const ROUNDS: usize = 300;

/// One alone takes the name, with its own content, and the others are told. On a USB key, all of them said that it was done, and the disk kept the last one:
/// of two programs that made a pair of keys, one left its public key beside the secret one of the other.
pub fn one_alone_takes_the_name(rename: impl Fn(&Path, &Path) -> io::Result<()> + Sync) {
    let folder = std::env::temp_dir().join(format!("one-name-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("key");
    let start = Barrier::new(PROGRAMS.into());
    let take = |program: u8| {
        let own = folder.join(format!("{program}.own"));
        fs::write(&own, [program]).unwrap();
        start.wait();
        let renamed = rename(&own, &path);
        renamed.map(|()| program).map_err(|error| error.kind())
    };
    for _ in 0..ROUNDS {
        let said: Vec<Result<u8, ErrorKind>> = thread::scope(|scope| {
            let take = &take;
            let started: Vec<_> =
                (0..PROGRAMS).map(|program| scope.spawn(move || take(program))).collect();
            started.into_iter().map(|one| one.join().unwrap()).collect()
        });
        let winners: Vec<u8> = said.iter().filter_map(|one| one.ok()).collect();
        assert_eq!(fs::read(&path).unwrap(), winners, "{said:?}");
        let refused = said.iter().filter_map(|one| one.err());
        assert!(refused.into_iter().all(says_that_it_is_taken), "{said:?}");
        fs::remove_file(&path).unwrap();
    }
    // Nothing is left where there was nothing to rename.
    assert!(rename(&folder.join("not-there"), &path).is_err());
    assert!(!path.exists());
    fs::remove_dir_all(&folder).unwrap();
}

/// For an instant, while the winner takes the place of the empty file, Windows says that nobody may touch it.
fn says_that_it_is_taken(kind: ErrorKind) -> bool {
    kind == ErrorKind::AlreadyExists || cfg!(windows) && kind == ErrorKind::PermissionDenied
}
