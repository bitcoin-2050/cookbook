//! From one node to those that it knows, and so on.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{HashSet, VecDeque};
use std::net::{IpAddr, Ipv6Addr, SocketAddr, UdpSocket};
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use bitcoin2050_p2p::client::{ask_for_addresses, call_node, ping};
use bitcoin2050_p2p::connection::PeerConnection;
use bitcoin2050_p2p::message::addresses::GossipedAddress;
use bitcoin2050_p2p::network::Network;
use bitcoin2050_p2p::session::{LocalNode, SessionError};

const MOST_CALLS_AT_ONCE: usize = 32;

pub struct FoundNode {
    pub address: SocketAddr,
    /// What it says of itself. Nothing proves it. The characters that move the cursor are taken out.
    pub software: String,
    pub height: i32,
    pub answered_in: Duration,
}

/// What a call gives, in this order.
enum Heard {
    Node(FoundNode),
    /// The call is over: these are the addresses that the node knows, if it gave any.
    Addresses(Vec<SocketAddr>),
}

/// Gives each node to `see` as soon as it answers, until there are enough, or no address is left. Gives how many answered.
pub fn explore(
    first: SocketAddr,
    network: Network,
    wanted: usize,
    me: &LocalNode,
    patience: Duration,
    mut see: impl FnMut(&FoundNode),
) -> usize {
    let (sender, answers) = channel();
    let mut to_call = VecDeque::from([first]);
    let mut heard_of = HashSet::from([in_one_way(first)]);
    let neighbors = Neighbors::of(network);
    let (mut calls, mut found) = (0, 0);
    while found < wanted {
        while calls < MOST_CALLS_AT_ONCE {
            let Some(address) = to_call.pop_front() else { break };
            let (sender, me) = (sender.clone(), me.clone());
            thread::spawn(move || {
                let mut known = Vec::new();
                // Once there are enough nodes, nobody reads the last answers.
                if let Ok((mut line, node)) = greet(address, network, &me, patience) {
                    sender.send(Heard::Node(node)).ok();
                    // Many give none, and that is known at the end of our patience alone.
                    known = addresses_from(&mut line, patience).unwrap_or_default();
                }
                sender.send(Heard::Addresses(known)).ok();
            });
            calls += 1;
        }
        if calls == 0 {
            break;
        }
        let Ok(heard) = answers.recv() else { break };
        match heard {
            Heard::Node(node) => {
                see(&node);
                found += 1;
            }
            Heard::Addresses(known) => {
                calls -= 1;
                to_call.extend(new_addresses(&known, &neighbors, &mut heard_of));
            }
        }
    }
    found
}

/// Those that nobody told us before, and that we may call.
pub fn new_addresses(
    known: &[SocketAddr],
    neighbors: &Neighbors,
    heard_of: &mut HashSet<SocketAddr>,
) -> Vec<SocketAddr> {
    let known = known.iter().copied().map(in_one_way);
    let allowed = known.filter(|address| neighbors.may_call(*address));
    allowed.filter(|address| heard_of.insert(*address)).collect()
}

/// `::ffff:192.0.2.7` is `192.0.2.7`, written as an address of IPv6.
fn in_one_way(address: SocketAddr) -> SocketAddr {
    SocketAddr::new(address.ip().to_canonical(), address.port())
}

/// The machines around us. Anyone can write anything in a list of addresses, those of our printer and of our box too.
pub struct Neighbors {
    pub network: Network,
    /// Ours on the internet, if we have one of IPv6: the other machines of the house have the same first bits.
    pub own_address: Option<Ipv6Addr>,
}

impl Neighbors {
    pub fn of(network: Network) -> Self {
        Self { network, own_address: own_address() }
    }

    /// In a network that is open to all, only what is on the internet, and not in this house. A `regtest` network is made of
    /// machines of yours, and all of them are called.
    pub fn may_call(&self, address: SocketAddr) -> bool {
        self.network == Network::Regtest
            || (is_on_the_internet(address.ip()) && !self.is_in_this_house(address.ip()))
    }

    fn is_in_this_house(&self, address: IpAddr) -> bool {
        // A house is given 48 bits at least (RFC 6177). Some neighbors may have the same ones: they are not missed.
        let house = |address: Ipv6Addr| address.to_bits() >> 80;
        let own_house = self.own_address.map(house);
        matches!(address, IpAddr::V6(address) if own_house == Some(house(address)))
    }
}

fn is_on_the_internet(address: IpAddr) -> bool {
    match address.to_canonical() {
        IpAddr::V4(address) => {
            let is_near = address.is_private() || address.is_loopback() || address.is_link_local();
            // Those of a provider for its own boxes (RFC 6598), of its tunnels (RFC 7335), and of laboratories (RFC 2544).
            let is_inside = matches!(
                address.octets(),
                [100, 64..=127, ..] | [192, 0, 0, _] | [198, 18 | 19, ..]
            );
            let is_nobody = matches!(address.octets(), [0 | 224.., ..]);
            !(is_near || is_inside || is_nobody)
        }
        IpAddr::V6(address) => {
            let [first, second, ..] = address.segments();
            // All that is given out today. Two parts of it hold an address of IPv4, any of them: 6to4 and Teredo.
            let is_given_out = first >> 13 == 1;
            let hides_another = first == 0x2002 || (first, second) == (0x2001, 0);
            is_given_out && !hides_another
        }
    }
}

/// The one that this computer would call the internet from. Nothing is sent to learn it: the system only chooses.
fn own_address() -> Option<Ipv6Addr> {
    let socket = UdpSocket::bind((Ipv6Addr::UNSPECIFIED, 0)).ok()?;
    let somewhere_far: Ipv6Addr = "2001:db8::1".parse().ok()?; // the one that examples have (RFC 3849)
    socket.connect((somewhere_far, 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V6(address) if is_on_the_internet(address.into()) => Some(address),
        _ => None,
    }
}

/// Calls a node, and gives the line with what it says of itself.
pub fn greet(
    address: SocketAddr,
    network: Network,
    me: &LocalNode,
    patience: Duration,
) -> Result<(PeerConnection, FoundNode), SessionError> {
    let mut node = call_node(address, network, me, patience)?;
    let answered_in = ping(&mut node, patience)?;
    let version = node.peer_version();
    let found = FoundNode {
        address,
        software: version.map(|version| version.user_agent.to_display_text()).unwrap_or_default(),
        height: version.map_or(0, |version| version.start_height),
        answered_in,
    };
    Ok((node, found))
}

pub fn addresses_from(
    node: &mut PeerConnection,
    patience: Duration,
) -> Result<Vec<SocketAddr>, SessionError> {
    let known = ask_for_addresses(node, patience)?;
    // Those of Tor and of other networks have none.
    Ok(known.iter().filter_map(GossipedAddress::socket_address).collect())
}
