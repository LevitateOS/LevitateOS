//! From firewalld's zones to openings. An opening holds on every network, a
//! zone on some. So what some networks refused stays closed. SSH is the
//! exception: whoever could sign in still can, and the list says so.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use super::known;
use super::region::Region;
use super::rules::{direct, everything, judge, policy, Maker, Policy, Ports, Rule, Set, Who};
use super::settings::{for_guests, interfaces, more_can_come, ssh_ports, Settings};
use super::xml::{elements, Element};
use crate::opening::{covered, From, Opening, Port, Proto};

struct Zone {
    priority: i64,
    set: Set,
    end: bool,
    /// Bound to a zone by address: whom, and how it is written.
    sources: Vec<(Who, String)>,
    interfaces: Vec<String>,
}

/// A rule list with the senders it is for, in the order firewalld looks.
struct Step {
    who: Who,
    rules: Vec<Rule>,
}

/// What a network in this zone let in.
struct Network {
    zone: String,
    steps: Vec<Step>,
}

impl Network {
    fn open(&self, before: &[Rule], proto: Proto, port: u16) -> Who {
        let mut rest = Who::default();
        for step in self.steps.iter().rev() {
            let own = judge(&step.rules, proto, port).open;
            let (sure, maybe) = (&step.who.sure, &step.who.maybe);
            rest = Who {
                sure: own
                    .sure
                    .and(sure)
                    .or(&rest.sure.without(maybe))
                    .or(&own.sure.and(&rest.sure).and(&maybe.without(sure))),
                maybe: own.maybe.and(maybe).or(&rest.maybe.without(sure)),
            };
        }
        let past = judge(before, proto, port);
        Who {
            sure: rest.sure.and(&past.left.sure).for_proto(proto),
            maybe: rest
                .maybe
                .and(&past.left.maybe)
                .or(&past.open.maybe)
                .for_proto(proto),
        }
    }
}

fn read_zone(maker: &mut Maker, name: &str, all: &[Element]) -> anyhow::Result<Zone> {
    let set = maker.set(&format!("In the zone \"{name}\""), all)?;
    let mut sources = Vec::new();
    let mut names = Vec::new();
    for element in all.iter().filter(|e| e.depth == 1) {
        match element.name.as_str() {
            "source" => {
                let (address, group) = (element.get("address"), element.get("ipset"));
                let who = if group.is_empty() {
                    match super::region::addresses(address) {
                        Some((v4, range)) => {
                            let list = |yes: bool| if yes { vec![range] } else { vec![] };
                            let region = Region::of(list(v4), list(!v4));
                            Who {
                                sure: region.clone(),
                                maybe: region,
                            }
                        }
                        None => Who {
                            sure: Region::default(),
                            maybe: Region::everybody(),
                        },
                    }
                } else {
                    maker.address_set(group)?
                };
                if who.sure != who.maybe {
                    maker.left.push(format!(
                        "The zone \"{name}\" was for {}, which an opening cannot say. What only that zone let in, or only that zone refused, stays closed",
                        element.shown()
                    ));
                }
                let written = if group.is_empty() {
                    address.to_owned()
                } else {
                    format!("ipset:{group}")
                };
                sources.push((who, written));
            }
            "interface" => names.push(element.get("name").to_owned()),
            _ => {}
        }
    }
    let end = match all[0].get("target") {
        "ACCEPT" => {
            maker.left.push(format!(
                "The zone \"{name}\" let everything in (target ACCEPT). That is now every port of tcp and udp; other protocols stay closed. Close what nobody needs"
            ));
            true
        }
        "DROP" => {
            maker.left.push(format!(
                "The zone \"{name}\" refused without an answer (target DROP). recfirewall answers"
            ));
            false
        }
        _ => false,
    };
    Ok(Zone {
        priority: all[0].get("ingress-priority").parse().unwrap_or(0),
        set,
        end,
        sources,
        interfaces: names,
    })
}

/// A zone that nobody changed. Its file went with firewalld.
fn stock(name: &str) -> Option<Vec<Element>> {
    let zone = known::ZONES.iter().find(|zone| zone.name == name)?;
    let system = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let id = system
        .lines()
        .find_map(|line| line.strip_prefix("ID="))
        .map_or("", |id| id.trim_matches('"'));
    let mut text = format!("<zone target=\"{}\">", zone.target);
    for service in zone.services.split_whitespace().chain(
        zone.more
            .iter()
            .filter(|(system, _)| *system == id)
            .map(|(_, service)| *service),
    ) {
        text += &format!("<service name=\"{service}\"/>");
    }
    for (port, proto) in zone
        .ports
        .split_whitespace()
        .filter_map(|port| port.split_once('/'))
    {
        text += &format!("<port port=\"{port}\" protocol=\"{proto}\"/>");
    }
    elements(&(text + "</zone>")).ok()
}

/// The openings that say what firewalld's settings said, and a line for
/// everything that has no counterpart.
pub fn openings(settings: &Settings) -> anyhow::Result<(Vec<Opening>, Vec<String>)> {
    let mut maker = Maker {
        settings,
        left: Vec::new(),
        sets_used: BTreeSet::new(),
    };
    let look = |name: &str| -> anyhow::Result<Option<Vec<Element>>> {
        Ok(settings.find("zones", name)?.or_else(|| stock(name)))
    };
    let mut default = settings.default_zone.clone();
    if look(&default)?.is_none() {
        maker.left.push(format!(
            "The zone \"{default}\", which was to be the default one: it is not there. firewalld took \"public\" then, and so does this"
        ));
        default = "public".into();
    }

    // Which zone holds on which network.
    let mut networks: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut plain = false;
    for connection in &settings.connections {
        let zone = connection.zone.as_deref().unwrap_or(&default);
        let zone = if look(zone)?.is_some() {
            zone
        } else {
            &default
        };
        plain |= *zone == default;
        networks
            .entry(zone.to_owned())
            .or_default()
            .push(format!("the network \"{}\"", connection.name));
    }
    let mut bound: Vec<String> = Vec::new();
    let mut by_address: Vec<String> = Vec::new();
    for name in settings.names("zones") {
        let Some(all) = settings.find("zones", &name)? else {
            continue;
        };
        for element in all.iter().filter(|e| e.depth == 1) {
            if element.name == "source" {
                by_address.push(name.clone());
            }
            let interface = element.get("name");
            if element.name == "interface" && interface != "lo" {
                if for_guests(interface) {
                    maker.left.push(format!(
                        "The zone \"{name}\" for {interface}: containers and virtual machines have fixed rules here, and reach only DNS and DHCP of this computer"
                    ));
                    continue;
                }
                bound.push(interface.to_owned());
                networks
                    .entry(name.clone())
                    .or_default()
                    .push(interface.to_owned());
            }
        }
    }
    // A network without a zone of its own is in the default one, and so is
    // every new one. It counts unless each interface has a zone for good.
    let here = interfaces();
    let has_zone = |interface: &String| {
        bound.iter().any(|one| match one.strip_suffix('+') {
            Some(start) => interface.starts_with(start),
            None => one == interface,
        }) || settings.connections.iter().any(|c| c.takes(interface))
    };
    if plain
        || more_can_come(&here)
        || settings.connections.iter().any(|c| c.wireless)
        || here.iter().any(|one| !has_zone(one))
    {
        networks.entry(default.clone()).or_default();
    }

    let mut zones: BTreeMap<String, Zone> = BTreeMap::new();
    for name in networks.keys().chain(&by_address) {
        if zones.contains_key(name) {
            continue;
        }
        if let Some(all) = look(name)? {
            zones.insert(name.clone(), read_zone(&mut maker, name, &all)?);
        }
    }
    let mut policies = Vec::new();
    for name in settings.names("policies") {
        if let Some(all) = settings.find("policies", &name)? {
            policies.extend(policy(&mut maker, &name, &all)?);
        }
    }
    policies.sort_by(|a, b| (a.priority, &a.name).cmp(&(b.priority, &b.name)));
    // With the same priority, firewalld 2.5 has the first name first and 2.4
    // the last. Which one ran here is not known any more, so both count.
    let mut orders: Vec<Vec<&Policy>> = vec![policies.iter().collect()];
    for same in policies.chunk_by(|a, b| a.priority == b.priority) {
        if same.len() > 1 {
            if orders.len() == 1 {
                let mut other: Vec<&Policy> = policies.iter().rev().collect();
                other.sort_by_key(|p| p.priority);
                orders.push(other);
            }
            let names: Vec<String> = same.iter().map(|p| format!("\"{}\"", p.name)).collect();
            maker.left.push(format!(
                "The policies {} have the same priority, and which came first depended on the version of firewalld. What either order refused stays closed",
                names.join(", ")
            ));
        }
    }
    let rules_of = |policies: &[&Policy], name: &str, zone: &Zone| -> Vec<Rule> {
        let of = |late: bool| {
            policies
                .iter()
                .filter(move |p| (p.priority > 0) == late)
                .filter(|p| p.from.iter().any(|from| from == "ANY" || from == name))
        };
        let mut rules: Vec<Rule> = zone.set.first.clone();
        rules.extend(of(false).chain(of(true)).flat_map(|p| p.set.first.clone()));
        rules.extend(of(false).flat_map(|p| p.set.then.clone()));
        rules.extend(zone.set.then.clone());
        rules.extend(of(true).flat_map(|p| p.set.then.clone()));
        rules.push(everything(zone.end));
        rules
    };

    let networks_in: Vec<Network> = networks
        .keys()
        .filter_map(|name| Some((name, zones.get(name)?)))
        .flat_map(|(name, zone)| orders.iter().map(move |order| (name, zone, order)))
        .flat_map(|(name, zone, order)| {
            // The default zone holds for whatever no other one took, and can
            // have interfaces of its own besides.
            let mut ways = vec![*name == default];
            if ways[0] && !zone.interfaces.is_empty() {
                ways.push(false);
            }
            ways.into_iter().map(move |last| (name, zone, order, last))
        })
        .map(|(name, zone, order, catches_all)| {
            // Addresses come before interfaces of the same priority; the
            // default zone comes last.
            let mut sources: Vec<(i64, &String, &String, &Who, &Zone)> = zones
                .iter()
                .flat_map(|(of, zone)| {
                    zone.sources
                        .iter()
                        .map(move |(who, written)| (zone.priority, of, written, who, zone))
                })
                .filter(|(priority, ..)| catches_all || *priority <= zone.priority)
                .collect();
            sources.sort_by(|a, b| (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2)));
            let mut steps: Vec<Step> = sources
                .into_iter()
                .map(|(_, of, _, who, zone)| Step {
                    who: who.clone(),
                    rules: rules_of(order, of, zone),
                })
                .collect();
            steps.push(Step {
                who: Who::everybody(),
                rules: rules_of(order, name, zone),
            });
            Network {
                zone: name.clone(),
                steps,
            }
        })
        .collect();

    let before = settings.direct.as_deref().map(direct).unwrap_or_default();
    if settings.direct.as_ref().is_some_and(|all| all.len() > 1) {
        let more = if before
            .iter()
            .any(|rule| !rule.accept && rule.who.sure != rule.who.maybe)
        {
            ". What they may have refused stays closed"
        } else {
            ""
        };
        maker.left.push(format!(
            "Rules of its own ({}){more}",
            crate::paths::paths()
                .firewalld_etc
                .join("direct.xml")
                .display()
        ));
    }
    for name in settings.names("zones") {
        if !zones.contains_key(&name) {
            maker.left.push(format!(
                "The zone \"{name}\", which no network was in ({})",
                settings.path("zones", &name).display()
            ));
        }
    }
    for name in settings.names("ipsets") {
        let path = settings.path("ipsets", &name);
        maker.left.push(if maker.sets_used.contains(&name) {
            format!("The address set \"{name}\": its addresses are in the openings as they were at the move. Later ones are not ({})", path.display())
        } else {
            format!("The address set \"{name}\", which no rule here used ({})", path.display())
        });
    }

    let mut taken = Taken {
        networks: &networks_in,
        before: &before,
        shown: &networks,
        found: Vec::new(),
        left: maker.left,
    };
    let ssh = ssh_ports();
    for port in &ssh {
        taken.ssh(*port);
    }
    let named: Vec<Port> = {
        let mut all: Vec<Port> = Vec::new();
        let rules = networks_in
            .iter()
            .flat_map(|network| &network.steps)
            .flat_map(|step| &step.rules)
            .filter(|rule| rule.accept);
        let mut every = false;
        for rule in rules {
            match &rule.ports {
                Ports::These(ports) => {
                    for port in ports {
                        if !all.contains(port) {
                            all.push(*port);
                        }
                    }
                }
                Ports::Every(_) => every = true,
                Ports::Unknown => {}
            }
        }
        if every {
            all.extend([Proto::Tcp, Proto::Udp].map(|proto| Port {
                proto,
                first: 1,
                last: u16::MAX,
            }));
        }
        all
    };
    taken.ports(&named, &ssh);
    Ok((taken.found, taken.left))
}

struct Taken<'a> {
    networks: &'a [Network],
    before: &'a [Rule],
    shown: &'a BTreeMap<String, Vec<String>>,
    found: Vec<Opening>,
    left: Vec<String>,
}

impl Taken<'_> {
    fn open(&mut self, port: Port, from: From, why: String) {
        if !covered(&self.found, &port, &from) {
            self.found.push(Opening {
                port,
                from,
                why,
                by: None,
                since: Some(crate::change::today()),
            });
        }
    }

    /// The zones by name, with the networks in them.
    fn zones(&self, which: &[&Network]) -> String {
        let mut said: Vec<String> = Vec::new();
        for network in which {
            let names = self.shown.get(&network.zone).cloned().unwrap_or_default();
            let one = if names.is_empty() {
                format!("the zone \"{}\"", network.zone)
            } else {
                format!("the zone \"{}\" ({})", network.zone, names.join(", "))
            };
            if !said.contains(&one) {
                said.push(one);
            }
        }
        said.join(" and ")
    }

    fn ssh(&mut self, number: u16) {
        let port = Port {
            proto: Proto::Tcp,
            first: number,
            last: number,
        };
        let networks = self.networks;
        let each: Vec<Who> = networks
            .iter()
            .map(|network| network.open(self.before, Proto::Tcp, number))
            .collect();
        let who = each
            .iter()
            .fold(Region::default(), |all, one| all.or(&one.maybe));
        if who.is_nobody() {
            return;
        }
        let (mut openings, mut granted) = who.openings(Proto::Tcp);
        if openings.is_empty() {
            openings = vec![From::Anywhere];
            granted = Region::everybody();
        }
        let words: Vec<String> = openings.iter().map(From::words).collect();
        for from in openings {
            let why = why(&who, &from);
            self.open(port, from, why);
        }
        let less: Vec<&Network> = networks
            .iter()
            .zip(&each)
            .filter(|(_, one)| !granted.within(&one.sure))
            .map(|(network, _)| network)
            .collect();
        if less.is_empty() {
            return;
        }
        let reason = if less.len() < networks.len() {
            format!("{} let in less", self.zones(&less))
        } else {
            "it let them in under conditions that have no counterpart here, or on some networks only".into()
        };
        self.left.push(format!(
            "SSH on {port} is open to {}, which is more than firewalld let in: {reason}. It is left open so that nobody is locked out. Narrow it when you know who signs in",
            words.join(" and ")
        ));
    }

    fn ports(&mut self, named: &[Port], ssh: &[u16]) {
        // Who gets in changes only where a rule's port starts or has ended.
        let mut starts: BTreeMap<Proto, BTreeSet<u32>> = BTreeMap::new();
        for proto in [Proto::Tcp, Proto::Udp] {
            starts.insert(proto, BTreeSet::from([1]));
        }
        {
            let mut add = |port: &Port| {
                if let Some(all) = starts.get_mut(&port.proto) {
                    all.insert(port.first.into());
                    all.insert(u32::from(port.last) + 1);
                }
            };
            let rules = self
                .networks
                .iter()
                .flat_map(|network| &network.steps)
                .flat_map(|step| &step.rules)
                .chain(self.before);
            for rule in rules {
                if let Ports::These(ports) = &rule.ports {
                    ports.iter().for_each(&mut add);
                }
            }
            for number in ssh {
                add(&Port {
                    proto: Proto::Tcp,
                    first: *number,
                    last: *number,
                });
            }
        }
        let mut known: BTreeMap<(Proto, u32), (Region, Vec<Region>)> = BTreeMap::new();
        for (proto, starts) in &starts {
            for start in starts.iter().filter(|start| **start <= u16::MAX.into()) {
                if !named.iter().any(|p| {
                    p.proto == *proto && (u32::from(p.first)..=u32::from(p.last)).contains(start)
                }) {
                    continue;
                }
                let each: Vec<Region> = self
                    .networks
                    .iter()
                    .map(|network| network.open(self.before, *proto, *start as u16).sure)
                    .collect();
                let all = each
                    .iter()
                    .skip(1)
                    .fold(each[0].clone(), |all, one| all.and(one));
                known.insert((*proto, *start), (all, each));
            }
        }

        for port in named {
            let range = (port.proto, u32::from(port.first))..=(port.proto, u32::from(port.last));
            let parts: Vec<(u32, &Region)> = known
                .range(range)
                .map(|((_, start), (all, _))| (*start, all))
                .collect();
            // First what holds for all of it, then what more some of it has.
            let mut common = parts
                .iter()
                .fold(Region::everybody(), |all, (_, one)| all.and(one));
            if common.openings(port.proto).0.is_empty() {
                common = Region::default();
            }
            for from in common.openings(port.proto).0 {
                let why = why(&common, &from);
                self.open(*port, from, why);
            }
            let mut at = 0;
            while at < parts.len() {
                let who = parts[at].1;
                let first = parts[at].0;
                while at < parts.len() && parts[at].1 == who {
                    at += 1;
                }
                let last = parts
                    .get(at)
                    .map_or(port.last.into(), |(start, _)| start - 1);
                if who.within(&common) {
                    continue;
                }
                for from in who.openings(port.proto).0 {
                    let why = why(who, &from);
                    let part = Port {
                        proto: port.proto,
                        first: first as u16,
                        last: last as u16,
                    };
                    self.open(part, from, why);
                }
            }
        }
        self.say_what_stays_closed(named, &known);
    }

    fn say_what_stays_closed(
        &mut self,
        named: &[Port],
        known: &BTreeMap<(Proto, u32), (Region, Vec<Region>)>,
    ) {
        // The same reason is said once, for all its ports.
        let mut reasons: BTreeMap<(Vec<usize>, Vec<usize>), Vec<String>> = BTreeMap::new();
        for port in named {
            let range = (port.proto, u32::from(port.first))..=(port.proto, u32::from(port.last));
            for ((proto, start), (_, each)) in known.range(range) {
                let start = *start as u16;
                let one = Port {
                    proto: *proto,
                    first: start,
                    last: start,
                };
                let granted = self
                    .found
                    .iter()
                    .filter(|o| o.port.covers(&one))
                    .fold(Region::default(), |all, o| all.or(&region(&o.from)));
                let more: Vec<usize> = (0..each.len())
                    .filter(|i| !each[*i].within(&granted))
                    .collect();
                if more.is_empty() {
                    continue;
                }
                let less: Vec<usize> = (0..each.len())
                    .filter(|i| more.iter().any(|m| !each[*m].within(&each[*i])))
                    .collect();
                let ports = reasons.entry((more, less)).or_default();
                let shown = port.to_string();
                if !ports.contains(&shown) {
                    ports.push(shown);
                }
            }
        }
        for ((more, less), ports) in reasons {
            let of = |list: &[usize]| -> Vec<&Network> {
                list.iter().map(|i| &self.networks[*i]).collect()
            };
            let ports = ports.join(", ");
            self.left.push(if less.is_empty() {
                format!("{ports}: firewalld let in some whom an opening cannot name. They are refused now")
            } else {
                let only: Vec<usize> = more.iter().filter(|i| !less.contains(i)).copied().collect();
                let only = if only.is_empty() { more } else { only };
                format!(
                    "{ports}: open in {}, but not to the same in {}. An opening holds on every network, so what one of them refused stays closed. Open it for the addresses of the network that needs it",
                    self.zones(&of(&only)),
                    self.zones(&of(&less))
                )
            });
        }
    }
}

/// Whom an opening lets in.
fn region(from: &From) -> Region {
    let list = |blocks: &[crate::opening::Block]| {
        let (mut v4, mut v6) = (Vec::new(), Vec::new());
        for block in blocks {
            if block.address.is_ipv4() {
                v4.push(block.range());
            } else {
                v6.push(block.range());
            }
        }
        Region::of(v4, v6)
    };
    match from {
        From::Anywhere => Region::everybody(),
        From::Multicast => Region::everybody().parts([false, false, true, true]),
        From::Private => list(&crate::opening::private()),
        From::Addresses(blocks) => list(blocks),
    }
}

fn why(who: &Region, from: &From) -> String {
    match (from, who.all_but()) {
        (From::Addresses(_), Some(few)) => {
            format!("Taken over from firewalld: everyone but {few}")
        }
        _ => "Taken over from firewalld".into(),
    }
}
