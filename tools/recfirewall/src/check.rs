//! `check`: can this device connect to this port, and if not, what stops it?

use std::net::IpAddr;

use serde::Serialize;
use serde_json::{json, Value};

use crate::answer::{Error, Kind, Result, Step};
use crate::change::port_argument;
use crate::opening::{quoted, From, Opening, Port};
use crate::other::{self, Packet};
use crate::rules::REMEMBERED;
use crate::sockets::{listeners, own_addresses, programs, Listener, UNKNOWN};
use crate::state::{letting_in, look, open_to_all, Active, RefusedShown};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    NotListening,
    ThisComputerOnly,
    NoOpening,
    OtherRules,
    NothingHere,
}

#[derive(Debug, Serialize)]
pub struct Answer {
    pub message: String,
    pub cause: Cause,
    pub port: Port,
    pub from: Option<IpAddr>,
    /// The program that listens there.
    pub listening: Option<String>,
    /// The openings that let it in.
    pub open: Vec<Opening>,
    /// With `from`: everything that device was refused in the last hour.
    /// Without: everybody who was refused on this port. `null` when it could
    /// not be looked at.
    pub refused_lately: Option<Vec<RefusedShown>>,
    pub active: Active,
    pub next: Vec<Step>,
}

pub fn check(port: Option<&str>, from: Option<&str>) -> Result<Answer> {
    let port = port_argument(port)?;
    let name = port.to_string();
    if port.first != port.last {
        return Err(Error::argument(
            Kind::WrongArgument,
            "port",
            format!("{port} is a range. Ask about one port at a time."),
            vec![],
        ));
    }
    let from = match from.map(str::trim) {
        None => None,
        Some(text) => {
            let address: IpAddr = text.parse().map_err(|_| {
                Error::argument(
                    Kind::WrongArgument,
                    "from",
                    format!(
                        "{} is not the address of a device, such as 192.168.1.20 or fd00::20.",
                        quoted(text)
                    ),
                    vec![Step {
                        say: "Ask without `from`.".into(),
                        call: Some(json!({"tool": "firewall_check", "arguments": {"port": name}})),
                        command: Some(format!("sudo recfirewall check {name}")),
                    }],
                )
            })?;
            Some(address.to_canonical())
        }
    };
    let look = look();
    let listeners: Vec<Listener> = listeners().into_iter().filter(|l| l.port == port).collect();
    let listening = programs(listeners.iter());
    let program = match listening.as_deref() {
        Some(UNKNOWN) | None => "A program".to_owned(),
        Some(name) => name.to_owned(),
    };
    let open: Vec<Opening> = letting_in(&look.openings, &port, from)
        .into_iter()
        .cloned()
        .collect();
    let refused = look.refused.as_ref().map(|all| {
        all.iter()
            .filter(|r| from.map_or(r.port == port, |from| r.address == from))
            .map(RefusedShown::from)
            .collect::<Vec<_>>()
    });
    let mut next = Vec::new();
    let itself = from.is_some_and(|from| {
        from.is_loopback() || own_addresses().iter().any(|(_, own)| *own == from)
    });
    let who = from.map_or_else(|| "a device".to_owned(), |from| from.to_string());

    let published = look
        .rules
        .as_deref()
        .map(other::tables)
        .unwrap_or_default()
        .into_iter()
        .find(|table| table.ports.iter().any(|p| p.covers(&port)));
    let judgement = look.rules.as_deref().map(|rules| {
        other::judge(
            rules,
            &Packet {
                port,
                from,
                published: published.is_some(),
            },
        )
    });
    let refuse = judgement
        .as_ref()
        .map(|j| j.refuse.join(", "))
        .unwrap_or_default();
    let other_rules = |next: &mut Vec<Step>| {
        let table = judgement
            .as_ref()
            .and_then(|j| j.refuse.first())
            .cloned()
            .unwrap_or_default();
        next.push(Step::command(
            "Look at the rules that refuse it, and change them with the program they belong to.",
            format!("sudo nft list table {table}"),
        ));
        (Cause::OtherRules, format!("The rules of another program refuse it: {refuse}. An opening here does not undo that."))
    };

    let reachable: Vec<&Listener> = listeners
        .iter()
        .filter(|l| !l.this_computer_only())
        .collect();
    let family = from.map(|from| from.is_ipv4());
    let (cause, mut message) = if let (Some(table), false) = (&published, itself) {
        // It goes to a container and never meets our rules for this computer.
        if refuse.is_empty() {
            (Cause::NothingHere, format!("{} publishes {port}, so it is open past this file. Nothing on this computer's side of it stops {who}.", table.program.unwrap_or(&table.table)))
        } else {
            other_rules(&mut next)
        }
    } else if listeners.is_empty() {
        next.push(Step::state("See which ports programs do listen on."));
        (Cause::NotListening, format!("No program listens on {port}, so there is nothing to connect to. Start it, or look up its port."))
    } else if reachable.is_empty() && !itself {
        next.push(Step::say("Set the program to listen on 0.0.0.0 or on the address of this computer in that network. A change of the firewall does not help."));
        (Cause::ThisComputerOnly, format!("{program} listens on {port} for this computer only ({}). No change of the firewall helps.", addresses(&listeners)))
    } else if let Some(v4) = family.filter(|v4| !itself && !reachable.iter().any(|l| l.takes(*v4)))
    {
        let (theirs, ours) = if v4 {
            ("IPv4", "IPv6")
        } else {
            ("IPv6", "IPv4")
        };
        next.push(Step::say(format!("Connect to the {ours} address of this computer, or set the program to listen on {theirs} too.")));
        (Cause::NotListening, format!("{program} listens on {port} over {ours} only ({}), and {who} is an {theirs} address.", addresses(&listeners)))
    } else if itself {
        (Cause::NothingHere, format!("{program} listens on {port}, and {who} is this computer itself, which is always let in. Nothing here stops it."))
    } else if open.is_empty() && look.active != Active::Missing {
        let every: Vec<&Opening> = look
            .openings
            .iter()
            .filter(|o| o.port.covers(&port))
            .collect();
        next.push(open_it(&port, from));
        let message = if every.is_empty() {
            format!("{program} listens on {port}, but the firewall has no opening for it.")
        } else {
            let to: Vec<String> = every.iter().map(|o| o.from.words()).collect();
            format!("{program} listens on {port}, but it is open to {} only, and {who} is not among them.", to.join(" and to "))
        };
        (Cause::NoOpening, message)
    } else if !refuse.is_empty() {
        other_rules(&mut next)
    } else {
        next.push(Step::say("Look outside this computer: whether both are in the same network, the router, or a guest WiFi that keeps devices apart."));
        let mut message = format!("{program} listens on {port}, and nothing on this computer stops {who}. If it still cannot connect, the cause is outside this computer.");
        if look.active == Active::Missing {
            message += " The rules of the firewall are not loaded, so it stops nobody.";
        } else if open.iter().all(|o| o.from == From::Multicast) {
            message += " It is open for discovery on the network only: a packet sent straight to this computer is refused.";
        } else if from.is_none() && !open_to_all(&look.openings, &port) {
            let to: Vec<String> = open.iter().map(|o| o.from.words()).collect();
            message += &format!(" It is open to {} only. With `from`, the device's address, the answer is about that device.", to.join(" and to "));
        }
        (Cause::NothingHere, message)
    };
    let mut ours = published.is_none() && cause == Cause::NothingHere;
    if let Some(may) = judgement
        .as_ref()
        .map(|j| j.may_refuse.join(", "))
        .filter(|may| !may.is_empty() && matches!(cause, Cause::NothingHere))
    {
        message += &format!(
            " The rules of {may} may refuse it: that depends on things this check does not know."
        );
        next.push(Step::command("Read those rules.", "sudo nft list ruleset"));
        ours = false;
    }
    match look.active {
        Active::Matches | Active::Missing => {}
        Active::Differs => {
            message += &format!(
                " But the rules in force are not those of the file, so this may not hold. {}",
                look.reason.as_deref().unwrap_or_default()
            )
        }
        Active::Unknown => {
            message += &format!(
                " This is what the file says; the rules in force could not be looked at. {}",
                look.reason.as_deref().unwrap_or_default()
            )
        }
    }
    if look.active != Active::Matches {
        next.extend(look.next);
    }
    if !itself {
        message += &tried(
            refused.as_deref(),
            from,
            &port,
            look.refused
                .as_ref()
                .is_some_and(|all| all.len() >= REMEMBERED),
            ours,
        );
    }
    Ok(Answer {
        message,
        cause,
        port,
        from,
        listening,
        open,
        refused_lately: refused,
        active: look.active,
        next,
    })
}

/// Whether it was really refused in the last hour. `ours`: nothing but our own
/// rules could have refused it.
fn tried(
    refused: Option<&[RefusedShown]>,
    from: Option<IpAddr>,
    port: &Port,
    full: bool,
    ours: bool,
) -> String {
    let Some(refused) = refused else {
        return String::new();
    };
    let here: u64 = refused
        .iter()
        .filter(|r| r.port == *port)
        .map(|r| r.times)
        .sum();
    let times = |n: u64| {
        if n == 1 {
            "once".to_owned()
        } else {
            format!("{n} times")
        }
    };
    match from {
        None if here == 0 => format!(" Nobody was refused on {port} in the last hour."),
        None => format!(" In the last hour {port} was refused {}.", times(here)),
        Some(from) if refused.is_empty() && full => format!(" Whether {from} was refused in the last hour is not known: more addresses were refused than can be remembered."),
        Some(from) if refused.is_empty() && !ours => format!(" The firewall refused nothing from {from} in the last hour."),
        Some(from) if refused.is_empty() => format!(" {from} was not refused in the last hour: if it tried and was not let in, it never arrived here."),
        Some(from) => {
            let ports: Vec<String> = refused.iter().take(5).map(|r| format!("on {} {}", r.port, times(r.times))).collect();
            let more = if refused.len() > ports.len() { ", and on more ports" } else { "" };
            format!(" {from} was refused in the last hour: {}{more}.", ports.join(", "))
        }
    }
}

/// The change that lets the device in, and no more than its kind of network.
fn open_it(port: &Port, from: Option<IpAddr>) -> Step {
    let (say, value): (String, Option<Value>) = match from {
        None => ("Open it, if it should be reachable. `from` says for whom, `why` what it is for.".into(), None),
        Some(from) if From::Private.senders().has(from) => {
            (format!("Open it for private addresses, which {from} is one of; or for [\"{from}\"] alone. `why` says what it is for."), Some(json!("private")))
        }
        Some(from) => (format!("Open it for {from} alone. `why` says what it is for."), Some(json!([from.to_string()]))),
    };
    Step::change(say, "open", &port.to_string(), value.as_ref(), None)
}

fn addresses(listeners: &[Listener]) -> String {
    let mut all: Vec<String> = listeners.iter().map(|l| l.address.to_string()).collect();
    all.sort();
    all.dedup();
    all.join(", ")
}
