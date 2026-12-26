//! Who a rule is about: senders, and whether what they send goes to this
//! computer or to a group. Exact sets, so that an opening can be compared with
//! what firewalld let in.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use crate::opening::{merge, private, Block, From, Proto};

/// The first and the last address, as numbers.
pub type Range = (u128, u128);

/// IPv4 and IPv6 senders to this computer, then the same to a group.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Region([Vec<Range>; 4]);

const LAST: [u128; 4] = [u32::MAX as u128, u128::MAX, u32::MAX as u128, u128::MAX];
const GROUPS4: Range = (0xe000_0000, 0xefff_ffff);
const GROUPS6: Range = (0xff << 120, u128::MAX);
/// More separate ranges than this are not written as an opening: each is a
/// rule of its own.
const RANGES: usize = 500;
const BLOCKS: usize = 20_000;

impl Region {
    pub fn everybody() -> Region {
        Region(LAST.map(|last| vec![(0, last)]))
    }

    /// These addresses, whatever they send to.
    pub fn of(v4: Vec<Range>, v6: Vec<Range>) -> Region {
        let (v4, v6) = (merge(v4), merge(v6));
        Region([v4.clone(), v6.clone(), v4, v6])
    }

    /// Only the parts that `keep` says, in the order of the type.
    pub fn parts(&self, keep: [bool; 4]) -> Region {
        let mut parts = self.clone();
        for (part, keep) in parts.0.iter_mut().zip(keep) {
            if !keep {
                part.clear();
            }
        }
        parts
    }

    fn each(
        &self,
        other: &Region,
        both: impl Fn(&[Range], &[Range], u128) -> Vec<Range>,
    ) -> Region {
        Region(std::array::from_fn(|i| {
            both(&self.0[i], &other.0[i], LAST[i])
        }))
    }

    pub fn or(&self, other: &Region) -> Region {
        self.each(other, |a, b, _| merge([a, b].concat()))
    }

    pub fn and(&self, other: &Region) -> Region {
        self.each(other, |a, b, _| common(a, b))
    }

    pub fn without(&self, other: &Region) -> Region {
        self.each(other, |a, b, last| {
            // What lies between the ranges of `b`.
            let mut between = Vec::new();
            let mut next = Some(0);
            for &(first, end) in b {
                if let Some(start) = next.filter(|start| *start < first) {
                    between.push((start, first - 1));
                }
                next = end.checked_add(1).filter(|start| *start <= last);
            }
            between.extend(next.map(|start| (start, last)));
            common(a, &between)
        })
    }

    pub fn is_nobody(&self) -> bool {
        self.0.iter().all(Vec::is_empty)
    }

    pub fn within(&self, other: &Region) -> bool {
        self.without(other).is_nobody()
    }

    /// TCP has no groups: what is said about this computer is all there is.
    pub fn for_proto(self, proto: Proto) -> Region {
        match proto {
            Proto::Udp => self,
            Proto::Tcp => {
                let [v4, v6, ..] = self.0;
                Region([v4.clone(), v6.clone(), v4, v6])
            }
        }
    }

    /// The openings that let these in and nobody else, and whom they let in:
    /// less than `self` where the file has no way to say it.
    pub fn openings(&self, proto: Proto) -> (Vec<From>, Region) {
        let everybody = Region::everybody();
        if *self == everybody {
            return (vec![From::Anywhere], everybody);
        }
        let mut found = Vec::new();
        let mut granted = Region::default();
        let v4 = common(&self.0[0], &self.0[2]);
        let v6 = common(&self.0[1], &self.0[3]);
        let ranges = v4.len() + v6.len();
        let blocks: Vec<Block> = [(&v4, true), (&v6, false)]
            .into_iter()
            .flat_map(|(ranges, v4)| blocks(ranges, v4))
            .collect();
        let wide = v4.iter().chain(&v6).filter(|(a, b)| a != b).count();
        if ranges > 0 && wide <= RANGES && !blocks.is_empty() && blocks.len() <= BLOCKS {
            let whole = private();
            let word = blocks.len() == whole.len() && whole.iter().all(|one| blocks.contains(one));
            found.push(if word {
                From::Private
            } else {
                From::Addresses(blocks)
            });
            granted = Region::of(v4, v6);
        }
        let groups = everybody.parts([false, false, true, true]);
        if proto == Proto::Udp && groups.within(self) {
            found.push(From::Multicast);
            granted = granted.or(&groups);
        }
        (found, granted)
    }

    /// For a sentence: everybody but these few, if it is that.
    pub fn all_but(&self) -> Option<String> {
        let gone = Region::everybody().without(self);
        let (v4, v6) = (
            common(&gone.0[0], &gone.0[2]),
            common(&gone.0[1], &gone.0[3]),
        );
        let few: Vec<String> = [(&v4, true), (&v6, false)]
            .into_iter()
            .flat_map(|(ranges, v4)| blocks(ranges, v4))
            .map(|block| block.to_string())
            .collect();
        (!few.is_empty()
            && few.len() <= 4
            && *self == Region::everybody().without(&Region::of(v4, v6)))
        .then(|| few.join(", "))
    }
}

fn common(a: &[Range], b: &[Range]) -> Vec<Range> {
    let (mut i, mut j) = (0, 0);
    let mut found = Vec::new();
    while let (Some(x), Some(y)) = (a.get(i), b.get(j)) {
        let (first, last) = (x.0.max(y.0), x.1.min(y.1));
        if first <= last {
            found.push((first, last));
        }
        if x.1 < y.1 {
            i += 1;
        } else {
            j += 1;
        }
    }
    found
}

/// The ranges as blocks. Addresses that no device has are left out, as the
/// file refuses them.
fn blocks(ranges: &[Range], v4: bool) -> Vec<Block> {
    let (bits, last, groups) = if v4 {
        (32, LAST[0], GROUPS4)
    } else {
        (128, LAST[1], GROUPS6)
    };
    let address = |number: u128| {
        if v4 {
            IpAddr::V4(Ipv4Addr::from(number as u32))
        } else {
            IpAddr::V6(Ipv6Addr::from(number))
        }
    };
    if ranges == [(0, last)] {
        // One block for everything would be the word "anywhere".
        return [0, last / 2 + 1]
            .map(|half| Block {
                address: address(half),
                length: 1,
            })
            .into();
    }
    let mut parts = Vec::new();
    for &(first, end) in ranges {
        if first < groups.0 {
            parts.push((first, end.min(groups.0 - 1)));
        }
        if end > groups.1 {
            parts.push((first.max(groups.1 + 1), end));
        }
    }
    let mut found = Vec::new();
    for (mut first, end) in parts {
        loop {
            // The largest block that starts here and does not go past the end.
            let mut free = first.trailing_zeros().min(bits - 1);
            while first + ((1 << free) - 1) > end {
                free -= 1;
            }
            let block = Block {
                address: address(first),
                length: (bits - free) as u8,
            };
            if Block::parse(&block.to_string()).is_ok() {
                found.push(block);
            }
            let next = first + ((1 << free) - 1);
            if next >= end || found.len() > BLOCKS {
                break;
            }
            first = next + 1;
        }
    }
    found
}

/// An address or a block as firewalld takes it, also with a netmask or with an
/// address inside the block: whether it is IPv4, and the range.
pub fn addresses(text: &str) -> Option<(bool, Range)> {
    let text = text.trim();
    if let Some((first, last)) = text.split_once('-') {
        let ((v4, first), (same, last)) = (addresses(first)?, addresses(last)?);
        return (v4 == same && first.0 <= last.1).then_some((v4, (first.0, last.1)));
    }
    let (address, length) = match text.split_once('/') {
        Some((address, length)) => (address, Some(length)),
        None => (text, None),
    };
    let address: IpAddr = address.parse().ok()?;
    let (number, bits, last) = match address {
        IpAddr::V4(v4) => (u128::from(u32::from(v4)), 32, LAST[0]),
        IpAddr::V6(v6) => (u128::from(v6), 128, LAST[1]),
    };
    let length: u32 = match length {
        None => bits,
        Some(length) => match (length.parse::<u32>(), length.parse::<Ipv4Addr>()) {
            (Ok(length), _) if length <= bits => length,
            (_, Ok(mask)) if address.is_ipv4() => {
                let mask = u32::from(mask);
                (mask.leading_ones() + mask.trailing_zeros() >= 32).then(|| mask.leading_ones())?
            }
            _ => return None,
        },
    };
    let rest = if length == 0 {
        last
    } else {
        (1 << (bits - length)) - 1
    };
    Some((address.is_ipv4(), (number & !rest & last, number | rest)))
}

/// Whether the range is groups only, and whether it is all of them.
pub fn groups(v4: bool, range: Range) -> (bool, bool) {
    let all = if v4 { GROUPS4 } else { GROUPS6 };
    (all.0 <= range.0 && range.1 <= all.1, all == range)
}
