use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::sync::mpsc::channel;
use std::thread;
use std::time::Instant;

use bitcoin2050_p2p::command::CommandName;
use bitcoin2050_p2p::connection::{ConnectionSettings, PeerConnection};
use bitcoin2050_p2p::message::addresses::{
    AddressEncoding, AddressMessage, GossipedAddress, NetworkAddress,
};
use bitcoin2050_p2p::message::{MessageFrame, NetworkMessage, ServiceFlags};
use bitcoin2050_p2p::network::Network;
use bitcoin2050_p2p::session::{answer_routine_message, complete_handshake};
use bitcoin2050_p2p::v2_transport::Role;

use super::*;
use crate::explore::{Neighbors, addresses_from, greet, new_addresses};

/// Not many more: a search that goes round in circles stops there.
const MORE_THAN_THERE_ARE: usize = 30;
const SHORT_PATIENCE: Duration = Duration::from_millis(500);

fn myself() -> LocalNode {
    LocalNode::client(UserAgent::new(b"/my-map:0.1/".to_vec()).unwrap())
}

fn list_of(known: &[SocketAddr]) -> NetworkMessage {
    let gossiped = known.iter().map(|known| GossipedAddress {
        time_seconds: 0,
        services: ServiceFlags::NETWORK,
        address: match known.ip() {
            IpAddr::V4(address) => NetworkAddress::Ipv4(address),
            IpAddr::V6(address) => NetworkAddress::Ipv6(address),
        },
        port: known.port(),
    });
    let list = AddressMessage::new(AddressEncoding::AddrV2, gossiped.collect()).unwrap();
    let command = CommandName::from_text(AddressEncoding::AddrV2.command_text()).unwrap();
    NetworkMessage::Unknown(MessageFrame { command, payload: list.encode() })
}

/// Gives these addresses to one caller, until they leave.
fn answer_a_call(door: &TcpListener, me: &LocalNode, known: &[SocketAddr]) {
    let settings = ConnectionSettings::new(Network::Regtest, PATIENCE);
    let mut caller = PeerConnection::accept(door, &settings).unwrap();
    complete_handshake(&mut caller, me, Role::Responder, PATIENCE).unwrap();
    while let Ok(message) = caller.receive() {
        match message {
            NetworkMessage::Unknown(asked) if asked.command.as_text() == "getaddr" => {
                caller.send(&list_of(known)).unwrap();
            }
            other => drop(answer_routine_message(&mut caller, other).unwrap()),
        }
    }
}

/// Nodes that all know each other, and these addresses too. Each is at the height of its place.
fn network_of(count: usize, others: &[SocketAddr]) -> Vec<SocketAddr> {
    let doors: Vec<_> = (0..count).map(|_| TcpListener::bind("127.0.0.1:0").unwrap()).collect();
    let addresses: Vec<_> = doors.iter().map(|door| door.local_addr().unwrap()).collect();
    let known = [addresses.as_slice(), others].concat();
    let (says, is_there) = channel();
    for (place, door) in doors.into_iter().enumerate() {
        let says = says.clone();
        let known = known.clone();
        let mut me = LocalNode::client(UserAgent::new(b"/node:1.0/".to_vec()).unwrap());
        me.start_height = i32::try_from(place).unwrap();
        thread::spawn(move || {
            says.send(()).unwrap();
            loop {
                answer_a_call(&door, &me, &known);
            }
        });
    }
    (0..count).for_each(|_| is_there.recv().unwrap());
    addresses
}

/// The heights of the nodes found, in order.
fn heights_from(first: SocketAddr, wanted: usize) -> Vec<i32> {
    let mut heights = Vec::new();
    let see = |node: &FoundNode| heights.push(node.height);
    let found = explore(first, Network::Regtest, wanted, &myself(), SHORT_PATIENCE, see);
    assert_eq!(found, heights.len());
    heights.sort_unstable();
    heights
}

#[test]
fn passing_every_node_is_found_once_from_the_first() {
    let addresses = network_of(12, &[]);
    assert_eq!(heights_from(addresses[0], MORE_THAN_THERE_ARE), (0..12).collect::<Vec<_>>());
}

#[test]
fn breaking_an_address_where_nobody_answers_is_passed_over() {
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let closed = SocketAddr::from((Ipv4Addr::LOCALHOST, 1));
    let addresses = network_of(3, &[silent.local_addr().unwrap(), closed]);
    assert_eq!(heights_from(addresses[0], MORE_THAN_THERE_ARE), [0, 1, 2]);
    assert_eq!(heights_from(closed, MORE_THAN_THERE_ARE), []);
}

#[test]
fn neutral_the_search_stops_once_there_are_enough() {
    let addresses = network_of(6, &[]);
    let started = Instant::now();
    assert_eq!(heights_from(addresses[0], 1), [0]);
    assert!(started.elapsed() < PATIENCE);
}

#[test]
fn inverse_what_a_node_says_of_itself_is_what_is_shown() {
    let addresses = network_of(2, &[]);
    let (mut line, node) = greet(addresses[1], Network::Regtest, &myself(), PATIENCE).unwrap();
    assert_eq!(
        (node.address, node.software.as_str(), node.height),
        (addresses[1], "/node:1.0/", 1)
    );
    assert_eq!(addresses_from(&mut line, PATIENCE).unwrap(), addresses);
}

/// Many nodes give no address. The node was shown at the end of our patience alone, and stopped before that, the program had found nobody.
#[test]
fn breaking_a_node_that_gives_no_address_is_shown_at_once() {
    let addresses = network_of(1, &[]);
    let patience = Duration::from_secs(3);
    let (started, mut seen_after) = (Instant::now(), None);
    let see = |_: &FoundNode| seen_after = Some(started.elapsed());
    explore(addresses[0], Network::Regtest, MORE_THAN_THERE_ARE, &myself(), patience, see);
    assert!(seen_after.is_some_and(|after| after < patience / 2), "{seen_after:?}");
}

#[test]
fn derived_a_stranger_does_not_make_us_call_the_machines_around_us() {
    let far = |address: &str| address.parse::<SocketAddr>().unwrap();
    let first = far("203.0.113.5:8333");
    let neighbors = Neighbors { network: Network::Mainnet, own_address: None };
    let refused =
        ["127.0.0.1:22", "192.168.1.1:80", "10.0.0.1:1", "169.254.1.1:1", "[::1]:1", "[fd00::1]:1"];
    for address in refused {
        assert!(!neighbors.may_call(far(address)), "{address}");
    }
    let printer = far("192.168.1.1:9100");
    let node = far("198.51.100.7:8333");
    let mut heard_of = std::collections::HashSet::from([first]);
    let told = [printer, node, first, node];
    assert_eq!(new_addresses(&told, &neighbors, &mut heard_of), [node]);
    assert_eq!(new_addresses(&told, &neighbors, &mut heard_of), []);
    assert!(neighbors.may_call(node));
    assert!(neighbors.may_call(far("[2001:db8::1]:8333")));
}

/// `192.168.1.20` has other names. Each leads to the printer, to the box, or to nobody at all.
#[test]
fn breaking_the_printer_under_another_name_is_not_called_either() {
    let neighbors = Neighbors { network: Network::Mainnet, own_address: None };
    for hidden in [
        "::ffff:192.168.1.20",
        "::ffff:127.0.0.1",
        "::ffff:169.254.169.254",
        "::192.168.1.20",
        "64:ff9b::c0a8:114",
        "2002:c0a8:114::1",
        "2001:0:4136:e378:8000:63bf:3f57:feeb",
        "100.64.0.1",
        "192.0.0.1",
        "198.18.0.1",
        "0.0.0.1",
        "224.0.0.1",
        "240.0.0.1",
        "255.255.255.255",
        "::",
        "ff02::1",
        "fec0::1",
        "fe80::1",
    ] {
        let address = SocketAddr::new(hidden.parse().unwrap(), 9100);
        assert!(!neighbors.may_call(address), "{hidden}");
    }
    for on_the_internet in ["1.1.1.1", "100.128.0.1", "2606:4700::1111", "::ffff:1.1.1.1"] {
        let address = SocketAddr::new(on_the_internet.parse().unwrap(), 8333);
        assert!(neighbors.may_call(address), "{on_the_internet}");
    }
}

/// With IPv6, the printer has an address of the internet too. It begins as ours does.
#[test]
fn breaking_the_printer_is_not_called_by_its_address_of_the_internet() {
    let own_address = Some("2a01:db8:12:3400::7".parse().unwrap());
    let neighbors = Neighbors { network: Network::Mainnet, own_address };
    let is_called =
        |address: &str| neighbors.may_call(SocketAddr::new(address.parse().unwrap(), 1));
    assert!(!is_called("2a01:db8:12:3400::20") && !is_called("2a01:db8:12:34ff::20"));
    assert!(is_called("2a01:db8:13::20") && is_called("1.1.1.1"));
}

/// One address in two ways is one node. In a `regtest` network, all of them are yours.
#[test]
fn neutral_an_address_written_in_two_ways_is_called_once() {
    let neighbors = Neighbors::of(Network::Regtest);
    let told = ["[::ffff:127.0.0.1]:18444", "127.0.0.1:18444"].map(|told| told.parse().unwrap());
    let mut heard_of = std::collections::HashSet::new();
    assert_eq!(new_addresses(&told, &neighbors, &mut heard_of), [told[1]]);
}

/// A node gives itself any name, with characters that erase the screen too.
#[test]
fn derived_the_name_of_a_node_does_not_move_the_cursor() {
    let door = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = door.local_addr().unwrap();
    let name = b"/node\x1b[2J\n127.0.0.1:1 /another/".to_vec();
    let (says, is_there) = channel();
    thread::spawn(move || {
        says.send(()).unwrap();
        answer_a_call(&door, &LocalNode::client(UserAgent::new(name).unwrap()), &[]);
    });
    is_there.recv().unwrap();
    let (_, node) = greet(address, Network::Regtest, &myself(), SHORT_PATIENCE).unwrap();
    assert_eq!(node.software, "/node\u{fffd}[2J\u{fffd}127.0.0.1:1 /another/");
}

#[test]
fn breaking_a_command_with_a_mistake_says_which() {
    let refusal = |address, wanted| run(address, "regtest", wanted).unwrap_err().to_string();
    assert_eq!(refusal("127.0.0.1:1", "0"), "ask for one node at least");
    assert!(refusal("127.0.0.1:1", "many").starts_with("many: "));
    assert!(refusal("127.0.0.1", "1").starts_with("127.0.0.1: "));
    assert_eq!(run("127.0.0.1:1", "regtest", "1").unwrap(), 0);
}
