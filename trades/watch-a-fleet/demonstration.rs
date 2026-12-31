//! Six machines and a night: one was changed, one is kept on an old release, one is silent, and somebody is on the line.

use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use bitcoin2050_private_line::Caller;
use bitcoin2050_shrincs::SecretKey;

use crate::attacker::Attack;
use crate::clock::{SECONDS_IN_A_DAY, seconds_of};
use crate::keys::{make_keys, read_secret_key, structure_of_keys};
use crate::list;
use crate::machine::{PURPOSE, Report, inspect, tell};
use crate::office::{Office, PEOPLE};
use crate::signed_pages::{each_page, page_file};
use crate::stage::Stage;
use crate::watch::Watch;

pub const NIGHT: &str = "2027-05-14 02:00";

/// The maker, the watch and the machines.
pub struct Fleet {
    pub office: Office,
    pub watch: Arc<Watch>,
    pub key: SecretKey,
}

impl Fleet {
    /// `now` is the hour of the watch.
    pub fn open(now: u64) -> Result<Self, String> {
        let stage = Stage::new("watch-a-fleet")?;
        let secret = stage.at("maker.secret");
        make_keys(&secret, &stage.at("maker.public")).map_err(|error| error.to_string())?;
        let structure = structure_of_keys().map_err(|error| error.to_string())?;
        let key = read_secret_key(&secret, structure)?;
        let watch = Arc::new(Watch::open(&stage.at("watch"))?);
        let served = Arc::clone(&watch);
        let office = Office::open(stage, PURPOSE, move |machine| {
            if let Ok(mut machine) = machine {
                // A call that is cut is over: the machine reports again.
                served.hear(&mut machine, now).ok();
                machine.hang_up().ok();
            }
        })?;
        Ok(Self { office, watch, key })
    }

    /// Writes a release and signs its list. Gives the folder.
    pub fn release(&self, version: u32, good_until: &str) -> Result<PathBuf, String> {
        let stage = &self.office.stage;
        let name = format!("release-{version}");
        stage.put(&format!("{name}/bin/pump"), format!("the program of the pump, {version}"))?;
        stage.put(&format!("{name}/pump.conf"), "pressure=4\nalarm=6\n")?;
        let release = format!("version {version}\ngood until {good_until}\n");
        stage.put(&format!("{name}/RELEASE"), release)?;
        let folder = stage.at(&name);
        let signed = stage.at(&format!("{name}.list"));
        list::sign(&self.key, &folder, &signed).map_err(|error| error.to_string())?;
        Ok(folder)
    }

    /// Gives a machine its keys and this release.
    pub fn install(&self, name: &str, version: u32) -> Result<Caller, String> {
        let stage = &self.office.stage;
        for file in ["bin/pump", "pump.conf", "RELEASE"] {
            let content = fs::read(stage.at(&format!("release-{version}/{file}")));
            stage.put(&format!("{name}/{file}"), content.map_err(|error| error.to_string())?)?;
        }
        self.office.friend(name)
    }

    pub fn inspect(&self, name: &str, version: u32) -> Report {
        let stage = &self.office.stage;
        let list = stage.at(&format!("release-{version}.list"));
        inspect(&stage.at(name), &list, &self.key.public_key().to_bytes())
    }

    pub fn report(
        &self,
        address: SocketAddr,
        caller: &Caller,
        report: &Report,
    ) -> Result<(), String> {
        tell(self.office.call(caller, address)?, report).map_err(|error| error.to_string())
    }

    pub fn look(&self, last_release: u32, now: u64) -> Result<Vec<String>, String> {
        let states = self.watch.look(&self.office.stage.at(PEOPLE), last_release, now)?;
        Ok(states.iter().map(|(name, state)| format!("{name}: {state}")).collect())
    }
}

pub fn play() -> Result<Vec<String>, String> {
    let night = seconds_of(NIGHT)?;
    let fleet = Fleet::open(night)?;
    fleet.release(6, "2027-06-30")?;
    fleet.release(7, "2027-08-31")?;
    let here = fleet.office.address;
    let mut said = vec![
        "two in the morning: the machines report, and somebody was at three of them".to_owned(),
    ];
    for (name, version) in
        [("arras", 7), ("brest", 7), ("colmar", 7), ("dijon", 7), ("evreux", 6), ("foix", 7)]
    {
        let caller = fleet.install(name, version)?;
        match name {
            "brest" => drop(fleet.office.stage.put("brest/pump.conf", "pressure=9\nalarm=99\n")?),
            "colmar" => drop(fleet.office.stage.put("colmar/bin/helper", "listens at night")?),
            "dijon" => drop(
                fleet.office.stage.put("dijon/RELEASE", "version 8\ngood until 2099-12-31\n")?,
            ),
            _ => {}
        }
        if name != "foix" {
            fleet.report(here, &caller, &fleet.inspect(name, version))?;
        }
    }
    said.extend(fleet.look(7, night + 3_600)?.iter().map(|line| format!("    {line}")));
    said.push(String::new());

    let mut show = |what: &str, outcome: String| said.push(format!("{what}\n    {outcome}"));
    let grenoble = fleet.install("grenoble", 7)?;
    let sound = fleet.inspect("grenoble", 7);
    let state_of = |name: &str, now: u64| -> Result<String, String> {
        let states = fleet.look(7, now)?;
        Ok(states.into_iter().find(|line| line.starts_with(name)).unwrap_or_default())
    };
    let (heard, _) =
        fleet.office.attacked(Attack::Change, |way| fleet.report(way, &grenoble, &sound))?;
    let outcome = if heard.is_ok() { "IT IS WRITTEN" } else { "the call ends" };
    show(
        "somebody changes one bit of a report:",
        format!("{outcome}, {}", state_of("grenoble", night)?),
    );
    fleet.office.attacked(Attack::Replay, |way| fleet.report(way, &grenoble, &sound))?.0?;
    let tomorrow = night + SECONDS_IN_A_DAY + 3 * 3_600;
    show(
        "they keep it, stop the machine, and say it again the next night:",
        state_of("grenoble", tomorrow)?,
    );
    let stranger = fleet.office.stranger("stranger")?;
    let refused = fleet.report(here, &stranger, &sound).err().unwrap_or("IT IS WRITTEN".to_owned());
    show("a stranger reports for arras:", refused);
    show("in September, release 7 is over:", {
        let september = seconds_of("2027-09-01 02:00")?;
        let fleet = Fleet::open(september)?;
        fleet.release(7, "2027-08-31")?;
        let arras = fleet.install("arras", 7)?;
        fleet.report(fleet.office.address, &arras, &fleet.inspect("arras", 7))?;
        fleet.look(7, september)?.join("; ")
    });

    fleet.watch.close_day(&fleet.key)?.ok_or("nobody reported")?;
    let journal = fleet.office.stage.at("watch/journal");
    let page = page_file(&journal, 1);
    let bytes = fs::read(&page).map_err(|error| error.to_string())?;
    let place = String::from_utf8_lossy(&bytes).find("brest").ok_or("no brest in the journal")?;
    let without = [&bytes[..place], b"arras", &bytes[place + 5..]].concat();
    fs::write(&page, without).map_err(|error| error.to_string())?;
    let mut outcome = String::new();
    each_page(&journal, "watch", &fleet.key.public_key().to_bytes(), |number, page| {
        outcome = format!("page {number}: {}", page.err().unwrap_or("NOBODY SEES IT".to_owned()));
    })?;
    show("somebody changes the journal of that night:", outcome);
    Ok(said)
}
