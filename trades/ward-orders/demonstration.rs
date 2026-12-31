//! A night in a hospital: two doctors, one pharmacy, an order for morphine, and somebody who wants more of it. Then twenty years go by.

use std::fs;

use bitcoin2050_p521_schnorr::SecretKey as DoctorKey;
use bitcoin2050_shrincs::SecretKey as RegisterKey;

use crate::clock::seconds_of;
use crate::keys::{random_key, write_public_key};
use crate::orders::{Doctors, Order, Slip};
use crate::pharmacy::{Pharmacy, find};
use crate::register_keys;
use crate::stage::Stage;

pub const PHARMACY: &str = "pharmacy-b";
pub const NIGHT: &str = "2027-03-12 23:40";

/// Three doctors, and a pharmacy with its register.
pub struct Hospital {
    pub stage: Stage,
    pub doctors: Vec<(&'static str, DoctorKey)>,
    pub register_key: RegisterKey,
}

impl Hospital {
    pub fn open() -> Result<Self, String> {
        let stage = Stage::new("ward-orders")?;
        fs::create_dir_all(stage.at("doctors")).map_err(|error| error.to_string())?;
        let mut doctors = Vec::new();
        for name in ["ana", "ben", "chloe"] {
            let key = random_key().map_err(|error| error.to_string())?;
            write_public_key(&stage.at(&format!("doctors/{name}.public")), key.public_key())?;
            doctors.push((name, key));
        }
        let secret = stage.at("register.secret");
        let made = register_keys::make_keys(&secret, &stage.at("register.public"));
        made.map_err(|error| error.to_string())?;
        let structure = register_keys::structure_of_keys().map_err(|error| error.to_string())?;
        let register_key = register_keys::read_secret_key(&secret, structure)?;
        Ok(Self { stage, doctors, register_key })
    }

    pub fn list(&self) -> Result<Doctors, String> {
        Doctors::in_folder(&self.stage.at("doctors"))
    }

    pub fn register_public(&self) -> [u8; register_keys::PUBLIC_KEY_BYTES] {
        self.register_key.public_key().to_bytes()
    }

    pub fn pharmacy(&self, name: &str) -> Result<Pharmacy, String> {
        Pharmacy::open(&self.stage.at(name), name, &self.register_public())
    }

    /// The order with the signatures of these doctors.
    pub fn slip(&self, order: Order, names: &[&str]) -> Result<Slip, String> {
        let mut slip = Slip::new(order)?;
        for name in names {
            let doctor = self.doctors.iter().find(|(doctor, _)| doctor == name);
            slip.sign(name, &doctor.ok_or("no such doctor")?.1)?;
        }
        Ok(slip)
    }
}

pub fn morphine() -> Result<Order, String> {
    Ok(Order {
        number: "2027-0312-07".to_owned(),
        pharmacy: PHARMACY.to_owned(),
        patient: "4471".to_owned(),
        until_seconds: seconds_of("2027-03-13 08:00")?,
        give: "morphine 10 mg, 14 tablets, one every 12 hours".to_owned(),
    })
}

pub fn play() -> Result<Vec<String>, String> {
    let hospital = Hospital::open()?;
    let doctors = hospital.list()?;
    let night = seconds_of(NIGHT)?;
    let mut pharmacy = hospital.pharmacy(PHARMACY)?;
    let mut said = Vec::new();
    let mut show = |what: &str, outcome: String| said.push(format!("{what:<43}{outcome}"));
    let mut at_the_counter = |slip: Result<Slip, String>, now: u64| {
        let delivered = slip.and_then(|slip| pharmacy.deliver(&slip, &doctors, now));
        delivered
            .map_or_else(|why| why, |names| format!("GIVEN, signed by {}", names.join(" and ")))
    };

    let slip = hospital.slip(morphine()?, &["ana", "ben"])?;
    let text = slip.text();
    show("ana signs alone:", at_the_counter(hospital.slip(morphine()?, &["ana"]), night));
    show(
        "the slip says 140 tablets:",
        at_the_counter(Slip::read(&text.replace("14 t", "140 t")), night),
    );
    show(
        "the end of a line moves:",
        at_the_counter(Slip::read(&text.replace(", one", "\none")), night),
    );
    show("ana and ben have signed:", at_the_counter(Slip::read(&text), night));
    show("the same slip, an hour later:", at_the_counter(Slip::read(&text), night + 3_600));
    let mut elsewhere = hospital.pharmacy("pharmacy-c")?;
    let refused =
        elsewhere.deliver(&slip, &doctors, night).err().unwrap_or("GIVEN TWICE".to_owned());
    show("the same slip, at pharmacy-c:", refused);
    let next = hospital
        .slip(Order { number: "2027-0312-08".to_owned(), ..morphine()? }, &["ben", "chloe"]);
    show("another order, the next evening:", at_the_counter(next, night + 86_400));
    pharmacy.close_day(&hospital.register_key)?.ok_or("nothing was delivered")?;

    let public = hospital.register_public();
    let years_later =
        |slip: &Slip| match find(&hospital.stage.at(PHARMACY), PHARMACY, &public, slip) {
            Ok((page, when)) => format!("delivered on {when}, page {page}"),
            Err(why) => why,
        };
    said.push(String::new());
    let mut show = |what: &str, outcome: String| said.push(format!("{what:<43}{outcome}"));
    show("twenty years later, was it given?", years_later(&slip));
    // Out of the public key of a doctor, a quantum computer finds the secret one. This demonstration has them: it does the same.
    let false_order = Order { give: "morphine 100 mg, 60 tablets".to_owned(), ..morphine()? };
    let forged = hospital.slip(false_order, &["ana", "ben"])?;
    let names = doctors.approve(&forged)?.join(" and ");
    show(
        "somebody forges the two doctors in 2047:",
        format!("signed by {names}, as far as P-521 can tell"),
    );
    show("and the register of the pharmacy?", years_later(&forged));
    Ok(said)
}
