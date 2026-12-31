//! A storm at three in the morning over three antennas whose clocks do not agree, then somebody on the line of one of them.

use std::fs;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use bitcoin2050_private_line::Caller;

use crate::attacker::Attack;
use crate::centre::{Centre, PURPOSE, Severity};
use crate::clock::seconds_of;
use crate::office::{Office, PEOPLE, is_read};
use crate::site::{Site, Told};
use crate::stage::Stage;
use crate::{in_words, told};

const LIGHTNING: &str = "2027-08-14 03:12";
/// Of the box in Mill Hill, and what somebody on the line looks for.
const DOOR: &str = "the door of the cabinet is open";

/// A network, whose centre lives at one moment of one night.
pub struct Network {
    pub office: Office,
    pub centre: Arc<Centre>,
}

impl Network {
    pub fn open(now_ms: u64) -> Result<Self, String> {
        let stage = Stage::new("site-alarms")?;
        let centre = Arc::new(Centre::open(&stage.at("journals"))?);
        let served = Arc::clone(&centre);
        let office = Office::open(stage, PURPOSE, move |site| {
            if let Ok(mut site) = site {
                // A call that is cut is over: the site calls again.
                served.answer(&mut site, now_ms).ok();
            }
        })?;
        Ok(Self { office, centre })
    }

    pub fn site(&self, name: &str) -> Result<(Site, Caller), String> {
        Ok((Site::open(&self.office.stage.at(&format!("box-{name}")))?, self.office.friend(name)?))
    }

    /// A site calls at this address. `clock_ms` is what its own clock says.
    pub fn report(
        &self,
        address: SocketAddr,
        (site, caller): &mut (Site, Caller),
        clock_ms: u64,
    ) -> Result<Told, String> {
        let line = self.office.call(caller, address)?;
        site.report(line, clock_ms, |_| ())
    }
}

/// Somebody who holds the line, and lets everything that the centre says go later. Gives where to call.
pub fn holder(target: SocketAddr, delay: Duration) -> Result<SocketAddr, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|error| error.to_string())?;
    let address = listener.local_addr().map_err(|error| error.to_string())?;
    let pass = |mut from: TcpStream, mut to: TcpStream, delay: Duration| {
        let mut piece = [0; 16 << 10];
        while let Ok(count) = from.read(&mut piece) {
            thread::sleep(delay);
            if count == 0 || to.write_all(&piece[..count]).is_err() {
                break;
            }
        }
        to.shutdown(Shutdown::Write).ok();
    };
    thread::spawn(move || -> std::io::Result<()> {
        let (site, _) = listener.accept()?;
        let centre = TcpStream::connect(target)?;
        let (from_site, to_centre) = (site.try_clone()?, centre.try_clone()?);
        thread::spawn(move || pass(from_site, to_centre, Duration::ZERO));
        pass(centre, site, delay);
        Ok(())
    });
    Ok(address)
}

pub fn play() -> Result<Vec<String>, String> {
    let storm = seconds_of(LIGHTNING)? * 1_000;
    let network = Network::open(storm + 600_000)?;
    let here = network.office.address;
    let answer = |report: Result<Told, String>| {
        report.map_or_else(|why| why, |done| told(&done).replace('\n', ", "))
    };

    // The box of Mill Hill is seven minutes fast, that of the harbour three minutes slow.
    let sites =
        [("mill-hill", 420_000, 7_250), ("harbour", -180_000, 9_100), ("station", 0, 8_400)];
    let mut said = vec!["the line is down, and each box keeps its alarms".to_owned()];
    let mut boxes = Vec::new();
    for (name, clock_is_fast_ms, struck_ms) in sites {
        let site = network.site(name)?;
        let clock = |time_ms: u64| time_ms.saturating_add_signed(clock_is_fast_ms);
        site.0.raise(clock(storm + struck_ms), Severity::Critical, "the power is out")?;
        site.0.raise(clock(storm + struck_ms + 2_000), Severity::Major, "on batteries")?;
        boxes.push((site, clock(storm + 600_000)));
    }
    said.push("ten minutes later the line is back, and the last one struck calls first".to_owned());
    for (site, clock) in boxes.iter_mut().rev() {
        network.report(here, site, *clock)?;
    }
    said.extend(
        network.centre.in_order()?.0.iter().map(|alarm| format!("    {}", in_words(alarm))),
    );

    said.push(String::new());
    let mut show = |what: &str, outcome: String| said.push(format!("{what:<46}{outcome}"));
    let ((mill_hill, clock), rest) = boxes.split_first_mut().ok_or("no site")?;
    let clock = *clock;
    mill_hill.0.raise(clock, Severity::Minor, DOOR)?;
    let (heard, loot) =
        network.office.attacked(Attack::Listen, |way| network.report(way, mill_hill, clock))?;
    let read = if is_read(&loot, DOOR) { DOOR } else { "nothing" };
    show("somebody listens:", format!("{}, and they read {read}", answer(heard)));
    mill_hill.0.raise(clock, Severity::Minor, "the door is closed")?;
    network.office.attacked(Attack::Change, |way| network.report(way, mill_hill, clock))?.0.ok();
    show("they change one bit:", format!("the call ends, {} alarm waits", mill_hill.0.waiting()?));
    show("mill-hill calls again:", answer(network.report(here, mill_hill, clock)));

    network.office.attacked(Attack::Replay, |way| network.report(way, mill_hill, clock))?.0?;
    let count = network.centre.in_order()?.0.len();
    show("they say a whole call again:", format!("the centre still has {count} alarms"));

    network.centre.order("mill-hill", "restart cell 4")?;
    mill_hill.0.oldest_order = Duration::from_millis(300);
    let held = holder(here, Duration::from_millis(500))?;
    show("they hold back `restart cell 4`:", answer(network.report(held, mill_hill, clock)));
    mill_hill.0.oldest_order = crate::site::OLDEST_ORDER;
    show("mill-hill calls again:", answer(network.report(here, mill_hill, clock)));
    show("and again:", answer(network.report(here, mill_hill, clock)));

    let harbour = rest.first_mut().ok_or("no harbour")?;
    let stolen = network.office.stage.at(PEOPLE).join("harbour.public");
    fs::remove_file(stolen).map_err(|error| error.to_string())?;
    show(
        "the box of the harbour is stolen, and calls:",
        answer(network.report(here, &mut harbour.0, harbour.1)),
    );
    Ok(said)
}
