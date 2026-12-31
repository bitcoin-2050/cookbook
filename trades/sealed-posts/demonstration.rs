//! Six posts, a dossier, then a fire, a theft, a disk that loses bits, and a post in the hands of somebody else.

use std::fs;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, Person, new_key_files, serve,
};
use bitcoin2050_shrincs::SecretKey;

use crate::card::Card;
use crate::headquarters::{Address, Headquarters, KEY_BYTES, PIECE_BYTES};
use crate::keys::{read_public_key, read_secret_key, structure_of_keys};
use crate::post::{PURPOSE, Post};
use crate::stage::Stage;
use crate::{make_safe, read_sealing_key, told};

pub const NAME: &str = "north-plan";
const TOWNS: [&str; 6] = ["arras", "brest", "colmar", "dijon", "evreux", "foix"];

/// The headquarters and its six posts, each in a folder.
pub struct Country {
    pub stage: Stage,
    pub posts: Vec<(String, Person)>,
}

impl Country {
    pub fn open() -> Result<Self, String> {
        let opened = || -> Result<Self, Box<dyn std::error::Error>> {
            let stage = Stage::new("sealed-posts")?;
            fs::create_dir_all(stage.at("people"))?;
            new_key_files(stage.at("hq"))?;
            fs::copy(stage.at("hq.public"), stage.at("people/hq.public"))?;
            make_safe(&stage.at("safe"))?;
            let mut posts = Vec::new();
            for town in TOWNS {
                let person = new_key_files(stage.at(town))?;
                let own_key = OwnKey::from_file(stage.at(&format!("{town}.secret")))?;
                let door = Door::new(PURPOSE, own_key, PeopleInFolder::new(stage.at("people"))?)?;
                let listener = TcpListener::bind("127.0.0.1:0")?;
                let address = listener.local_addr()?.to_string();
                let post = Post::open(&stage.at(&format!("at-{town}")))?;
                thread::spawn(move || {
                    serve(&listener, &Arc::new(door), move |_, headquarters| {
                        headquarters.and_then(|mut one| post.answer(&mut one)).ok();
                    })
                });
                posts.push((address, Person { name: town.to_owned(), ..person }));
            }
            Ok(Self { stage, posts })
        };
        opened().map_err(|error| error.to_string())
    }

    /// The headquarters, that calls the posts of these towns and finds nobody at the others.
    pub fn headquarters(&self, is_there: impl Fn(&str) -> bool) -> Result<Headquarters, String> {
        const NOBODY: &str = "127.0.0.1:9";
        let own_key = OwnKey::from_file(self.stage.at("hq.secret"));
        let caller = Caller::new(PURPOSE, own_key.map_err(|error| error.to_string())?);
        let posts = self.posts.iter().map(|(address, post)| {
            let address = if is_there(&post.name) { address } else { NOBODY };
            Address { address: address.to_owned(), post: post.clone() }
        });
        Headquarters::new(caller, posts.collect(), &self.stage.at("safe"))
    }

    pub fn keys(&self) -> Result<([u8; KEY_BYTES], SecretKey), String> {
        let safe = self.stage.at("safe");
        let structure = structure_of_keys().map_err(|error| error.to_string())?;
        Ok((read_sealing_key(&safe)?, read_secret_key(&safe.join("signing.secret"), structure)?))
    }

    /// Puts a dossier away in its first version, or in the next ones.
    pub fn put_away(&self, content: &[u8], version: u32) -> Result<(Card, String), String> {
        let file = self.stage.put("dossier", content)?;
        let (sealing, signing) = self.keys()?;
        let everybody = self.headquarters(|_| true)?;
        let (signed, _) = everybody.put_away(&file, (NAME, version), &sealing, &signing)?;
        Ok((Card::read(&signed, &self.public_key()?)?, signed))
    }

    pub fn public_key(&self) -> Result<Vec<u8>, String> {
        Ok(read_public_key(&self.stage.at("safe/signing.public"))?.to_vec())
    }

    /// The file of a piece at a post.
    pub fn piece_at(&self, town: &str, version: u32, piece: usize) -> PathBuf {
        self.stage.at(&format!("at-{town}/{NAME}.{version}/{piece:06}.piece"))
    }

    pub fn bring_back(
        &self,
        card: &Card,
        name: &str,
        headquarters: &Headquarters,
    ) -> Result<Vec<u8>, String> {
        let file = self.stage.at(name);
        headquarters.bring_back(card, &self.keys()?.0, &file)?;
        fs::read(&file).map_err(|error| error.to_string())
    }
}

/// Two megabytes and some: nine pieces, the last one shorter.
pub fn dossier() -> Vec<u8> {
    let line = b"section 4: the bridge of Marnay holds eleven tonnes until the first of May\n";
    line.iter().copied().cycle().take(8 * PIECE_BYTES + 1_000).collect()
}

pub fn play() -> Result<Vec<String>, String> {
    let country = Country::open()?;
    let content = dossier();
    country.put_away(b"the plan of last year, that everybody has read since", 1)?;
    let (card, signed) = country.put_away(&content, 2)?;
    let everybody = country.headquarters(|_| true)?;
    let mut said = Vec::new();
    let mut show = |what: &str, outcome: String| {
        said.push(format!("{what}\n    {}", outcome.replace('\n', "\n    ")));
    };
    show("a dossier of 2 MB is at six posts:", told(&everybody.check(&card)?));

    let piece = fs::read(country.piece_at("brest", 2, 0)).map_err(|error| error.to_string())?;
    let is_read = piece.windows(6).any(|letters| letters == b"bridge");
    show(
        "brest is taken, and its disk is read:",
        if is_read { "THE BRIDGE OF MARNAY" } else { "noise" }.to_owned(),
    );

    let two_are_gone = country.headquarters(|town| !["brest", "colmar"].contains(&town))?;
    let back = country.bring_back(&card, "back", &two_are_gone)?;
    show(
        "brest and colmar are gone:",
        format!("the dossier comes back, {} bytes, the same: {}", back.len(), back == content),
    );

    let damage = |town: &str, piece: usize, change: &dyn Fn(&mut Vec<u8>)| -> Result<(), String> {
        let path = country.piece_at(town, 2, piece);
        let mut content = fs::read(&path).map_err(|error| error.to_string())?;
        change(&mut content);
        fs::write(&path, content).map_err(|error| error.to_string())
    };
    damage("dijon", 3, &|content| content[70_000] ^= 1)?;
    damage("evreux", 4, &|content| content.truncate(1_000))?;
    fs::remove_dir_all(country.stage.at("at-foix")).map_err(|error| error.to_string())?;
    show("a disk loses bits, and that of foix is changed:", told(&everybody.check(&card)?));
    show(
        "the others make it again, without the key:",
        told(&everybody.mend(&card, &signed, &country.public_key()?)?),
    );

    let old = fs::read(country.piece_at("arras", 1, 0)).unwrap_or_default();
    fs::write(country.piece_at("arras", 2, 0), old).map_err(|error| error.to_string())?;
    let last_year = country.stage.at(&format!("at-arras/{NAME}.1/card"));
    fs::copy(last_year, country.stage.at(&format!("at-arras/{NAME}.2/card")))
        .map_err(|error| error.to_string())?;
    let found = everybody.find_card(NAME, &country.public_key()?)?.card;
    let back = country.bring_back(&found, "back-again", &everybody)?;
    let is_the_same = back == content;
    show(
        "the headquarters burns, arras gives the card and a piece of last year:",
        format!("version {} comes back, the same: {is_the_same}", found.version),
    );
    Ok(said)
}
