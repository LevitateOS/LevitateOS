//! firewalld's settings as rules in the order it looked at them, and who a
//! port was open to by them.
//!
//! Some rules depend on things an opening does not know, such as a hardware
//! address or how often somebody tries. So every answer is two: who surely got
//! in, and who may have.

use std::collections::{BTreeMap, BTreeSet};

use super::region::{addresses, groups, Region};
use super::settings::{Settings, Stock};
use super::xml::Element;
use super::{known, FIXED};
use crate::opening::{Port, Proto};

/// Where a rule stands among those of its zone.
type Rank = (u8, i64, Vec<String>);

#[derive(Debug, Clone, Default)]
pub struct Who {
    pub sure: Region,
    pub maybe: Region,
}

impl Who {
    pub fn everybody() -> Who {
        Who::exactly(Region::everybody())
    }

    fn exactly(region: Region) -> Who {
        Who {
            sure: region.clone(),
            maybe: region,
        }
    }

    fn unsure(self) -> Who {
        Who {
            sure: Region::default(),
            ..self
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ports {
    These(Vec<Port>),
    /// Every port, of one of the two or of both.
    Every(Option<Proto>),
    /// Some ports, and not known which.
    Unknown,
}

#[derive(Debug, Clone)]
pub struct Rule {
    pub accept: bool,
    pub ports: Ports,
    pub who: Who,
}

/// The senders that arrive at a list of rules, and those it let in.
#[derive(Debug, Clone)]
pub struct Verdict {
    pub open: Who,
    /// Who came past all rules without an answer.
    pub left: Who,
}

pub fn judge(rules: &[Rule], proto: Proto, port: u16) -> Verdict {
    let one = Port {
        proto,
        first: port,
        last: port,
    };
    let mut open = Who::default();
    let mut left = Who::everybody();
    for rule in rules {
        let sure = match &rule.ports {
            Ports::These(ports) if ports.iter().any(|p| p.covers(&one)) => true,
            Ports::Every(of) if of.is_none_or(|of| of == proto) => true,
            Ports::Unknown => false,
            _ => continue,
        };
        let sure = if sure {
            rule.who.sure.clone()
        } else {
            Region::default()
        };
        if rule.accept {
            open.sure = open.sure.or(&left.sure.and(&sure));
            open.maybe = open.maybe.or(&left.maybe.and(&rule.who.maybe));
        }
        left.sure = left.sure.without(&rule.who.maybe);
        left.maybe = left.maybe.without(&sure);
    }
    Verdict { open, left }
}

/// Which addresses of this computer or which groups a rule is about, for IPv4
/// and for IPv6.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum To {
    Nothing,
    Everything,
    /// Groups: all of them, or some.
    Groups(bool),
    /// Addresses that an opening cannot name.
    Some,
}

/// The senders `from`, as far as they send to `to`.
fn narrowed(from: &Who, to: [To; 2], accept: bool) -> Who {
    let part = |sure: bool| {
        let [v4, v6] = to.map(|to| match to {
            To::Nothing => (false, false),
            To::Everything => (true, true),
            // `multicast` is every group: a program hears those it asked for.
            To::Groups(all) => (false, !sure || all || accept),
            To::Some => (!sure, !sure),
        });
        [v4.0, v6.0, v4.1, v6.1]
    };
    Who {
        sure: from.sure.parts(part(true)),
        maybe: from.maybe.parts(part(false)),
    }
}

/// One piece of a service.
enum Piece {
    Ports(Ports, [To; 2]),
    /// Something without a counterpart, for a person.
    Rest(String),
}

/// `port` as firewalld takes it. `None`: a protocol that is neither.
fn ports(port: &str, proto: &str) -> Option<Ports> {
    if !matches!(proto, "tcp" | "udp") {
        return None;
    }
    let port = match port {
        "ssh" => "22".to_owned(),
        _ => match port.strip_prefix("0-") {
            Some(last) => format!("1-{last}"),
            None => port.to_owned(),
        },
    };
    Some(
        Port::parse(&format!("{port}/{proto}"))
            .map_or(Ports::Unknown, |port| Ports::These(vec![port])),
    )
}

/// `None`: a protocol that has no ports.
fn protocol(name: &str) -> Option<Ports> {
    match name {
        "tcp" | "6" => Some(Ports::Every(Some(Proto::Tcp))),
        "udp" | "17" => Some(Ports::Every(Some(Proto::Udp))),
        _ => None,
    }
}

fn is_icmp(name: &str) -> bool {
    matches!(name, "icmp" | "ipv6-icmp" | "icmpv6" | "1" | "58")
}

fn destination(text: &str) -> To {
    match addresses(text) {
        Some((v4, range)) => match groups(v4, range) {
            (true, all) => To::Groups(all),
            (false, _) if range.0 == 0 && range.1 == whole(v4) => To::Everything,
            _ => To::Some,
        },
        None => To::Some,
    }
}

fn whole(v4: bool) -> u128 {
    if v4 {
        u32::MAX.into()
    } else {
        u128::MAX
    }
}

/// The rules of one zone or policy.
#[derive(Debug, Clone, Default)]
pub struct Set {
    /// What is sent on to another port, before anything else is looked at.
    pub first: Vec<Rule>,
    pub then: Vec<Rule>,
}

/// Turns elements into rules, and says what has no counterpart.
pub struct Maker<'a> {
    pub settings: &'a Settings,
    pub left: Vec<String>,
    pub sets_used: BTreeSet<String>,
}

impl Maker<'_> {
    fn leave(&mut self, line: String) {
        if !self.left.contains(&line) {
            self.left.push(line);
        }
    }

    /// `place`: how a line about it starts, such as: In the zone "public".
    pub fn set(&mut self, place: &str, all: &[Element]) -> anyhow::Result<Set> {
        let mut set = Set::default();
        // The order in which firewalld looks: rules before zero, what refuses,
        // what lets in, rules after zero.
        let mut ranked: BTreeMap<Rank, Vec<Rule>> = BTreeMap::new();
        for (index, element) in all.iter().enumerate() {
            if element.depth != 1 {
                continue;
            }
            let everybody = Who::everybody();
            let anywhere = [To::Everything; 2];
            let mut allow = |pieces: Vec<Piece>, maker: &mut Self| {
                for piece in pieces {
                    match piece {
                        Piece::Ports(ports, to) => {
                            ranked.entry((2, 0, vec![])).or_default().push(Rule {
                                accept: true,
                                ports,
                                who: narrowed(&everybody, to, true),
                            })
                        }
                        Piece::Rest(rest) => maker.leave(format!("{place}: {rest}")),
                    }
                }
            };
            match element.name.as_str() {
                "short" | "description" | "interface" | "source" | "forward" | "ingress-zone"
                | "egress-zone" => {}
                "port" => match ports(element.get("port"), element.get("protocol")) {
                    Some(ports) if ports != Ports::Unknown => {
                        allow(vec![Piece::Ports(ports, anywhere)], self)
                    }
                    _ => self.leave(format!("{place}: {}", element.shown())),
                },
                "protocol" => match protocol(element.get("value")) {
                    Some(ports) => allow(vec![Piece::Ports(ports, anywhere)], self),
                    None if is_icmp(element.get("value")) => {}
                    None => self.leave(format!("{place}: {}", element.shown())),
                },
                "service" => {
                    let pieces = self.service(element.get("name"), 0);
                    allow(pieces, self);
                }
                "forward-port" => {
                    self.leave(format!("{place}: {}", element.shown()));
                    set.first.extend(self.forward(element, &everybody));
                }
                "icmp-block" | "icmp-block-inversion" => self.leave(format!(
                    "{place}: {}. ICMP, such as ping, always comes in here",
                    element.shown()
                )),
                "rule" => {
                    let inside: Vec<&Element> = all[index + 1..]
                        .iter()
                        .take_while(|inner| inner.depth > 1)
                        .collect();
                    let (rank, first, then) = self.rule(place, element, &inside)?;
                    set.first.extend(first);
                    ranked.entry(rank).or_default().extend(then);
                }
                _ => self.leave(format!("{place}: {}", element.shown())),
            }
        }
        set.then = ranked.into_values().flatten().collect();
        Ok(set)
    }

    /// A port that is sent on never reaches the program that listens on it
    /// here. SSH can be behind the port it goes to.
    fn forward(&self, element: &Element, from: &Who) -> Vec<Rule> {
        let port = element.get("port");
        let proto = element.get("protocol");
        let mut rules = Vec::new();
        if element.get("to-addr").is_empty() {
            let to = Some(element.get("to-port")).filter(|to| !to.is_empty());
            rules.extend(ports(to.unwrap_or(port), proto).map(|ports| Rule {
                accept: true,
                ports,
                who: from.clone().unsure(),
            }));
        }
        rules.extend(ports(port, proto).map(|ports| Rule {
            accept: false,
            ports,
            who: from.clone().unsure(),
        }));
        rules
    }

    #[allow(clippy::type_complexity)]
    fn rule(
        &mut self,
        place: &str,
        rule: &Element,
        inside: &[&Element],
    ) -> anyhow::Result<(Rank, Vec<Rule>, Vec<Rule>)> {
        let shown = format!("{place}: {}", rule.shown());
        let find = |names: &[&str]| {
            inside
                .iter()
                .find(|e| e.depth == 2 && names.contains(&e.name.as_str()))
                .copied()
        };
        let source = find(&["source"]);
        let sent_to = find(&["destination"]);
        let what = inside.iter().copied().find(|e| {
            e.depth == 2
                && !matches!(
                    e.name.as_str(),
                    "source"
                        | "destination"
                        | "log"
                        | "nflog"
                        | "audit"
                        | "accept"
                        | "reject"
                        | "drop"
                        | "mark"
                )
        });
        let action = find(&["accept", "reject", "drop", "mark"]);
        // A limit on what is logged changes nothing about who gets in.
        let limited = inside
            .iter()
            .skip_while(|e| !action.is_some_and(|action| std::ptr::eq(**e, action)))
            .skip(1)
            .take_while(|e| e.depth > 2)
            .any(|e| e.name == "limit");

        let family = match rule.get("family") {
            "ipv4" => [true, false],
            "ipv6" => [false, true],
            "" if source.is_none_or(|e| e.get("address").is_empty()) && sent_to.is_none() => {
                [true, true]
            }
            // firewalld refuses such a rule, and all settings with it.
            _ => {
                return Err(
                    Stock(format!("{shown}: it does not say which family it is for")).into(),
                )
            }
        };
        let mut from = Who::exactly(Region::everybody());
        if let Some(source) = source {
            from = if !source.get("address").is_empty() {
                match addresses(source.get("address")) {
                    Some((true, range)) => Who::exactly(Region::of(vec![range], vec![])),
                    Some((false, range)) => Who::exactly(Region::of(vec![], vec![range])),
                    None => from.unsure(),
                }
            } else if !source.get("ipset").is_empty() {
                self.address_set(source.get("ipset"))?
            } else {
                from.unsure()
            };
            if matches!(source.get("invert").to_lowercase().as_str(), "yes" | "true") {
                from = Who {
                    sure: Region::everybody().without(&from.maybe),
                    maybe: Region::everybody().without(&from.sure),
                };
            }
        }
        let keep = [family[0], family[1], family[0], family[1]];
        from = Who {
            sure: from.sure.parts(keep),
            maybe: from.maybe.parts(keep),
        };
        let hardware = source.is_some_and(|e| !e.get("mac").is_empty());

        let mut to = [To::Everything; 2];
        if let Some(sent_to) = sent_to {
            let address = sent_to.get("address");
            to = if address.is_empty() || !sent_to.get("invert").is_empty() {
                [To::Some; 2]
            } else {
                [destination(address); 2]
            };
        }

        let priority: i64 = rule.get("priority").parse().unwrap_or(0);
        let accept = action.is_some_and(|action| action.name == "accept");
        let rank = match (priority, accept) {
            (..=-1, _) => (0, priority),
            (0, false) => (1, 0),
            (0, true) => (2, 0),
            _ => (3, priority),
        };
        // With the same priority: not in the order of the file, but by family,
        // whom it is about, what it is about and what it does, in this order.
        let part = |element: Option<&Element>, name: &str, fields: &[&str]| {
            let mut words = vec![element.map_or(String::new(), |_| format!("1{name}"))];
            words.extend(fields.iter().map(|field| {
                let value = element.map_or("", |e| e.get(field));
                if *field == "invert" {
                    let yes = matches!(value.to_lowercase().as_str(), "yes" | "true");
                    return if yes { "1" } else { "0" }.into();
                }
                value.to_owned()
            }));
            words
        };
        let kind_order = match what.map_or("", |what| what.name.as_str()) {
            "forward-port" => "1",
            "icmp-block" => "2",
            "icmp-type" => "3",
            "masquerade" => "4",
            "port" => "5",
            "protocol" => "6",
            "service" => "7",
            "source-port" => "8",
            _ => "9",
        };
        let log = find(&["log", "nflog"]);
        let order = [
            vec![rule.get("family").to_owned()],
            part(source, "", &["address", "mac", "ipset", "invert"]),
            part(sent_to, "", &["address", "ipset", "invert"]),
            part(what, kind_order, &["name", "port", "value", "protocol"]),
            part(log, log.map_or("", |log| &log.name), &["prefix", "level"]),
            part(find(&["audit"]), "", &[]),
            part(action, action.map_or("", |action| &action.name), &[]),
        ];
        let rank = (rank.0, rank.1, order.concat());
        let kind = what.map_or("", |what| what.name.as_str());
        if let ("forward-port", Some(what)) = (kind, what) {
            self.leave(shown);
            return Ok((rank, self.forward(what, &from), vec![]));
        }
        let decides = action.is_some_and(|action| action.name != "mark");
        if !decides || matches!(kind, "masquerade" | "tcp-mss-clamp" | "icmp-block") {
            self.leave(if kind == "icmp-block" {
                format!("{shown}. ICMP, such as ping, always comes in here")
            } else {
                shown
            });
            return Ok((rank, vec![], vec![]));
        }
        if find(&["log", "nflog", "audit"]).is_some() {
            self.leave(format!("{shown}. Nothing is logged here"));
        }

        let mut unsure = limited || hardware;
        let mut pieces = Vec::new();
        let everything = [To::Everything; 2];
        match (kind, what) {
            ("", _) => pieces.push((Ports::Every(None), everything)),
            ("port", Some(what)) => match ports(what.get("port"), what.get("protocol")) {
                Some(ports) => {
                    unsure |= ports == Ports::Unknown;
                    pieces.push((ports, everything));
                }
                None => self.leave(shown.clone()),
            },
            ("protocol", Some(what)) => match protocol(what.get("value")) {
                Some(ports) => pieces.push((ports, everything)),
                None if accept && is_icmp(what.get("value")) => {}
                None => self.leave(shown.clone()),
            },
            ("service", Some(what)) => {
                if what.get("name") == FIXED && !accept {
                    self.leave(format!("{shown}. DHCPv6 replies always come in here"));
                }
                for piece in self.service(what.get("name"), 0) {
                    match piece {
                        Piece::Ports(ports, to) => {
                            unsure |= ports == Ports::Unknown;
                            pieces.push((ports, to));
                        }
                        Piece::Rest(rest) => self.leave(format!("{shown}: {rest}")),
                    }
                }
            }
            ("source-port", Some(what)) => {
                if accept {
                    self.leave(shown.clone());
                } else {
                    let of = match what.get("protocol") {
                        "tcp" => Some(Proto::Tcp),
                        "udp" => Some(Proto::Udp),
                        _ => None,
                    };
                    from = from.unsure();
                    pieces.push((Ports::Every(of), everything));
                }
            }
            ("icmp-type", _) => {
                if !accept {
                    self.leave(format!("{shown}. ICMP, such as ping, always comes in here"));
                }
            }
            _ => {
                unsure = true;
                pieces.push((Ports::Unknown, everything));
            }
        }
        if limited || hardware {
            from = from.unsure();
        }
        let then: Vec<Rule> = pieces
            .into_iter()
            .map(|(ports, own)| {
                let to = [0, 1].map(|i| match (to[i], own[i]) {
                    (To::Nothing, _) | (_, To::Nothing) => To::Nothing,
                    (To::Everything, one) | (one, To::Everything) => one,
                    _ => To::Some,
                });
                Rule {
                    accept,
                    ports,
                    who: narrowed(&from, to, accept),
                }
            })
            .collect();
        if unsure || then.iter().any(|rule| rule.who.sure != rule.who.maybe) {
            self.leave(if accept {
                shown
            } else {
                format!("{shown}. What it may have refused stays closed")
            });
        }
        Ok((rank, vec![], then))
    }

    /// The addresses of a set as they are now.
    pub fn address_set(&mut self, name: &str) -> anyhow::Result<Who> {
        self.sets_used.insert(name.to_owned());
        let nobody_knows = Who::everybody().unsure();
        let Some(all) = self.settings.find("ipsets", name)? else {
            return Ok(nobody_knows);
        };
        let kind = all[0].get("type").to_owned();
        let changes = all
            .iter()
            .any(|e| e.name == "option" && e.get("name") == "timeout");
        if !matches!(kind.as_str(), "hash:ip" | "hash:net") || changes {
            return Ok(nobody_knows);
        }
        let (mut v4, mut v6) = (Vec::new(), Vec::new());
        for entry in all.iter().filter(|e| e.name == "entry") {
            match addresses(&entry.text) {
                Some((true, range)) => v4.push(range),
                Some((false, range)) => v6.push(range),
                None => return Ok(nobody_knows),
            }
        }
        Ok(Who::exactly(Region::of(v4, v6)))
    }

    /// The pieces of a service: from the person's own description of it, else
    /// from firewalld's, else from what its name stands for.
    fn service(&self, name: &str, depth: usize) -> Vec<Piece> {
        // Always in: the fixed rules have it.
        if name == FIXED {
            return vec![];
        }
        let rest = |what: &str| Piece::Rest(format!("the service \"{name}\"{what}"));
        // Not known which ports. Only a name that says so can be SSH.
        let unknown = |what: &str| {
            let mut pieces = vec![rest(what)];
            if name.to_lowercase().contains("ssh") {
                pieces.push(Piece::Ports(Ports::Unknown, [To::Everything; 2]));
            }
            pieces
        };
        if name.is_empty() || name.contains('/') || name.starts_with('.') {
            return unknown(" has no usable name");
        }
        if depth > 8 {
            return unknown(" is part of itself");
        }
        let found = match self.settings.find("services", name) {
            Ok(found) => found,
            Err(error) => return unknown(&format!(": {error}")),
        };
        let mut pieces = Vec::new();
        let Some(all) = found else {
            let Some((_, list)) = known::SERVICES.iter().find(|(known, _)| *known == name) else {
                return unknown(", whose ports are not known here");
            };
            for token in list.split(' ') {
                if let Some((kind, value)) = token.split_once(':') {
                    pieces.push(rest(&format!(": {kind} \"{value}\"")));
                    continue;
                }
                let (port, to) = match token.split_once('@') {
                    None => (token, [To::Everything; 2]),
                    Some((port, "multicast4")) => (port, [To::Groups(false), To::Nothing]),
                    Some((port, _)) => (port, [To::Groups(false); 2]),
                };
                if let Ok(port) = Port::parse(port) {
                    pieces.push(Piece::Ports(Ports::These(vec![port]), to));
                }
            }
            return pieces;
        };
        let mut to = [To::Everything; 2];
        for element in all.iter().filter(|e| e.name == "destination") {
            to = ["ipv4", "ipv6"].map(|family| match element.get(family) {
                "" => To::Nothing,
                address => destination(address),
            });
        }
        if to.contains(&To::Some) {
            pieces.push(rest(" is limited to some addresses of this computer"));
        }
        for element in all.iter().filter(|e| e.depth == 1) {
            match element.name.as_str() {
                "short" | "description" | "destination" => {}
                "port" if element.get("port").is_empty() => {
                    pieces.push(rest(&format!(": protocol \"{}\"", element.get("protocol"))))
                }
                "port" => match ports(element.get("port"), element.get("protocol")) {
                    Some(ports) => {
                        if ports == Ports::Unknown {
                            pieces.push(rest(&format!(": {}", element.shown())));
                        }
                        pieces.push(Piece::Ports(ports, to));
                    }
                    None => pieces.push(rest(&format!(": {}", element.shown()))),
                },
                "protocol" => match protocol(element.get("value")) {
                    Some(ports) => pieces.push(Piece::Ports(ports, to)),
                    None if is_icmp(element.get("value")) => {}
                    None => pieces.push(rest(&format!(": protocol \"{}\"", element.get("value")))),
                },
                // Another service that belongs to this one.
                "include" => pieces.extend(self.service(element.get("service"), depth + 1)),
                // The ports are taken over; what helps the kernel to follow an
                // old protocol has no counterpart.
                _ => pieces.push(rest(&format!(": {}", element.shown()))),
            }
        }
        pieces
    }
}

/// The rules somebody wrote past the zones, in the words of iptables. They
/// were looked at first. What they let in still had to pass the zones, or not:
/// that is not known, so it counts for SSH only.
pub fn direct(all: &[Element]) -> Vec<Rule> {
    let mut found = Vec::new();
    for element in all
        .iter()
        .filter(|e| matches!(e.name.as_str(), "rule" | "passthrough"))
    {
        let mut words = element
            .text
            .split_whitespace()
            .map(|word| word.trim_matches(['"', '\'']));
        let mut table = element.get("table").to_owned();
        let mut chain = element.get("chain").to_owned();
        let family = match element.get("ipv") {
            "ipv4" => [true, false, true, false],
            "ipv6" => [false, true, false, true],
            _ => continue,
        };
        let (mut unsure, mut about_new) = (false, true);
        let mut from = Region::everybody();
        let mut proto = None;
        let mut other_proto = false;
        let mut listed: Option<Vec<String>> = None;
        let mut action = String::new();
        while let Some(word) = words.next() {
            match word {
                "-t" | "--table" => table = words.next().unwrap_or_default().into(),
                "-A" | "-I" | "--append" | "--insert" => {
                    chain = words.next().unwrap_or_default().into()
                }
                "-P" | "--policy" => {
                    chain = words.next().unwrap_or_default().into();
                    action = words
                        .next()
                        .filter(|action| *action != "ACCEPT")
                        .unwrap_or_default()
                        .into();
                    unsure = true;
                }
                "-s" | "--source" | "--src" => {
                    let (mut v4, mut v6, mut names) = (Vec::new(), Vec::new(), false);
                    for one in words.next().unwrap_or_default().split(',') {
                        match addresses(one) {
                            Some((true, range)) => v4.push(range),
                            Some((false, range)) => v6.push(range),
                            None => names = true,
                        }
                    }
                    unsure |= names;
                    if !names {
                        from = Region::of(v4, v6);
                    }
                }
                "-p" | "--protocol" => match words.next().unwrap_or_default() {
                    "tcp" | "6" => proto = Some(Proto::Tcp),
                    "udp" | "17" => proto = Some(Proto::Udp),
                    "all" | "0" => {}
                    _ => other_proto = true,
                },
                "--dport" | "--dports" | "--destination-port" | "--destination-ports" => {
                    listed = Some(
                        words
                            .next()
                            .unwrap_or_default()
                            .split(',')
                            .map(|port| port.replace(':', "-"))
                            .collect(),
                    )
                }
                "-m" | "--match" => {
                    let name = words.next().unwrap_or_default();
                    unsure |= !matches!(
                        name,
                        "tcp" | "udp" | "multiport" | "comment" | "conntrack" | "state"
                    );
                }
                "--ctstate" | "--state" => {
                    about_new = words.next().unwrap_or_default().contains("NEW")
                }
                "-j" | "--jump" | "-g" | "--goto" => {
                    action = words.next().unwrap_or_default().into()
                }
                "--comment" | "--reject-with" | "--log-prefix" | "--log-level" => {
                    words.next();
                }
                "!" => {
                    // Everything but what the next two words say.
                    unsure = true;
                    words.next();
                    words.next();
                }
                _ => unsure = true,
            }
        }
        let decides = !matches!(
            action.as_str(),
            "" | "LOG" | "NFLOG" | "MARK" | "CONNMARK" | "RETURN" | "TRACE" | "AUDIT"
        );
        if !decides
            || !about_new
            || other_proto
            || !matches!(table.as_str(), "" | "filter")
            || !(chain.starts_with("INPUT") || chain.is_empty())
        {
            continue;
        }
        let accept = action == "ACCEPT";
        let named = |proto: Proto| -> Ports {
            let Some(listed) = &listed else {
                return Ports::Every(Some(proto));
            };
            listed
                .iter()
                .map(|port| ports(port, &proto.to_string()))
                .try_fold(Vec::new(), |mut all, one| match one {
                    Some(Ports::These(ports)) => {
                        all.extend(ports);
                        Some(all)
                    }
                    _ => None,
                })
                .map_or(Ports::Unknown, Ports::These)
        };
        let who = Who::exactly(from.parts(family));
        // Not a plain refusal: a chain of its own, say.
        let unsure = unsure || accept || !matches!(action.as_str(), "DROP" | "REJECT");
        for proto in proto.map_or(vec![Proto::Tcp, Proto::Udp], |proto| vec![proto]) {
            found.push(Rule {
                accept,
                ports: named(proto),
                who: if unsure {
                    who.clone().unsure()
                } else {
                    who.clone()
                },
            });
        }
    }
    found
}

/// A policy of firewalld for what comes in to this computer.
pub struct Policy {
    pub priority: i64,
    pub name: String,
    pub from: Vec<String>,
    pub set: Set,
}

pub fn policy(maker: &mut Maker, name: &str, all: &[Element]) -> anyhow::Result<Option<Policy>> {
    let zones = |kind: &str| -> Vec<String> {
        all.iter()
            .filter(|e| e.name == kind)
            .map(|e| e.get("name").to_owned())
            .collect()
    };
    if all.iter().any(|e| e.name == "disable") {
        return Ok(None);
    }
    if !zones("egress-zone").iter().any(|zone| zone == "HOST") {
        maker.leave(format!(
            "The policy \"{name}\", which is not about what comes in to this computer ({})",
            maker.settings.path("policies", name).display()
        ));
        return Ok(None);
    }
    let mut set = maker.set(&format!("In the policy \"{name}\""), all)?;
    let end = match all[0].get("target") {
        "" | "CONTINUE" => None,
        "ACCEPT" => Some(true),
        "REJECT" | "DROP" => Some(false),
        other => return Err(Stock(format!("the policy \"{name}\" has the target {other}")).into()),
    };
    set.then.extend(end.map(everything));
    Ok(Some(Policy {
        priority: all[0].get("priority").parse().unwrap_or(-1),
        name: name.to_owned(),
        from: zones("ingress-zone"),
        set,
    }))
}

pub fn everything(accept: bool) -> Rule {
    Rule {
        accept,
        ports: Ports::Every(None),
        who: Who::everybody(),
    }
}
