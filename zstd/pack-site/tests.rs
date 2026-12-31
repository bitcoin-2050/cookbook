use std::fs::{self, File};
use std::io::Write as _;
#[cfg(unix)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, SystemTime};

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_zstd::{CompressionLevel, DecoderLimits, EncoderOptions, compress, decompress};

use super::*;
use test_folder::{TestFolder, refusal};

#[path = "../shared/test_folder.rs"]
mod test_folder;

struct Site(TestFolder);

impl Site {
    fn new(test: &str) -> Self {
        let site = Self(TestFolder::new(&format!("site-{test}")));
        site.write("index.html", &page("home"));
        site.write("blog/first.html", &page("first"));
        site.write("logo.png", b"\x89PNG and what follows");
        site
    }

    fn write(&self, name: &str, content: &[u8]) {
        self.0.write(name, content);
    }

    fn pack(&self) -> Report {
        pack_site(&self.0).unwrap()
    }

    fn opened(&self, name: &str) -> Vec<u8> {
        let packed = fs::read(self.0.join(name)).unwrap();
        decompress(&packed, &DecoderLimits::for_output(1 << 20), None).unwrap()
    }

    fn names(&self) -> Vec<String> {
        self.0.names()
    }

    fn change_and_keep_the_date(&self, name: &str, content: &[u8]) {
        let date = fs::metadata(self.0.join(name)).unwrap().modified().unwrap();
        self.write(name, content);
        let file = File::options().write(true).open(self.0.join(name)).unwrap();
        file.set_modified(date).unwrap();
    }
}

fn page(name: &str) -> Vec<u8> {
    format!("<h1>{name}</h1>{}", "<li>one more line of the page</li>".repeat(300)).into_bytes()
}

#[test]
fn passing_each_page_has_its_packed_copy_beside_it() {
    let site = Site::new("passing");
    let report = site.pack();
    assert_eq!((report.files, report.written, report.removed), (2, 2, 0));
    assert!(report.sent_bytes < report.bytes / 20, "{report:?}");
    assert_eq!(site.opened("index.html.zst"), page("home"));
    assert_eq!(site.opened("blog/first.html.zst"), page("first"));
}

/// A page taken off the site must not be shown from its packed copy.
#[test]
fn breaking_the_copy_of_a_page_that_is_gone_goes_too() {
    let site = Site::new("breaking");
    site.pack();
    fs::remove_file(site.0.join("blog/first.html")).unwrap();
    site.write("notes.tar.zst", b"an archive of yours, for download");
    assert_eq!(site.pack().removed, 1);
    let left = ["blog", "index.html", "index.html.zst", "logo.png", "notes.tar.zst"];
    let own_files = [".pack-site", ".pack-site.lock"];
    assert_eq!(site.names(), [&own_files[..], &left].concat());
}

/// `price.html` was a page, and leads to `price-2027.html` now. Its copy stayed: the browsers that open zstd saw the old prices for ever.
#[cfg(unix)]
#[test]
fn breaking_a_page_that_becomes_a_link_does_not_leave_its_old_copy() {
    use std::os::unix::fs::symlink;
    let site = Site::new("link");
    site.write("price.html", &page("10 euros"));
    site.pack();
    let place = site.0.join("price.html");
    fs::remove_file(&place).unwrap();
    site.write("price-2027.html", &page("99 euros"));
    symlink("price-2027.html", &place).unwrap();
    assert_eq!(site.pack().removed, 1);
    assert!(!site.0.join("price.html.zst").exists());
    assert_eq!(site.opened("price-2027.html.zst"), page("99 euros"));

    // A page again.
    fs::remove_file(&place).unwrap();
    site.write("price.html", &page("100 euros"));
    let report = site.pack();
    assert_eq!((report.written, report.errors), (1, Vec::new()));
    assert_eq!(site.opened("price.html.zst"), page("100 euros"));
    // A folder of this name is no page either.
    fs::remove_file(&place).unwrap();
    fs::create_dir(&place).unwrap();
    assert_eq!(site.pack().removed, 1);
    // The folder has another name on the same day: the copy is not where we had written it.
    fs::rename(site.0.join("blog"), site.0.join("news")).unwrap();
    fs::remove_file(site.0.join("news/first.html")).unwrap();
    symlink("../index.html", site.0.join("news/first.html")).unwrap();
    assert_eq!(site.pack().removed, 1);
    assert!(!site.0.join("news/first.html.zst").exists());
}

/// The folder of the site is elsewhere now, behind a link: we do not go in any more, and the copies that we had made there would stay as they are.
#[cfg(unix)]
#[test]
fn breaking_a_folder_that_becomes_a_link_does_not_leave_its_old_copies() {
    use std::os::unix::fs::symlink;
    let both = TestFolder::new("moved-site");
    let (site, elsewhere) = (both.join("site"), both.join("elsewhere"));
    both.write("site/blog/first.html", &page("first"));
    both.write("site/index.html", &page("home"));
    pack_site(&site).unwrap();
    fs::rename(site.join("blog"), &elsewhere).unwrap();
    symlink(&elsewhere, site.join("blog")).unwrap();
    assert_eq!(pack_site(&site).unwrap().removed, 1);
    assert!(!elsewhere.join("first.html.zst").exists());
    assert!(elsewhere.join("first.html").exists() && site.join("index.html.zst").exists());
}

/// Somebody broke into the site, and the administrator's round reads their list.
#[test]
fn breaking_the_list_leads_to_no_other_file() {
    let both = TestFolder::new("site-false-list");
    both.write("site/index.html", &page("home"));
    let theirs = both.write("passwd", b"root:x:0:0");
    let page_elsewhere = both.write("other/page.html.zst", b"root:x:0:0");
    let kept = both.write("site/notes.zst", b"root:x:0:0");
    let hash = hex::encode(&Sha256::digest(b"root:x:0:0"));
    let places = ["../passwd", "../other/page.html.zst", "notes.zst", &theirs.to_string_lossy()];
    let list: String = places.iter().map(|place| format!("{hash} {place}\n")).collect();
    both.write("site/.pack-site", list.as_bytes());
    let report = pack_site(&both.join("site")).unwrap();
    assert_eq!((report.removed, report.errors), (0, Vec::new()));
    assert!([theirs, page_elsewhere, kept].iter().all(|file| file.exists()));
}

/// A visitor who broke into the site puts a link under the name of our list. The round of the administrator wrote its lines in the file of their choice.
#[cfg(unix)]
#[test]
fn breaking_a_link_in_the_place_of_the_list_leads_nowhere() {
    use std::os::unix::fs::symlink;
    for name in [".pack-site", ".pack-site.lock"] {
        let both = TestFolder::new(&format!("site-link-of{name}"));
        both.write("site/index.html", &page("home"));
        let theirs = both.write("passwd", b"root:x:0:0\n");
        symlink(&theirs, both.join("site").join(name)).unwrap();
        let refused = refusal(pack_site(&both.join("site")));
        assert!(
            refused.ends_with(": a link, or a folder, is in the place of our file"),
            "{refused}"
        );
        assert!(refused.contains(&format!("{name}: ")), "{refused}");
        assert_eq!(fs::read(theirs).unwrap(), b"root:x:0:0\n");
    }
}

/// The disk is full, or the copy may not be written: the old one would be shown in the place of the new page.
#[cfg(unix)]
#[test]
fn breaking_a_copy_that_cannot_be_written_leaves_no_old_one() {
    let site = Site::new("full");
    // A name so long that the copy has one, and that what we write beside it, longer, has none.
    let name = format!("{}.html", "a".repeat(240));
    site.write(&name, &page("old"));
    let copy = site.0.join(format!("{name}.zst"));
    let level = CompressionLevel::new(19).unwrap();
    let packed = compress(&page("old"), &EncoderOptions::new(level));
    fs::write(&copy, &packed).unwrap();
    let line = format!("{} {name}.zst\n", hex::encode(&Sha256::digest(&packed)));
    site.write(".pack-site", line.as_bytes());
    site.write(&name, &page("new"));
    let report = site.pack();
    assert_eq!(report.errors.len(), 1, "{report:?}");
    assert!(!copy.exists());
}

/// The list was emptied, then written again. A round stopped in between forgot its own copies, and the site showed the old pages for ever.
#[cfg(unix)]
#[test]
fn breaking_the_list_of_our_copies_is_whole_at_every_moment() {
    const PAGES: usize = 20;
    let site = Site::new("list");
    let write_pages = |version: usize| {
        (0..PAGES).for_each(|number| {
            site.write(&format!("{number}.html"), &page(&format!("{number}, version {version}")));
        });
    };
    write_pages(0);
    site.pack();
    let list = site.0.join(".pack-site");
    let is_over = AtomicBool::new(false);
    let fewest = thread::scope(|scope| {
        let watcher = scope.spawn(|| {
            let mut fewest = usize::MAX;
            while !is_over.load(Ordering::Relaxed) {
                fewest = fewest.min(fs::read_to_string(&list).unwrap().lines().count());
            }
            fewest
        });
        for version in 1..=3 {
            write_pages(version);
            assert_eq!(site.pack().written, PAGES);
        }
        is_over.store(true, Ordering::Relaxed);
        watcher.join().unwrap()
    });
    // Those of the two pages that every site here has are in it too.
    assert!(fewest >= PAGES + 2, "{fewest} names");
}

/// Stopped while it adds a name: the next one went on the same line, and was lost with it.
#[test]
fn breaking_a_round_stopped_in_the_middle_of_a_name_loses_no_other() {
    let site = Site::new("half-a-name");
    // As long as one page has an error, the list only grows.
    site.write("sample.json", b"[1]");
    site.write("sample.json.zst", b"a file of theirs");
    for version in ["first", "second", "third"] {
        site.write("index.html", &page(version));
        assert_eq!(site.pack().errors.len(), 1, "{version}");
        assert_eq!(site.opened("index.html.zst"), page(version));
        let mut list = fs::read(site.0.join(".pack-site")).unwrap();
        list.extend(b"0123456789");
        site.write(".pack-site", &list);
    }
}

/// A site offers `data.json.zst` and has no `data.json`. Even made by the same hands, at the same level: this program did not write it.
#[test]
fn breaking_what_people_download_is_never_touched() {
    let site = Site::new("download");
    let level = CompressionLevel::new(19).unwrap();
    let download = compress(&page("data"), &EncoderOptions::new(level));
    site.write("data.json.zst", &download);
    site.write("sample.json", b"[1]");
    site.write("sample.json.zst", &download);
    // It opens to the page beside it, and is theirs all the same.
    site.write("same.json", &page("data"));
    site.write("same.json.zst", &download);
    for _ in 0..2 {
        let report = site.pack();
        let place = |name: &str| site.0.join(name).display().to_string();
        assert_eq!(report.notes, [format!("{}: not made here, it stays", place("data.json.zst"))]);
        let why = "sample.json.zst is not a copy of it, and was not made here. Give one of them another name";
        assert_eq!(report.errors, [format!("{}: {why}", place("sample.json"))]);
        for name in ["data.json.zst", "sample.json.zst", "same.json.zst"] {
            assert!(fs::read(site.0.join(name)).unwrap() == download, "{name}");
        }
    }
    fs::remove_file(site.0.join("same.json")).unwrap();
    assert_eq!(site.pack().removed, 0);
}

/// The page is gone, and somebody has put a file of their own under the name of its copy.
#[test]
fn breaking_the_name_of_a_copy_does_not_make_it_ours() {
    let site = Site::new("replaced");
    site.pack();
    fs::remove_file(site.0.join("index.html")).unwrap();
    site.write("index.html.zst", b"a file of theirs");
    assert_eq!(site.pack().removed, 0);
    assert_eq!(fs::read(site.0.join("index.html.zst")).unwrap(), b"a file of theirs");
}

/// A program that publishes sites may give the same date to every file. The visitors who open zstd would have the old page for ever.
#[test]
fn breaking_a_page_that_changed_and_kept_its_date_is_packed_again() {
    let site = Site::new("same-date");
    site.pack();
    site.change_and_keep_the_date("index.html", &page("HOME"));
    assert_eq!(site.pack().written, 1);
    assert_eq!(site.opened("index.html.zst"), page("HOME"));
}

/// The server says that the packed pages are in UTF-8: an old one would become unreadable, for those who open zstd alone.
/// The site was packed while a page came by FTP: visitors had the first half of it until the next round.
#[test]
fn breaking_a_page_that_is_still_arriving_is_not_packed_in_half() {
    let site = Site::new("arriving");
    site.pack();
    let (whole, path) = (page("news"), site.0.join("index.html"));
    let mut file = File::create(&path).unwrap();
    let half = whole.len() / 2;
    file.write_all(&whole[..half]).unwrap();
    let report = thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(400));
            file.write_all(&whole[half..]).unwrap();
        });
        site.pack()
    });
    let still = format!("{}: it is still arriving, and is sent as it is until", path.display());
    assert!(report.notes.iter().any(|note| note.starts_with(&still)), "{:?}", report.notes);
    // Nor does anybody get the page of yesterday.
    assert!(!site.0.join("index.html.zst").exists());
    site.pack();
    assert!(site.opened("index.html.zst") == whole);
}

#[test]
fn neutral_an_old_page_in_other_letters_is_sent_as_it_was() {
    let site = Site::new("letters");
    site.pack();
    let old_page = [b"<meta charset=latin1>\xe9t\xe9".as_slice(), &page("old")].concat();
    site.write("index.html", &old_page);
    let report = site.pack();
    let place = site.0.join("index.html");
    assert_eq!(report.notes, [format!("{}: not in UTF-8, it is sent as it is", place.display())]);
    assert!(!site.0.join("index.html.zst").exists());
    assert!(report.errors.is_empty());
}

#[test]
fn breaking_a_folder_that_is_not_there_is_named() {
    let site = Site::new("absent");
    let error = refusal(pack_site(&site.0.join("shop")));
    assert!(error.contains("shop: "), "{error}");
}

/// A page that only the administrator reads, in the middle of the others.
#[cfg(unix)]
#[test]
fn breaking_a_page_that_cannot_be_read_does_not_stop_the_others() {
    use std::os::unix::fs::PermissionsExt;
    let site = Site::new("rights");
    let private = site.0.join("index.html");
    fs::set_permissions(&private, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&private).is_ok() {
        return; // the administrator reads everything
    }
    let pack_without_the_right = || {
        fs::set_permissions(&private, fs::Permissions::from_mode(0o000)).unwrap();
        let report = site.pack();
        fs::set_permissions(&private, fs::Permissions::from_mode(0o600)).unwrap();
        report
    };
    let report = pack_without_the_right();
    assert!(report.errors[0].starts_with(&private.display().to_string()), "{:?}", report.errors);
    assert_eq!((report.errors.len(), report.written), (1, 1));

    // What was made before is still known as ours.
    fs::remove_file(site.0.join("blog/first.html")).unwrap();
    assert_eq!(site.pack().removed, 1);
    let copy = fs::metadata(site.0.join("index.html.zst")).unwrap();
    assert_eq!(copy.permissions().mode() & 0o777, 0o600);
    // The page may be the same: its copy stays, and the error is told.
    let report = pack_without_the_right();
    assert_eq!((report.errors.len(), report.removed), (1, 0));
    assert_eq!(site.opened("index.html.zst"), page("home"));
}

#[test]
fn neutral_what_has_not_changed_is_not_written_again() {
    let site = Site::new("neutral");
    let first = site.pack();
    let second = site.pack();
    assert_eq!(second, Report { written: 0, ..first });
}

#[test]
fn inverse_a_page_that_changed_is_packed_again() {
    let site = Site::new("inverse");
    site.pack();
    site.write("index.html", &page("new"));
    // Whatever the clock says: a page put back from a backup is older than its copy.
    let long_ago = SystemTime::now() - Duration::from_secs(86_400);
    let file = File::options().write(true).open(site.0.join("index.html")).unwrap();
    file.set_modified(long_ago).unwrap();
    assert_eq!(site.pack().written, 1);
    assert_eq!(site.opened("index.html.zst"), page("new"));
}

/// `export.json.zst` was announced as a compressed page: a browser opened it, and saved something else under this name.
#[test]
fn derived_our_files_leave_alone_what_people_download() {
    let apache = include_str!(".htaccess");
    let headers: Vec<&str> =
        apache.lines().filter(|line| line.contains("Content-Encoding")).collect();
    // Known by the request that led there, and not by the name.
    assert_eq!(headers, ["Header set Content-Encoding zstd env=REDIRECT_packed"]);
    let nginx = include_str!("nginx/zstd-files.conf");
    let locations: Vec<&str> = nginx.lines().filter(|line| line.starts_with("location")).collect();
    assert_eq!(locations, [r"location ~ \.(css|html|js|json|map|mjs|svg|txt|wasm|xml)$ {"]);
}

/// `100%.html` gave 400 to the browsers that open zstd, and `a%20b.html` gave another page: Apache decodes the address of the copy a second time.
#[test]
fn derived_apache_never_decodes_the_name_of_a_page_twice() {
    let apache = include_str!(".htaccess");
    let (conditions, _) = apache.split_once("%{REQUEST_URI}.zst").unwrap();
    assert!(conditions.contains("\nRewriteCond %{REQUEST_URI} ![%#?]\n"), "{conditions}");
}

#[test]
fn derived_a_page_that_would_grow_has_no_copy() {
    let site = Site::new("derived");
    site.pack();
    site.write("index.html", b"<p>hi</p>");
    let report = site.pack();
    assert!(!site.0.join("index.html.zst").exists());
    assert!(report.sent_bytes < report.bytes);
    assert!(!site.names().iter().any(|name| name.ends_with("unfinished")));
}
