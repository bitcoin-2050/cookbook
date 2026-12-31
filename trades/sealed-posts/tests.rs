use std::thread;

use demonstration::{Country, NAME, dossier, play};
use headquarters::PIECE_BYTES;

use super::*;

const DAMAGED: &str = "this card is damaged, or was not signed by this headquarters";

fn country() -> Country {
    Country::open().unwrap()
}

#[test]
fn passing_any_two_posts_may_be_lost() {
    let country = country();
    let content = dossier();
    let (card, _) = country.put_away(&content, 1).unwrap();
    let towns: Vec<String> = country.posts.iter().map(|(_, post)| post.name.clone()).collect();
    for first in 0..towns.len() {
        for second in first + 1..towns.len() {
            let left = |town: &str| town != towns[first] && town != towns[second];
            let headquarters = country.headquarters(left).unwrap();
            let back = country.bring_back(&card, &format!("back-{first}-{second}"), &headquarters);
            assert!(back.unwrap() == content, "without {} and {}", towns[first], towns[second]);
        }
    }
}

#[test]
fn passing_dossiers_of_every_size() {
    let country = country();
    let everybody = country.headquarters(|_| true).unwrap();
    let sizes = [0, 1, PIECE_BYTES - 1, PIECE_BYTES, PIECE_BYTES + 1, 2 * PIECE_BYTES];
    for (version, size) in (1..).zip(sizes) {
        let content = vec![7; size];
        let (card, _) = country.put_away(&content, version).unwrap();
        assert_eq!(card.pieces.len(), size.div_ceil(PIECE_BYTES));
        let back = country.bring_back(&card, &format!("back-{version}"), &everybody).unwrap();
        assert!(back == content, "{size}");
    }
}

/// Two of them, one started by a clock and one by hand, give the same post the same piece at the same moment.
#[test]
fn passing_two_mends_at_once_leave_every_piece_whole() {
    let country = country();
    let content = vec![7; 6 * PIECE_BYTES];
    let (card, signed) = country.put_away(&content, 1).unwrap();
    let everybody = country.headquarters(|_| true).unwrap();
    let public = country.public_key().unwrap();
    for turn in 0..10 {
        let (_, post) = &country.posts[turn % country.posts.len()];
        let pieces = (0..card.pieces.len()).map(|piece| country.piece_at(&post.name, 1, piece));
        for piece in pieces.filter(|piece| piece.exists()) {
            std::fs::write(piece, b"damaged").unwrap();
        }
        let mends = thread::scope(|scope| {
            let mend = || everybody.mend(&card, &signed, &public).map(|report| report.lines);
            [scope.spawn(mend), scope.spawn(mend)].map(|one| one.join().unwrap())
        });
        let refused = mends.iter().flatten().flatten().filter(|line| line.contains("says no"));
        assert_eq!(refused.count(), 0, "turn {turn}: {mends:?}");
        let after = everybody.check(&card).unwrap();
        assert_eq!(after.lines, Vec::<String>::new(), "turn {turn}, after {mends:?}");
    }
}

#[test]
fn passing_the_commands_of_the_page() {
    let country = country();
    let stage = &country.stage;
    let place = |name: &str| stage.at(name).display().to_string();
    let say = |words: &[&str]| {
        let words: Vec<OsString> = words.iter().map(OsString::from).collect();
        run(&words).map_err(|error| error.to_string())
    };
    let lines = country
        .posts
        .iter()
        .map(|(address, post)| format!("{address} {}\n", place(&format!("{}.public", post.name))));
    stage.put("posts.txt", lines.collect::<String>()).unwrap();
    stage.put("plan.pdf", dossier()).unwrap();
    let common = [place("safe"), place("hq.secret"), place("posts.txt")];
    let from = |verb: &str, rest: &[&str]| {
        let mut words = vec![verb];
        words.extend(common.iter().map(String::as_str));
        words.extend(rest);
        say(&words)
    };
    let (plan, card) = (place("plan.pdf"), place("plan.card"));
    let whole = "good copies of the rarest piece: 3";
    assert_eq!(from("put-away", &[NAME, "1", &plan, &card]).unwrap(), whole);
    assert_eq!(from("check", &[&card]).unwrap(), whole);
    // The same command again: the card is there, and nothing leaves.
    let there = from("put-away", &[NAME, "2", &plan, &card]).unwrap_err();
    assert!(there.contains("plan.card: there is a file of this name already"), "{there}");
    assert!(!country.piece_at("arras", 2, 0).exists());
    let found = from("find", &[NAME, &place("found.card")]).unwrap();
    assert_eq!(found, "north-plan, version 1, 2098152 bytes");
    let back = place("back.pdf");
    let answer = from("bring-back", &[&place("found.card"), &back]).unwrap();
    assert!(answer.ends_with("back.pdf: 2098152 bytes, as they were put away"), "{answer}");
    assert!(fs::read(&back).unwrap() == dossier());
    // Never over another file.
    assert!(from("bring-back", &[&card, &back]).is_err());
    fs::remove_file(country.piece_at("arras", 1, 0)).unwrap();
    let bad = from("check", &[&card]).unwrap_err();
    assert_eq!(bad, "arras: 1 of its 4 pieces lost or damaged\ngood copies of the rarest piece: 2");
    assert_eq!(from("mend", &[&card]).unwrap(), format!("arras: 1 piece made again\n{whole}"));
    // One post is silent: a script hears it, and the card is there for `mend`.
    let list = fs::read_to_string(stage.at("posts.txt")).unwrap();
    let arras = list.split(' ').next().unwrap();
    stage.put("posts.txt", list.replace(arras, "127.0.0.1:1")).unwrap();
    let second = place("second.card");
    let two = from("put-away", &[NAME, "2", &plan, &second]).unwrap_err();
    assert!(two.starts_with("arras: "), "{two}");
    let advice = "is written: `mend` makes the others once every post answers";
    assert!(two.ends_with(&format!("piece: 2\n{second} {advice}")), "{two}");
    stage.put("posts.txt", list).unwrap();
    assert_eq!(from("mend", &[&second]).unwrap(), format!("arras: 4 pieces made again\n{whole}"));
}

#[test]
fn breaking_a_card_that_the_headquarters_did_not_sign() {
    let country = country();
    let (card, signed) = country.put_away(&dossier(), 3).unwrap();
    let public = country.public_key().unwrap();
    let refused = |text: &str| Card::read(text, &public).unwrap_err();
    assert_eq!(refused(&signed.replace("north-plan 3", "north-plan 4")), DAMAGED);
    let digest = hex_of(&card.pieces[0]);
    assert_eq!(refused(&signed.replace(&digest, &hex_of(&card.pieces[1]))), DAMAGED);
    assert_eq!(refused(&signed[..signed.len() - 2]), DAMAGED);
    assert_eq!(refused(""), DAMAGED);
    let strangers = Country::open().unwrap();
    let (_, theirs) = strangers.put_away(&dossier(), 3).unwrap();
    assert_eq!(refused(&theirs), DAMAGED);
}

fn hex_of(digest: &[u8]) -> String {
    bitcoin2050_primitives::hex::encode(digest)
}

#[test]
fn breaking_pieces_that_a_post_changed() {
    let country = country();
    let content = dossier();
    let (card, _) = country.put_away(&content, 1).unwrap();
    // Piece 0 is at arras, brest and colmar: two of them give something else, in three ways.
    let good = fs::read(country.piece_at("arras", 1, 0)).unwrap();
    let another = fs::read(country.piece_at("brest", 1, 1)).unwrap();
    let everybody = country.headquarters(|_| true).unwrap();
    for (number, bad) in [another, good[..100].to_vec(), Vec::new()].iter().enumerate() {
        fs::write(country.piece_at("arras", 1, 0), bad).unwrap();
        fs::write(country.piece_at("brest", 1, 0), bad).unwrap();
        let back = country.bring_back(&card, &format!("back-{number}"), &everybody).unwrap();
        assert!(back == content);
    }
    fs::write(country.piece_at("colmar", 1, 0), b"").unwrap();
    let why = country.bring_back(&card, "never", &everybody).unwrap_err();
    assert!(why.ends_with("piece 0: no post has a good copy"), "{why}");
    assert!(!country.stage.at("never").exists());
}

#[test]
fn breaking_a_post_that_lies() {
    let country = country();
    let (card, _) = country.put_away(&dossier(), 1).unwrap();
    // The post of arras says what its pieces should be, and has none of them.
    let digests: Vec<String> = card.pieces.iter().map(|piece| hex_of(piece)).collect();
    let own_key = OwnKey::from_file(country.stage.at("arras.secret")).unwrap();
    let people = PeopleInFolder::new(country.stage.at("people")).unwrap();
    let door = Arc::new(Door::new(PURPOSE, own_key, people).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    thread::spawn(move || {
        serve(&listener, &door, move |_, headquarters| {
            let Ok(mut headquarters) = headquarters else { return };
            while let Ok((word, _)) = headquarters.hear_any() {
                let lines =
                    (0..).zip(&digests).map(|(piece, digest)| format!("{piece} {digest}\n"));
                let answer = if word == "have" { lines.collect() } else { "sorry".to_owned() };
                headquarters.say("has", answer.as_bytes()).ok();
                headquarters.say("end", b"").ok();
            }
        })
    });
    let caller = Caller::new(PURPOSE, OwnKey::from_file(country.stage.at("hq.secret")).unwrap());
    let posts = country.posts.iter().map(|(there, post)| {
        let address = if post.name == "arras" { &address } else { there };
        Address { address: address.clone(), post: post.clone() }
    });
    let report = Headquarters::new(caller, posts.collect(), &country.stage.at("safe"))
        .unwrap()
        .check(&card)
        .unwrap();
    assert_eq!(report.fewest_copies, 2);
    let [line] = &report.lines[..] else { panic!("{:?}", report.lines) };
    assert!(line.starts_with("arras: IT LIES, piece "), "{line}");
}

#[test]
fn breaking_who_may_ask_and_what() {
    let country = country();
    let (card, _) = country.put_away(&dossier(), 1).unwrap();
    new_key_files(country.stage.at("stranger")).unwrap();
    let stranger = OwnKey::from_file(country.stage.at("stranger.secret")).unwrap();
    let (address, arras) = &country.posts[0];
    let refused = Caller::new(PURPOSE, stranger).call(address, arras).err().unwrap();
    assert!(refused.to_string().contains("does not let us in"), "{refused}");
    // The headquarters itself cannot be made to read another file of the post.
    let own_key = || OwnKey::from_file(country.stage.at("hq.secret")).unwrap();
    let mut line = Caller::new(PURPOSE, own_key()).call(address, arras).unwrap();
    country.stage.put("outside.1/000000.piece", "a file of the post that is no piece").unwrap();
    let mut refusal = |label: &str| post::ask(&mut line, "give", label).unwrap_err().to_string();
    for name in ["../outside", "a/b", ""] {
        let why = refusal(&format!("{name} 1 0"));
        let expected = format!("{name:?}: a dossier is named with letters, digits, - and _");
        assert!(why.ends_with(&expected), "{why}");
    }
    assert!(refusal("north-plan").ends_with("this is no name of a dossier"));
    assert!(refusal("north-plan 1 x").ends_with("a number is damaged"));
    assert!(refusal("north-plan 1 99").ends_with("it is not here"));
    assert_eq!(
        post::ask(&mut line, "give", &format!("{} 0", card.label())).unwrap().len(),
        PIECE_BYTES + 16
    );
    let two: Vec<Address> = Vec::new();
    let why = Headquarters::new(Caller::new(PURPOSE, own_key()), two, &country.stage.at("safe"))
        .err()
        .unwrap();
    assert_eq!(why, "3 posts at least: each piece is at 3 of them");
}

#[test]
fn breaking_the_wrong_safe_opens_nothing() {
    let country = country();
    let (card, _) = country.put_away(&dossier(), 1).unwrap();
    let everybody = country.headquarters(|_| true).unwrap();
    let file = country.stage.at("never");
    let why = everybody.bring_back(&card, &[7; KEY_BYTES], &file).unwrap_err();
    assert!(why.ends_with("this is not the key of this dossier"), "{why}");
    assert!(!file.exists());
}

#[test]
fn neutral_a_check_changes_nothing_and_a_mend_of_nothing_too() {
    let country = country();
    let (card, signed) = country.put_away(&dossier(), 1).unwrap();
    let everybody = country.headquarters(|_| true).unwrap();
    let before = fs::read(country.piece_at("dijon", 1, 2)).unwrap();
    let whole = || Report { fewest_copies: 3, ..Report::default() };
    assert_eq!(everybody.check(&card), Ok(whole()));
    let public = country.public_key().unwrap();
    assert_eq!(everybody.mend(&card, &signed, &public), Ok(whole()));
    assert_eq!(fs::read(country.piece_at("dijon", 1, 2)).unwrap(), before);
}

#[test]
fn inverse_a_post_that_was_down_is_completed_later() {
    let country = country();
    let file = country.stage.put("dossier", dossier()).unwrap();
    let (sealing, signing) = country.keys().unwrap();
    let without_foix = country.headquarters(|town| town != "foix").unwrap();
    let (signed, report) = without_foix.put_away(&file, (NAME, 1), &sealing, &signing).unwrap();
    assert_eq!((report.fewest_copies, report.lines.len()), (2, 1));
    let card = Card::read(&signed, &country.public_key().unwrap()).unwrap();
    let mended = country
        .headquarters(|_| true)
        .unwrap()
        .mend(&card, &signed, &country.public_key().unwrap())
        .unwrap();
    assert_eq!(mended.mended, ["foix: 3 pieces made again"]);
    assert!(mended.is_whole(), "{mended:?}");
    assert_eq!(mended.fewest_copies, 3);
    assert!(country.stage.at("at-foix/north-plan.1/card").exists());
    let nobody = country.headquarters(|_| false).unwrap();
    let why = nobody.put_away(&file, (NAME, 2), &sealing, &signing).unwrap_err();
    assert!(why.starts_with("some pieces are nowhere: too few posts answer"), "{why}");
}

/// Another dossier under a number that is taken: the pieces of the first one were written over at every post, and no card brought it back.
#[test]
fn breaking_a_number_that_is_taken_keeps_the_dossier_that_has_it() {
    let country = country();
    let (card, _) = country.put_away(&dossier(), 1).unwrap();
    // One post that has it is enough: the others have lost it, or were down that day.
    for (_, post) in country.posts.iter().filter(|(_, post)| post.name != "foix") {
        fs::remove_file(country.stage.at(&format!("at-{}/{NAME}.1/card", post.name))).unwrap();
    }
    let taken = country.put_away(b"another dossier", 1).unwrap_err();
    let advice = "`find` gives its card back, and a new version takes the next number";
    assert_eq!(taken, format!("foix has {NAME} 1 already: {advice}"));
    let everybody = country.headquarters(|_| true).unwrap();
    assert!(country.bring_back(&card, "back", &everybody).unwrap() == dossier());
    country.put_away(b"another dossier", 2).unwrap();
}

/// Three posts are silent while another dossier leaves under a number that they have, and nobody can say so. `mend`, the day after, wrote over the first one.
#[test]
fn breaking_a_mend_writes_over_no_other_dossier() {
    let country = country();
    let (first, _) = country.put_away(&dossier(), 1).unwrap();
    for town in ["arras", "brest"] {
        fs::remove_dir_all(country.stage.at(&format!("at-{town}/{NAME}.1"))).unwrap();
    }
    let (sealing, signing) = country.keys().unwrap();
    let two = country.headquarters(|town| town == "arras" || town == "brest").unwrap();
    let small = country.stage.put("small", b"another dossier").unwrap();
    let (signed, report) = two.put_away(&small, (NAME, 1), &sealing, &signing).unwrap();
    assert_eq!(report.fewest_copies, 2);

    let public = country.public_key().unwrap();
    let second = Card::read(&signed, &public).unwrap();
    let everybody = country.headquarters(|_| true).unwrap();
    let mended = everybody.mend(&second, &signed, &public).unwrap();
    assert!(!mended.is_whole() && mended.mended.is_empty(), "{mended:?}");
    let advice = "and keeps it: put this one away again under the next number";
    let kept = |town: &str| format!("{town}: it has another dossier under {NAME} 1, {advice}");
    assert_eq!(mended.lines, ["colmar", "dijon", "evreux", "foix"].map(kept));
    assert!(country.bring_back(&first, "first", &everybody).unwrap() == dossier());
    assert!(country.bring_back(&second, "second", &everybody).unwrap() == b"another dossier");
}

/// Version 2 left while two posts of six answered, and failed. Its card stayed there: the same command was refused, and after a fire `find` gave this card, of a
/// dossier that is nowhere, while version 1 was whole at every post.
#[test]
fn breaking_a_departure_that_failed_hides_no_whole_dossier() {
    let country = country();
    country.put_away(&dossier(), 1).unwrap();
    let file = country.stage.put("second", vec![7; 6 * PIECE_BYTES]).unwrap();
    let (sealing, signing) = country.keys().unwrap();
    let two = country.headquarters(|town| town == "arras" || town == "brest").unwrap();
    let nowhere = two.put_away(&file, (NAME, 2), &sealing, &signing).unwrap_err();
    assert!(nowhere.starts_with("some pieces are nowhere"), "{nowhere}");
    let everybody = country.headquarters(|_| true).unwrap();
    let public = country.public_key().unwrap();
    let found = everybody.find_card(NAME, &public).unwrap();
    assert_eq!(found.card.version, 1);
    assert!(country.bring_back(&found.card, "first", &everybody).unwrap() == dossier());
    // The same command again, once they all answer.
    let (_, report) = everybody.put_away(&file, (NAME, 2), &sealing, &signing).unwrap();
    assert!(report.is_whole(), "{report:?}");
    assert_eq!(everybody.find_card(NAME, &public).unwrap().card.version, 2);
}

/// Two dossiers left under one number at the same moment: their pieces were mixed, and each was told of three good copies.
#[test]
fn breaking_two_dossiers_that_leave_at_once_are_not_mixed() {
    let country = country();
    let (sealing, signing) = country.keys().unwrap();
    let [one, other] =
        [country.headquarters(|_| true), country.headquarters(|_| true)].map(Result::unwrap);
    let put =
        |letter: u8| country.stage.put(&format!("file-{letter}"), vec![letter; 5 * PIECE_BYTES]);
    let files = (*b"ab").map(|letter| put(letter).unwrap());
    let public = country.public_key().unwrap();
    for version in 1..=5 {
        let (sealing, signing) = (&sealing, &signing);
        let both = thread::scope(|scope| {
            let both = [(&one, &files[0]), (&other, &files[1])].map(|(headquarters, file)| {
                scope.spawn(move || headquarters.put_away(file, (NAME, version), sealing, signing))
            });
            both.map(|one| one.join().unwrap())
        });
        let mut whole = 0;
        for (place, outcome) in both.into_iter().enumerate() {
            match outcome {
                Ok((signed, report)) => {
                    assert!(report.is_whole(), "{report:?}");
                    let card = Card::read(&signed, &public).unwrap();
                    let back = country.bring_back(&card, &format!("back-{version}-{place}"), &one);
                    assert!(back.unwrap() == fs::read(&files[place]).unwrap());
                    whole += 1;
                }
                Err(why) => assert!(
                    why.contains("another dossier leaves now") || why.contains("already: `find`"),
                    "{why}"
                ),
            }
        }
        assert_eq!(whole, 1, "version {version}");
    }
}

/// The night of the fire, the line is down: "no post has a good copy" alone said that the dossier was lost.
#[test]
fn breaking_posts_that_do_not_answer_are_named_when_nothing_comes_back() {
    let country = country();
    let (card, _) = country.put_away(&dossier(), 1).unwrap();
    let nobody = country.headquarters(|_| false).unwrap();
    let why = country.bring_back(&card, "never", &nobody).unwrap_err();
    assert!(why.contains("piece 0: no post has a good copy; arras: "), "{why}");
    assert!(why.contains("; foix: "), "{why}");
}

/// The line fell before the card: nobody has a card of this dossier, and the same command is given again.
#[test]
fn neutral_a_dossier_whose_departure_was_cut_leaves_again() {
    let country = country();
    country.put_away(&dossier(), 1).unwrap();
    for (_, post) in &country.posts {
        fs::remove_file(country.stage.at(&format!("at-{}/{NAME}.1/card", post.name))).unwrap();
    }
    let (card, _) = country.put_away(b"a shorter one", 1).unwrap();
    let everybody = country.headquarters(|_| true).unwrap();
    assert!(country.bring_back(&card, "back", &everybody).unwrap() == b"a shorter one");
}

#[test]
fn derived_the_same_dossier_is_never_sealed_twice_in_the_same_way() {
    let country = country();
    let (first, _) = country.put_away(&dossier(), 1).unwrap();
    // The same name, the same version, the same words: whoever compares what a post had with what it has learns nothing.
    for (_, post) in &country.posts {
        fs::remove_dir_all(country.stage.at(&format!("at-{}/{NAME}.1", post.name))).unwrap();
    }
    let (second, _) = country.put_away(&dossier(), 1).unwrap();
    assert!(first.pieces.iter().all(|piece| !second.pieces.contains(piece)));
    let pieces: std::collections::BTreeSet<_> = second.pieces.iter().collect();
    assert_eq!(pieces.len(), second.pieces.len());
}

#[test]
fn derived_the_newest_card_wins_and_the_name_must_be_the_same() {
    let country = country();
    for version in [2, 10, 9] {
        country.put_away(&dossier()[..500], version).unwrap();
    }
    let everybody = country.headquarters(|_| true).unwrap();
    let public = country.public_key().unwrap();
    assert_eq!(everybody.find_card(NAME, &public).unwrap().card.version, 10);
    // One post alone is left with the last version, and the others give an older one.
    for (_, post) in country.posts.iter().filter(|(_, post)| post.name != "arras") {
        fs::remove_dir_all(country.stage.at(&format!("at-{}/{NAME}.10", post.name))).unwrap();
    }
    assert_eq!(everybody.find_card(NAME, &public).unwrap().card.version, 10);
    let why = everybody.find_card("north", &public).map(|found| found.signed).unwrap_err();
    assert_eq!(why, "no post has a card of north");
}

/// The one post that has the newest card is silent, or its card is damaged: the older one comes back, and never without a word.
#[test]
fn breaking_a_newer_card_that_cannot_be_had_is_told() {
    let country = country();
    for version in [1, 2] {
        country.put_away(&dossier()[..500], version).unwrap();
    }
    for (_, post) in country.posts.iter().filter(|(_, post)| post.name != "arras") {
        fs::remove_dir_all(country.stage.at(&format!("at-{}/{NAME}.2", post.name))).unwrap();
    }
    let public = country.public_key().unwrap();
    let without_arras = country.headquarters(|name| name != "arras").unwrap();
    let found = without_arras.find_card(NAME, &public).unwrap();
    assert_eq!((found.card.version, found.lines.len()), (1, 1));
    assert!(found.lines[0].starts_with("arras: "), "{}", found.lines[0]);
    fs::write(country.stage.at(&format!("at-arras/{NAME}.2/card")), "nothing").unwrap();
    let found = country.headquarters(|_| true).unwrap().find_card(NAME, &public).unwrap();
    assert_eq!(found.card.version, 1);
    assert_eq!(
        found.lines,
        [format!(
            "arras: its card {NAME} 2: this card is damaged, or was not signed by this headquarters"
        )]
    );
}

#[test]
fn derived_the_demonstration_says_what_the_page_shows() {
    let said = play().unwrap().join("\n");
    let page = include_str!("../README.md").replace("\r\n", "\n");
    assert!(page.contains(&said), "{said}");
}
