//! `state`: what can reach this computer now, and why.

use std::net::IpAddr;

use serde::Serialize;
use serde_json::Value;

use crate::answer::Step;
use crate::change::count;
use crate::file::{self, Mistake};
use crate::firewalld;
use crate::hold;
use crate::nft::{self, Refused};
use crate::opening::{covered, From, Opening, Port};
use crate::other::{self, OtherTable};
use crate::paths::paths;
use crate::rules::REMEMBERED;
use crate::sockets::{listeners, programs, worth_naming, UNKNOWN};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Active {
    /// The rules in the kernel are those of the file.
    Matches,
    Differs,
    /// There are none: everything is open.
    Missing,
    Unknown,
}

/// What the kernel and the file say together.
pub struct Look {
    pub active: Active,
    /// Why it is not `matches`.
    pub reason: Option<String>,
    pub next: Vec<Step>,
    pub locked: Option<bool>,
    /// The openings of the file; with a mistake in it, those of the last file
    /// that worked.
    pub openings: Vec<Opening>,
    pub mistake: Option<Mistake>,
    /// The rules of everybody, when they could be read.
    pub rules: Option<Vec<Value>>,
    pub refused: Option<Vec<Refused>>,
}

pub fn look() -> Look {
    let read = file::read_text(&paths().config).and_then(|text| file::parse(&text));
    let last = hold::last();
    let instead = if last.is_some() {
        "The last rules that worked are in force."
    } else {
        "No earlier rules that worked are known, so nothing is open."
    };
    let (openings, mistake) = match read {
        Ok(openings) => (openings, None),
        Err(mistake) => (last.unwrap_or_default(), Some(mistake)),
    };
    let mut look = Look {
        active: Active::Unknown,
        reason: None,
        next: vec![],
        locked: None,
        openings,
        mistake,
        rules: None,
        refused: None,
    };
    if let Some(reason) = nft::need_root() {
        look.reason = Some(match &look.mistake {
            Some(mistake) => format!("{} {reason}", mistake.sentence()),
            None => reason,
        });
        look.next = vec![Step::command(
            "Look with administrator rights.",
            "sudo recfirewall state",
        )];
        return look;
    }
    let rules = match nft::everything() {
        Ok(rules) => rules,
        Err(error) => {
            look.reason = Some(error.message);
            look.next = error.next;
            return look;
        }
    };
    let table = nft::ours(&rules);
    look.locked = Some(table.as_ref().is_some_and(|table| table.owned));
    let load = || {
        vec![Step::command(
            "Load the rules of the file.",
            "sudo recfirewall load",
        )]
    };
    match (table, &look.mistake) {
        (None, _) => {
            look.active = Active::Missing;
            look.refused = Some(vec![]);
            look.reason =
                Some("The rules are not loaded, so everything that listens can be reached.".into());
            look.next = load();
        }
        (Some(table), mistake) => {
            match (nft::expected(&look.openings), mistake) {
                (Ok(Ok(expected)), None) if table.same(&expected) => look.active = Active::Matches,
                (Ok(Ok(expected)), Some(mistake)) => {
                    look.active = Active::Differs;
                    look.next = mistake.next();
                    look.reason = Some(if table.same(&expected) {
                        format!("{} {instead}", mistake.sentence())
                    } else {
                        format!(
                            "{} And the rules in force are not the last ones that worked.",
                            mistake.sentence()
                        )
                    });
                }
                (Ok(Ok(_)), None) => {
                    look.active = Active::Differs;
                    look.next = load();
                    look.reason = Some(match hold::report().filter(|report| report.read == hold::file_id()).and_then(|report| report.problem) {
                        Some(problem) => format!("The file is not in force: {problem}"),
                        None => "The file was edited and not loaded, or somebody changed the rules past it.".into(),
                    });
                }
                (Ok(Err(no_trial)), _) => {
                    look.reason = Some(format!(
                        "The rules in the kernel cannot be compared with the file here: {}.",
                        no_trial.0
                    ));
                    look.next = load();
                }
                (Err(error), _) => {
                    look.reason = Some(error.message);
                    look.next = error.next;
                }
            }
            look.refused = Some(table.refused);
        }
    }
    look.rules = Some(rules);
    look
}

#[derive(Debug, Serialize)]
pub struct Answer {
    pub message: String,
    pub active: Active,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// What to do about `active`, `locked` or what firewalld left.
    pub next: Vec<Step>,
    /// `null` when it could not be looked at. The same for the two lists below.
    pub locked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_mistake: Option<FileMistake>,
    pub open: Vec<Shown>,
    pub listening_but_closed: Vec<Closed>,
    pub other_rules: Option<Vec<OtherTable>>,
    pub refused_lately: Option<Vec<RefusedShown>>,
    /// What was not taken over from firewalld and still waits for somebody.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub left_from_firewalld: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct FileMistake {
    pub line: Option<usize>,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct Shown {
    #[serde(flatten)]
    pub opening: Opening,
    pub listening: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Closed {
    pub port: Port,
    pub program: String,
}

#[derive(Debug, Serialize)]
pub struct RefusedShown {
    pub address: IpAddr,
    pub port: Port,
    pub times: u64,
}

impl std::convert::From<&Refused> for RefusedShown {
    fn from(refused: &Refused) -> Self {
        RefusedShown {
            address: refused.address,
            port: refused.port,
            times: refused.times,
        }
    }
}

pub fn state() -> Answer {
    let look = look();
    let listeners = listeners();
    let others = look.rules.as_deref().map(other::tables);
    let mut left = firewalld::left();
    let waiting = firewalld::waiting();
    let open: Vec<Shown> = look
        .openings
        .iter()
        .map(|opening| Shown {
            opening: opening.clone(),
            listening: programs(
                listeners
                    .iter()
                    .filter(|l| opening.port.covers(&l.port) && !l.this_computer_only()),
            ),
        })
        .collect();
    let closed: Vec<Closed> = worth_naming(&listeners)
        .into_iter()
        .filter(|(port, _)| !look.openings.iter().any(|o| o.port.covers(port)))
        .map(|(port, found)| Closed {
            port,
            program: programs(found.into_iter()).unwrap_or_else(|| UNKNOWN.into()),
        })
        .collect();

    // With a mistake in the file, the openings are those of the last one that
    // worked, if that is known.
    let mut said =
        if look.mistake.is_some() && look.openings.is_empty() && look.active == Active::Unknown {
            vec![]
        } else {
            vec![count(look.openings.len())]
        };
    said.push(match look.active {
        Active::Matches => "The active rules match the file.".into(),
        Active::Unknown => format!(
            "Whether the rules are active is not known. {}",
            look.reason.as_deref().unwrap_or_default()
        ),
        _ => look.reason.clone().unwrap_or_default(),
    });
    let mut next = look.next;
    if look.locked == Some(false) && look.active != Active::Missing {
        said.push("The rules are not locked: the service recfirewall does not run, so other programs can change them.".into());
        next.push(Step::command(
            "Start the service that locks the rules.",
            hold::start_command(),
        ));
    }
    if look.active != Active::Missing && !closed.is_empty() {
        let named: Vec<String> = closed
            .iter()
            .take(3)
            .map(|c| {
                if c.program == UNKNOWN {
                    format!("a program on {}", c.port)
                } else {
                    format!("{} on {}", c.program, c.port)
                }
            })
            .collect();
        let more = if closed.len() > named.len() {
            format!(" and {} more", closed.len() - named.len())
        } else {
            String::new()
        };
        said.push(format!(
            "Listening, but closed to the network: {}{more}.",
            named.join(", ")
        ));
    }
    let published: Vec<String> = others
        .iter()
        .flatten()
        .filter(|table| !table.ports.is_empty())
        .map(|table| {
            let ports: Vec<String> = table.ports.iter().map(ToString::to_string).collect();
            format!(
                "{} for {}",
                ports.join(", "),
                table.program.unwrap_or(&table.table)
            )
        })
        .collect();
    if !published.is_empty() {
        said.push(format!("Open past this file: {}.", published.join("; ")));
    }
    if look
        .refused
        .as_ref()
        .is_some_and(|refused| refused.len() >= REMEMBERED)
    {
        said.push("So many addresses were refused in the last hour that not all of them could be remembered.".into());
    }
    if !left.is_empty() {
        said.push(format!(
            "Not taken over from firewalld: {}.",
            if left.len() == 1 {
                "1 thing".to_owned()
            } else {
                format!("{} things", left.len())
            }
        ));
        next.push(Step::say(format!(
            "Open what is still wanted of `left_from_firewalld`, then delete its line in {}.",
            firewalld::left_path().display()
        )));
    }
    if !waiting.is_empty() {
        said.push(waiting.join(" "));
        left.splice(0..0, waiting);
    }
    Answer {
        message: said.join(" "),
        active: look.active,
        reason: look.reason,
        next,
        locked: look.locked,
        file_mistake: look.mistake.map(|mistake| FileMistake {
            line: mistake.line,
            message: mistake.sentence(),
        }),
        open,
        listening_but_closed: closed,
        other_rules: others,
        refused_lately: look
            .refused
            .map(|refused| refused.iter().map(RefusedShown::from).collect()),
        left_from_firewalld: left,
    }
}

/// The openings that let this port in, for a device or for anybody at all.
pub fn letting_in<'a>(
    openings: &'a [Opening],
    port: &Port,
    from: Option<IpAddr>,
) -> Vec<&'a Opening> {
    openings
        .iter()
        .filter(|o| {
            o.port.covers(port)
                && from.is_none_or(|from| o.from == From::Multicast || o.from.senders().has(from))
        })
        .collect()
}

/// Whether everybody is let in.
pub fn open_to_all(openings: &[Opening], port: &Port) -> bool {
    covered(openings, port, &From::Anywhere)
}
