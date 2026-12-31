//! Three deposits at an office, then fifty years: an heir who changes a figure, an archivist who adds a will, and a page that is gone.

use std::fs;
use std::path::PathBuf;

use crate::register::{Register, verify};
use crate::signed_pages::page_file;
use crate::told;
use crate::workshop::Workshop;

pub const OFFICE: &str = "mill-road";
pub const WILL: &str = "will-of-anne.txt";
const SALE: &str = "sale-of-the-field.txt";
const WILL_OF_ANNE: &str = include_str!("sample/will-of-anne.txt");
const SALE_OF_THE_FIELD: &str = include_str!("sample/sale-of-the-field.txt");
const DEPOSITS: [(&str, &[(&str, &str)]); 3] = [
    ("2027-03-12", &[(WILL, WILL_OF_ANNE), (SALE, SALE_OF_THE_FIELD)]),
    ("2027-03-19", &[("loan.txt", include_str!("sample/loan-of-1200.txt"))]),
    (
        "2027-03-26",
        &[
            ("lease.txt", "The shop is let for nine years.\n"),
            ("plan/yard.txt", "Twelve metres by seven.\n"),
        ],
    ),
];

/// Fills a register with the three deposits.
pub fn three_deposits(workshop: &Workshop, name: &str) -> Result<Register, String> {
    let register = Register::at(&workshop.stage.at(name), OFFICE);
    for (day, acts) in DEPOSITS {
        for (act, text) in acts {
            workshop.stage.put(&format!("in-{name}/{day}/{act}"), text)?;
        }
        register.add(&workshop.stage.at(&format!("in-{name}/{day}")), day, &workshop.key)?;
    }
    Ok(register)
}

pub fn play() -> Result<Vec<String>, String> {
    let workshop = Workshop::open("deeds-register")?;
    let register = three_deposits(&workshop, "register")?;
    let public = workshop.public_key();
    let at = |name: &str| workshop.stage.at(name);
    let mut said = Vec::new();
    let mut show = |what: &str, outcome: String| {
        said.push(format!("{what}\n    {}", outcome.replace('\n', "\n    ")));
    };

    let copy = register.certify(1, WILL)?;
    let answer = |act: &PathBuf| {
        let certified = verify(act, &copy, OFFICE, &public);
        certified.map_or_else(|why| why, |certified| told(&certified, OFFICE))
    };
    let will = at(&format!("register/000001.acts/{WILL}"));
    show(
        "fifty years later, the will of Anne and its certified copy, without the register:",
        answer(&will),
    );
    let changed =
        workshop.stage.put("changed.txt", "I leave the house at the mill to my brother.\n")?;
    show("an heir writes brother in the place of sister:", answer(&changed));
    show(
        "somebody shows the sale of the field with this copy:",
        answer(&at(&format!("register/000001.acts/{SALE}"))),
    );

    let inspected = || -> Result<String, String> {
        let (acts, faults) = register.inspect(&public)?;
        Ok([vec![format!("{acts} acts as they were received")], faults].concat().join("\n"))
    };
    show("the inspection of the year:", inspected()?);
    let renewal = register.renewal(3)?;
    // The archivist has the key of the office, and a will that nobody received.
    let false_register = Register::at(&at("false"), OFFICE);
    workshop.stage.put("in-false/will-of-anne.txt", "I leave everything to the archivist.\n")?;
    false_register.add(&at("in-false"), "2027-03-12", &workshop.key)?;
    let kept = at("kept");
    fs::create_dir_all(&kept).map_err(|error| error.to_string())?;
    for name in ["000001.page", "000001.list", "000001.acts/will-of-anne.txt"] {
        let (from, to) =
            (at(&format!("register/{name}")), at(&format!("kept/{}", name.replace('/', "-"))));
        fs::copy(&from, to).map_err(|error| error.to_string())?;
        fs::copy(at(&format!("false/{name}")), from).map_err(|error| error.to_string())?;
    }
    show("the archivist, who has the key, writes page 1 again with another will:", inspected()?);
    let is_the_same = if register.renewal(3)? == renewal { "yes" } else { "no" };
    show(
        "is the SHA-512 of the register the one that was published in 2045?",
        is_the_same.to_owned(),
    );
    for name in ["000001.page", "000001.list", "000001.acts/will-of-anne.txt"] {
        let kept = at(&format!("kept/{}", name.replace('/', "-")));
        fs::copy(kept, at(&format!("register/{name}"))).map_err(|error| error.to_string())?;
    }
    fs::remove_file(page_file(&at("register"), 2)).map_err(|error| error.to_string())?;
    show("page 1 comes back from its copy, and page 2 is taken away:", inspected()?);
    Ok(said)
}
