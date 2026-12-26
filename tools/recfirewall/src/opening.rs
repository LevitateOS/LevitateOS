//! One opening: a port, from where, and why. Everything that ends up in a rule
//! is one of these types, never text that somebody gave.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde::{Serialize, Serializer};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Proto {
    Tcp,
    Udp,
}

impl fmt::Display for Proto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Proto::Tcp => "tcp",
            Proto::Udp => "udp",
        })
    }
}

/// One port or a range of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Port {
    pub proto: Proto,
    pub first: u16,
    pub last: u16,
}

impl fmt::Display for Port {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.first)?;
        if self.last != self.first {
            write!(f, "-{}", self.last)?;
        }
        write!(f, "/{}", self.proto)
    }
}

impl Serialize for Port {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl Port {
    pub fn parse(text: &str) -> Result<Port, String> {
        let wrong = || {
            format!(
                "{} is not a port. It is written as 8096/tcp, 53/udp, or a range, 6000-6010/tcp.",
                quoted(text)
            )
        };
        let (numbers, proto) = text.split_once('/').ok_or_else(wrong)?;
        let proto = match proto {
            "tcp" => Proto::Tcp,
            "udp" => Proto::Udp,
            _ => return Err(wrong()),
        };
        let number = |text: &str| -> Result<u16, String> {
            if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) || text.starts_with('0')
            {
                return Err(wrong());
            }
            text.parse()
                .map_err(|_| format!("{} is not a port: they go from 1 to 65535.", quoted(text)))
        };
        let (first, last) = match numbers.split_once('-') {
            Some((first, last)) => (number(first)?, number(last)?),
            None => (number(numbers)?, number(numbers)?),
        };
        if first > last {
            return Err(format!(
                "{} is not a range: the lower port comes first.",
                quoted(text)
            ));
        }
        Ok(Port { proto, first, last })
    }

    pub fn covers(&self, other: &Port) -> bool {
        self.proto == other.proto && self.first <= other.first && other.last <= self.last
    }

    pub fn overlaps(&self, other: &Port) -> bool {
        self.proto == other.proto && self.first <= other.last && other.first <= self.last
    }
}

/// The numbers of these ports for a rule, as ranges that do not overlap.
pub fn merged(ports: &[Port]) -> Vec<String> {
    shown(
        &merge(
            ports
                .iter()
                .map(|port| (port.first.into(), port.last.into()))
                .collect(),
        ),
        |n| n.to_string(),
    )
}

/// A block of addresses, or one address with the full length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Block {
    pub address: IpAddr,
    pub length: u8,
}

impl fmt::Display for Block {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.address)?;
        if self.length != bits(self.address) {
            write!(f, "/{}", self.length)?;
        }
        Ok(())
    }
}

fn bits(address: IpAddr) -> u8 {
    if address.is_ipv4() {
        32
    } else {
        128
    }
}

impl Block {
    pub fn parse(text: &str) -> Result<Block, String> {
        let wrong = || {
            let hint = if text.contains(['[', ']']) {
                " Write it without the brackets."
            } else if text.contains('%') {
                " Write it without the network's name after the %."
            } else {
                ""
            };
            format!("{} is not an address. It is written as 192.168.1.20, 10.8.0.0/24 or fd00::/64.{hint}", quoted(text))
        };
        let (address, length) = match text.split_once('/') {
            Some((address, length)) => (address, Some(length)),
            None => (text, None),
        };
        let address: IpAddr = address.parse().map_err(|_| wrong())?;
        let length = match length {
            None => bits(address),
            Some(mask) if mask.parse::<Ipv4Addr>().is_ok() && address.is_ipv4() => {
                let mask = u32::from(mask.parse::<Ipv4Addr>().map_err(|_| wrong())?);
                let hint = if mask.leading_ones() + mask.trailing_zeros() == 32 {
                    format!(" Write it as {address}/{}.", mask.leading_ones())
                } else {
                    String::new()
                };
                return Err(format!(
                    "{} has a netmask where the length of the block belongs.{hint}",
                    quoted(text)
                ));
            }
            Some(length)
                if !length.is_empty()
                    && length.bytes().all(|b| b.is_ascii_digit())
                    && (length == "0" || !length.starts_with('0')) =>
            {
                length
                    .parse()
                    .ok()
                    .filter(|length| *length <= bits(address))
                    .ok_or_else(wrong)?
            }
            Some(_) => return Err(wrong()),
        };
        if length == 0 {
            return Err(format!(
                "{} is every address. The word for that is \"anywhere\".",
                quoted(text)
            ));
        }
        if let IpAddr::V6(v6) = address {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return Err(format!("{} is an IPv4 address in the clothes of an IPv6 one, and no packet carries it. Write it as {v4}.", quoted(text)));
            }
        }
        if (address.is_unspecified() && length == bits(address)) || address.is_multicast() {
            return Err(format!("{} is not the address of a device.", quoted(text)));
        }
        let block = Block { address, length };
        let first = match address {
            IpAddr::V4(_) => IpAddr::V4(Ipv4Addr::from(block.range().0 as u32)),
            IpAddr::V6(_) => IpAddr::V6(Ipv6Addr::from(block.range().0)),
        };
        if first != address {
            return Err(format!(
                "{} is unclear. The block is {first}/{length}; the one address is {address}.",
                quoted(text)
            ));
        }
        Ok(block)
    }

    /// The first and the last address as numbers.
    pub fn range(&self) -> (u128, u128) {
        let (address, bits) = match self.address {
            IpAddr::V4(v4) => (u128::from(u32::from(v4)), 32),
            IpAddr::V6(v6) => (u128::from(v6), 128),
        };
        let free = bits - u32::from(self.length);
        let rest = if free >= 128 {
            u128::MAX
        } else {
            (1u128 << free) - 1
        };
        (address & !rest, address | rest)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum From {
    Anywhere,
    Private,
    Multicast,
    Addresses(Vec<Block>),
}

pub const FROM_VALUES: &str = "`private`: addresses that are never on the internet, such as those of the devices on the network this computer is in, \
     also in a café. `anywhere`: every network this computer is in, also the internet if it reaches this computer. \
     A list of addresses, such as [\"192.168.1.20\", \"10.8.0.0/24\"]: only those. \
     `multicast`: only discovery on the network, such as mDNS.";

impl From {
    pub fn word(text: &str) -> Option<From> {
        match text {
            "anywhere" => Some(From::Anywhere),
            "private" => Some(From::Private),
            "multicast" => Some(From::Multicast),
            _ => None,
        }
    }

    pub fn list<'a>(items: impl Iterator<Item = &'a str>) -> Result<From, String> {
        let mut blocks: Vec<Block> = Vec::new();
        for item in items {
            blocks.push(Block::parse(item)?);
        }
        if blocks.is_empty() {
            return Err("The list of addresses is empty.".into());
        }
        Ok(From::Addresses(blocks))
    }

    pub fn json(&self) -> Value {
        match self {
            From::Anywhere => json!("anywhere"),
            From::Private => json!("private"),
            From::Multicast => json!("multicast"),
            From::Addresses(blocks) => {
                json!(blocks.iter().map(ToString::to_string).collect::<Vec<_>>())
            }
        }
    }

    pub fn words(&self) -> String {
        match self {
            From::Anywhere => "everyone".into(),
            From::Private => "private addresses".into(),
            From::Multicast => "discovery on the network".into(),
            From::Addresses(blocks) if blocks.len() > 4 => {
                format!("{} listed addresses", blocks.len())
            }
            From::Addresses(blocks) => blocks
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", "),
        }
    }

    pub fn senders(&self) -> Senders {
        match self {
            From::Anywhere => Senders {
                all: true,
                ..Senders::default()
            },
            From::Multicast => Senders {
                multicast: true,
                ..Senders::default()
            },
            From::Private => Senders::of(&private()),
            From::Addresses(blocks) => Senders::of(blocks),
        }
    }
}

impl Serialize for From {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.json().serialize(serializer)
    }
}

/// The addresses that are never on the internet.
pub fn private() -> Vec<Block> {
    let v4 = |a, b, length| Block {
        address: Ipv4Addr::new(a, b, 0, 0).into(),
        length,
    };
    let v6 = |a, length| Block {
        address: Ipv6Addr::new(a, 0, 0, 0, 0, 0, 0, 0).into(),
        length,
    };
    vec![
        v4(10, 0, 8),
        v4(172, 16, 12),
        v4(192, 168, 16),
        v4(169, 254, 16),
        v6(0xfc00, 7),
        v6(0xfe80, 10),
    ]
}

/// Who an opening lets in, as ranges that neither overlap nor touch.
#[derive(Debug, Clone, Default)]
pub struct Senders {
    pub all: bool,
    pub multicast: bool,
    v4: Vec<(u128, u128)>,
    v6: Vec<(u128, u128)>,
}

impl Senders {
    fn of(blocks: &[Block]) -> Senders {
        let side = |v4: bool| {
            merge(
                blocks
                    .iter()
                    .filter(|b| b.address.is_ipv4() == v4)
                    .map(Block::range)
                    .collect(),
            )
        };
        Senders {
            v4: side(true),
            v6: side(false),
            ..Senders::default()
        }
    }

    pub fn and(mut self, other: Senders) -> Senders {
        self.all |= other.all;
        self.multicast |= other.multicast;
        self.v4.extend(other.v4);
        self.v6.extend(other.v6);
        self.v4 = merge(self.v4);
        self.v6 = merge(self.v6);
        self
    }

    pub fn covers(&self, other: &Senders) -> bool {
        let inside = |ours: &[(u128, u128)], theirs: &[(u128, u128)]| {
            theirs
                .iter()
                .all(|(first, last)| ours.iter().any(|(a, b)| a <= first && last <= b))
        };
        self.all
            || (!other.all
                && (self.multicast || !other.multicast)
                && inside(&self.v4, &other.v4)
                && inside(&self.v6, &other.v6))
    }

    pub fn has(&self, address: IpAddr) -> bool {
        self.covers(&Senders::of(&[Block {
            address,
            length: bits(address),
        }]))
    }

    /// The ranges for a rule, printed from numbers.
    pub fn v4(&self) -> Vec<String> {
        shown(&self.v4, |n| Ipv4Addr::from(n as u32).to_string())
    }

    pub fn v6(&self) -> Vec<String> {
        shown(&self.v6, |n| Ipv6Addr::from(n).to_string())
    }
}

fn shown(ranges: &[(u128, u128)], print: impl Fn(u128) -> String) -> Vec<String> {
    ranges
        .iter()
        .map(|&(a, b)| {
            if a == b {
                print(a)
            } else {
                format!("{}-{}", print(a), print(b))
            }
        })
        .collect()
}

/// The same numbers as ranges in order that neither overlap nor touch.
pub fn merge(mut ranges: Vec<(u128, u128)>) -> Vec<(u128, u128)> {
    ranges.sort_unstable();
    let mut merged: Vec<(u128, u128)> = Vec::new();
    for (first, last) in ranges {
        match merged.last_mut() {
            Some(before) if first <= before.1.saturating_add(1) => before.1 = before.1.max(last),
            _ => merged.push((first, last)),
        }
    }
    merged
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Opening {
    pub port: Port,
    pub from: From,
    pub why: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
}

pub fn check_from(port: &Port, from: &From) -> Result<(), String> {
    if *from == From::Multicast && port.proto == Proto::Tcp {
        return Err("`multicast` is for udp only: tcp has no multicast.".into());
    }
    Ok(())
}

pub fn check_why(why: &str) -> Result<(), String> {
    if why.trim().is_empty() {
        return Err("`why` is empty. Say in one line what this opening is for.".into());
    }
    if why.chars().any(crate::answer::steers) {
        return Err("`why` has a line break or another invisible control character. It is one line of plain words.".into());
    }
    Ok(())
}

/// Whether the openings together let in all of `from` on all of `port`.
pub fn covered(openings: &[Opening], port: &Port, from: &From) -> bool {
    let wanted = from.senders();
    let touching: Vec<&Opening> = openings.iter().filter(|o| o.port.overlaps(port)).collect();
    // Who gets in changes only where an opening starts or has ended.
    let mut starts = vec![u32::from(port.first)];
    for opening in &touching {
        starts.push(u32::from(opening.port.first));
        starts.push(u32::from(opening.port.last) + 1);
    }
    starts.retain(|start| (u32::from(port.first)..=u32::from(port.last)).contains(start));
    starts.sort_unstable();
    starts.dedup();
    starts.iter().all(|&start| {
        touching
            .iter()
            .filter(|o| (u32::from(o.port.first)..=u32::from(o.port.last)).contains(&start))
            .fold(Senders::default(), |all, o| all.and(o.from.senders()))
            .covers(&wanted)
    })
}

/// What somebody wrote, for a sentence about it: short, and with the invisible
/// characters visible.
pub fn quoted(text: &str) -> String {
    let mut short: String = text.chars().take(60).collect();
    if short.len() < text.len() {
        short.push('…');
    }
    let mut shown = String::from("\"");
    for c in short.chars() {
        if c.is_control()
            || crate::answer::steers(c)
            || matches!(
                c,
                '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' | '\u{a0}' | '\u{ad}'
            )
        {
            shown += &format!("<U+{:04X}>", u32::from(c));
        } else {
            shown.push(c);
        }
    }
    shown.push('"');
    shown
}
