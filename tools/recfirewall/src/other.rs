//! The tables of other programs: the ports they publish, and whether they
//! refuse a connection.

use std::collections::BTreeSet;
use std::net::IpAddr;

use serde::Serialize;
use serde_json::Value;

use crate::answer::clean;
use crate::nft::{object, other_tables};
use crate::opening::{Port, Proto};

#[derive(Debug, Clone, Serialize)]
pub struct OtherTable {
    /// Its family and name, as `nft list table` takes them.
    pub table: String,
    /// The program, when the table's name tells it.
    pub program: Option<&'static str>,
    /// Open past the file.
    pub ports: Vec<Port>,
}

pub fn tables(items: &[Value]) -> Vec<OtherTable> {
    other_tables(items)
        .into_iter()
        .map(|(family, name)| {
            let own: Vec<&Value> = items
                .iter()
                .filter_map(|item| object(item))
                .filter(|(_, body)| body["family"] == *family && body["table"] == *name)
                .map(|(_, body)| body)
                .collect();
            let ports = own
                .iter()
                .filter_map(|body| body["expr"].as_array())
                .filter(|expr| publishes(expr))
                .flat_map(|expr| ports_of(expr))
                .collect::<BTreeSet<_>>();
            OtherTable {
                table: clean(&format!("{family} {name}")),
                program: program_of(&name, &own),
                ports: ports.into_iter().collect(),
            }
        })
        .collect()
}

fn program_of(name: &str, own: &[&Value]) -> Option<&'static str> {
    let chain = |start: &str| {
        own.iter().any(|body| {
            body["name"]
                .as_str()
                .is_some_and(|name| name.starts_with(start))
        })
    };
    if name.starts_with("netavark") || chain("NETAVARK") {
        Some("Podman")
    } else if name.starts_with("docker") || chain("DOCKER") {
        Some("Docker")
    } else if name.starts_with("libvirt") || chain("LIBVIRT") {
        Some("libvirt")
    } else if name == "firewalld" {
        Some("firewalld")
    } else {
        None
    }
}

/// A rule that sends a connection on to another address.
fn publishes(expr: &[Value]) -> bool {
    expr.iter().filter_map(object).any(|(kind, body)| {
        matches!(kind, "dnat" | "redirect")
            || (kind == "xt" && matches!(body["name"].as_str(), Some("DNAT" | "REDIRECT")))
    })
}

fn ports_of(expr: &[Value]) -> Vec<Port> {
    let matches = || expr.iter().filter_map(|item| item.get("match"));
    let proto = matches()
        .find(|m| m["left"]["meta"]["key"] == "l4proto")
        .and_then(|m| proto_of(&m["right"]));
    let mut ports = Vec::new();
    for found in matches().filter(|m| m["left"]["payload"]["field"] == "dport" && m["op"] == "==") {
        let Some(proto) = proto_of(&found["left"]["payload"]["protocol"]).or(proto) else {
            continue;
        };
        let right = &found["right"];
        let values = right["set"]
            .as_array()
            .map_or_else(|| std::slice::from_ref(right), Vec::as_slice);
        ports.extend(values.iter().filter_map(range).map(|(first, last)| Port {
            proto,
            first,
            last,
        }));
    }
    ports
}

fn proto_of(value: &Value) -> Option<Proto> {
    match value.as_str()? {
        "tcp" => Some(Proto::Tcp),
        "udp" => Some(Proto::Udp),
        _ => None,
    }
}

fn range(value: &Value) -> Option<(u16, u16)> {
    let number = |value: &Value| u16::try_from(value.as_u64()?).ok();
    match value["range"].as_array().map(Vec::as_slice) {
        Some([first, last]) => Some((number(first)?, number(last)?)),
        _ => number(value).map(|port| (port, port)),
    }
}

// ---------------------------------------------------- does it refuse this one

/// A new connection from outside to a port of this computer.
pub struct Packet {
    pub port: Port,
    pub from: Option<IpAddr>,
    /// It is published, so it is sent on before the rules for this computer.
    pub published: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Is {
    Yes,
    No,
    /// It depends on something this program does not know, such as the
    /// network the connection comes in on.
    Unsure,
}

pub struct Judgement {
    /// `family name` of the tables that refuse it.
    pub refuse: Vec<String>,
    /// And of those that may.
    pub may_refuse: Vec<String>,
}

pub fn judge(items: &[Value], packet: &Packet) -> Judgement {
    let mut judgement = Judgement {
        refuse: Vec::new(),
        may_refuse: Vec::new(),
    };
    for (family, table) in other_tables(items) {
        if !matches!(family.as_str(), "inet" | "ip" | "ip6") {
            continue;
        }
        match (family.as_str(), packet.from) {
            ("ip", Some(IpAddr::V6(_))) | ("ip6", Some(IpAddr::V4(_))) => continue,
            _ => {}
        }
        let own: Vec<(&str, &Value)> = items
            .iter()
            .filter_map(object)
            .filter(|(_, body)| body["family"] == *family && body["table"] == *table)
            .collect();
        let walk = Walk { own: &own, packet };
        let mut worst = Is::No;
        for (_, chain) in own.iter().filter(|(kind, _)| *kind == "chain") {
            if chain["type"] != "filter"
                || !(chain["hook"] == "prerouting"
                    || (chain["hook"] == "input" && !packet.published))
            {
                continue;
            }
            match walk.base(chain) {
                Is::Yes => worst = Is::Yes,
                Is::Unsure if worst == Is::No => worst = Is::Unsure,
                _ => {}
            }
        }
        let name = clean(&format!("{family} {table}"));
        match worst {
            Is::Yes => judgement.refuse.push(name),
            Is::Unsure => judgement.may_refuse.push(name),
            Is::No => {}
        }
    }
    judgement
}

struct Walk<'a> {
    own: &'a [(&'a str, &'a Value)],
    packet: &'a Packet,
}

/// What happened in a chain so far.
#[derive(Default)]
struct Seen {
    may_accept: bool,
    may_refuse: bool,
}

/// How a chain ends for this packet, when that is certain.
#[derive(PartialEq, Eq, Clone, Copy)]
enum End {
    Accept,
    Refuse,
    Falls,
}

impl Walk<'_> {
    /// Whether a base chain refuses the packet.
    fn base(&self, chain: &Value) -> Is {
        let mut seen = Seen::default();
        let mut end = self.chain(&chain["name"], &mut seen, 0);
        if end == End::Falls {
            end = if chain["policy"] == "drop" {
                End::Refuse
            } else {
                End::Accept
            };
        }
        match end {
            End::Refuse if !seen.may_accept => Is::Yes,
            End::Accept if !seen.may_refuse => Is::No,
            _ => Is::Unsure,
        }
    }

    fn chain(&self, name: &Value, seen: &mut Seen, depth: usize) -> End {
        // The kernel allows 16 jumps.
        if depth > 16 {
            seen.may_refuse = true;
            return End::Falls;
        }
        let rules = self
            .own
            .iter()
            .filter(|(kind, body)| *kind == "rule" && body["chain"] == *name);
        for (_, rule) in rules {
            let mut holds = Is::Yes;
            for (kind, body) in rule["expr"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(object)
            {
                match kind {
                    "match" => match self.matches(body) {
                        Is::No => holds = Is::No,
                        Is::Unsure if holds == Is::Yes => holds = Is::Unsure,
                        _ => {}
                    },
                    "xt" if body["type"] == "match" => {
                        if holds == Is::Yes {
                            holds = Is::Unsure;
                        }
                    }
                    "limit" | "vmap" | "ct count" | "quota" if holds == Is::Yes => {
                        holds = Is::Unsure
                    }
                    _ => {}
                }
                if holds == Is::No {
                    break;
                }
                let end = match kind {
                    "accept" => End::Accept,
                    "drop" | "reject" => End::Refuse,
                    "return" if holds == Is::Yes => return End::Falls,
                    "vmap" => {
                        // Which of its verdicts counts is not followed.
                        let text = body.to_string();
                        seen.may_refuse |= ["\"drop\"", "\"jump\"", "\"goto\""]
                            .iter()
                            .any(|word| text.contains(word));
                        seen.may_accept |= ["\"accept\"", "\"jump\"", "\"goto\""]
                            .iter()
                            .any(|word| text.contains(word));
                        End::Falls
                    }
                    "jump" | "goto" => {
                        let end = self.chain(&body["target"], seen, depth + 1);
                        if kind == "goto" && end == End::Falls && holds == Is::Yes {
                            return End::Falls;
                        }
                        end
                    }
                    _ => End::Falls,
                };
                match (end, holds) {
                    (End::Falls, _) => {}
                    (end, Is::Yes) => return end,
                    (End::Accept, _) => seen.may_accept = true,
                    (End::Refuse, _) => seen.may_refuse = true,
                }
            }
        }
        End::Falls
    }

    fn matches(&self, body: &Value) -> Is {
        let left = &body["left"];
        let right = &body["right"];
        let yes = |yes: bool| if yes { Is::Yes } else { Is::No };
        let family = self
            .packet
            .from
            .map(|from| if from.is_ipv4() { "ipv4" } else { "ipv6" });
        let proto = self.packet.port.proto.to_string();
        let found = if let Some(payload) = left.get("payload") {
            let protocol = payload["protocol"].as_str().unwrap_or_default();
            match (protocol, payload["field"].as_str().unwrap_or_default()) {
                ("tcp" | "udp", _) if protocol != proto => return Is::No,
                ("icmp" | "icmpv6", _) => return Is::No,
                ("tcp" | "udp" | "th", "dport") => self.holds(right, &|value| {
                    range(value).map_or(Is::Unsure, |(first, last)| {
                        yes((first..=last).contains(&self.packet.port.first))
                    })
                }),
                ("ip", _) if family == Some("ipv6") => return Is::No,
                ("ip6", _) if family == Some("ipv4") => return Is::No,
                ("ip" | "ip6", "saddr") => match self.packet.from {
                    Some(from) => self.holds(right, &|value| address_in(value, from)),
                    None => Is::Unsure,
                },
                _ => Is::Unsure,
            }
        } else if let Some(key) = left["meta"]["key"].as_str() {
            let equal = |known: &str| {
                self.holds(right, &|value| {
                    value
                        .as_str()
                        .map_or(Is::Unsure, |value| yes(value == known))
                })
            };
            match key {
                "l4proto" => equal(&proto),
                "nfproto" => family.map_or(Is::Unsure, equal),
                // It comes from outside.
                "iif" | "iifname" => match equal("lo") {
                    Is::Yes => return yes(body["op"] == "!="),
                    _ => Is::Unsure,
                },
                _ => Is::Unsure,
            }
        } else if left["ct"]["key"] == "state" {
            let right = right
                .as_array()
                .map_or_else(|| std::slice::from_ref(right), Vec::as_slice);
            right.iter().fold(Is::No, |found, value| {
                either(
                    found,
                    self.holds(value, &|value| {
                        value
                            .as_str()
                            .map_or(Is::Unsure, |value| yes(value == "new"))
                    }),
                )
            })
        } else {
            Is::Unsure
        };
        match (body["op"].as_str(), found) {
            (Some("==" | "in"), found) => found,
            (Some("!="), Is::Yes) => Is::No,
            // "Not from this one network" may still hold.
            (Some("!="), Is::No)
                if !matches!(left["meta"]["key"].as_str(), Some("iif" | "iifname")) =>
            {
                Is::Yes
            }
            _ => Is::Unsure,
        }
    }

    /// Whether one of the values of the right side holds.
    fn holds(&self, right: &Value, one: &dyn Fn(&Value) -> Is) -> Is {
        let many = |values: &Vec<Value>| {
            values.iter().fold(Is::No, |found, value| {
                let value = value
                    .get("elem")
                    .map_or(value, |elem| elem.get("val").unwrap_or(elem));
                either(found, one(value))
            })
        };
        if let Some(values) = right["set"].as_array() {
            return many(values);
        }
        if let Some(name) = right.as_str().and_then(|text| text.strip_prefix('@')) {
            let set = self
                .own
                .iter()
                .find(|(kind, body)| *kind == "set" && body["name"] == *name);
            return set.map_or(Is::Unsure, |(_, body)| {
                body["elem"].as_array().map_or(Is::No, many)
            });
        }
        one(right)
    }
}

/// The stronger of two alternatives: one yes is enough.
fn either(a: Is, b: Is) -> Is {
    match (a, b) {
        (Is::Yes, _) | (_, Is::Yes) => Is::Yes,
        (Is::Unsure, _) | (_, Is::Unsure) => Is::Unsure,
        _ => Is::No,
    }
}

fn address_in(value: &Value, address: IpAddr) -> Is {
    let number = |value: &Value| -> Option<(bool, u128)> {
        match value.as_str()?.parse().ok()? {
            IpAddr::V4(v4) => Some((true, u32::from(v4).into())),
            IpAddr::V6(v6) => Some((false, v6.into())),
        }
    };
    let (v4, wanted) = match address {
        IpAddr::V4(v4) => (true, u128::from(u32::from(v4))),
        IpAddr::V6(v6) => (false, v6.into()),
    };
    let ends = || -> Option<(bool, u128, u128)> {
        if let Some([first, last]) = value["range"].as_array().map(Vec::as_slice) {
            return Some((number(first)?.0, number(first)?.1, number(last)?.1));
        }
        if let Some(prefix) = value.get("prefix") {
            let (v4, first) = number(&prefix["addr"])?;
            let free = (if v4 { 32u32 } else { 128 })
                .checked_sub(u32::try_from(prefix["len"].as_u64()?).ok()?)?;
            let rest = 1u128.checked_shl(free).map_or(u128::MAX, |size| size - 1);
            return Some((v4, first, first | rest));
        }
        number(value).map(|(v4, only)| (v4, only, only))
    };
    match ends() {
        Some((family, first, last)) if family == v4 && (first..=last).contains(&wanted) => Is::Yes,
        Some(_) => Is::No,
        None => Is::Unsure,
    }
}
