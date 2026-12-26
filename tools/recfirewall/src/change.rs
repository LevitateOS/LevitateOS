//! `change`: write the file, have it loaded, and see that it is in force. If
//! it is not, the file goes back to what it was.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::answer::{Error, Kind, Result, Step};
use crate::file;
use crate::hold;
use crate::nft;
use crate::opening::{
    check_from, check_why, covered, quoted, From, Opening, Port, Proto, FROM_VALUES,
};
use crate::paths::{is_root, paths};
use crate::sockets::{listeners, programs};

pub struct Ask {
    pub action: Option<String>,
    pub port: Option<String>,
    pub from: Vec<String>,
    pub why: Option<String>,
    pub by: Option<String>,
    pub preview: bool,
}

#[derive(Debug, Serialize)]
pub struct Answer {
    pub message: String,
    pub changed: bool,
    pub preview: bool,
    /// The program that listens on the port of an opening.
    pub listening: Option<String>,
    pub before: Vec<Opening>,
    pub after: Vec<Opening>,
}

enum Wish {
    Open(Opening),
    Close(Port),
}

pub fn port_argument(text: Option<&str>) -> Result<Port> {
    let next = || {
        vec![Step::state(
            "See which ports programs listen on, then ask again with one of them.",
        )]
    };
    let text = text.ok_or_else(|| {
        Error::argument(
            Kind::MissingArgument,
            "port",
            "`port` is missing. It is written as 8096/tcp, 53/udp, or a range, 6000-6010/tcp.",
            next(),
        )
    })?;
    Port::parse(text).map_err(|what| Error::argument(Kind::WrongArgument, "port", what, next()))
}

fn wish(ask: &Ask) -> Result<Wish> {
    let actions = || {
        vec![
            Step::say("`open` lets a port in, with `port`, `from` and `why`."),
            Step::say("`close` stops letting it in, with `port` alone."),
        ]
    };
    let port = || port_argument(ask.port.as_deref());
    match ask.action.as_deref() {
        Some("open") => {}
        Some("close") => {
            let port = port()?;
            if !ask.from.is_empty() || ask.why.is_some() {
                let argument = if ask.from.is_empty() { "why" } else { "from" };
                return Err(Error::argument(
                    Kind::WrongArgument,
                    argument,
                    format!("Closing takes no `{argument}`: it closes {port} for everyone it is open to."),
                    vec![Step::change(format!("Close {port}."), "close", &port.to_string(), None, None)],
                ));
            }
            return Ok(Wish::Close(port));
        }
        Some(other) => {
            return Err(Error::argument(
                Kind::WrongArgument,
                "action",
                format!(
                    "{} is no action. There are two: open and close.",
                    quoted(other)
                ),
                actions(),
            ))
        }
        None => {
            return Err(Error::argument(
                Kind::MissingArgument,
                "action",
                "`action` is missing: open or close.",
                actions(),
            ))
        }
    }
    let port = port()?;
    let name = port.to_string();
    // Safe to show again only when it would be taken.
    let why = ask.why.as_deref().filter(|why| check_why(why).is_ok());
    let choices = || {
        let choice =
            |say: &str, from: &str| Step::change(say, "open", &name, Some(&from.into()), why);
        let mut choices = vec![
            choice("Private addresses: the devices on the network this computer is in, also in a café.", "private"),
            choice("Everyone: every network this computer is in, also the internet if it reaches this computer.", "anywhere"),
            Step::say("Only the addresses you list, such as [\"192.168.1.20\", \"10.8.0.0/24\"]; in the command with commas between them."),
        ];
        if port.proto == Proto::Udp {
            choices.push(choice(
                "Only discovery on the network, such as mDNS.",
                "multicast",
            ));
        }
        choices
    };
    let wrong_from = |what: String| Error::argument(Kind::WrongArgument, "from", what, choices());
    let given: Vec<&str> = ask
        .from
        .iter()
        .flat_map(|from| from.split(','))
        .map(str::trim)
        .filter(|from| !from.is_empty())
        .collect();
    let from = match given.as_slice() {
        [] => return Err(Error::argument(Kind::MissingArgument, "from", format!("`from` is missing: who may reach {port}? There is no default. It takes {FROM_VALUES}"), choices())),
        [one] => match From::word(one) {
            Some(word) => word,
            None if one.contains(['.', ':', '/']) => From::list([*one].into_iter()).map_err(wrong_from)?,
            None => return Err(wrong_from(format!("{} is not a value of `from`. It takes {FROM_VALUES}", quoted(one)))),
        },
        many => {
            if let Some(word) = many.iter().find(|item| From::word(item).is_some()) {
                return Err(wrong_from(format!("`{word}` stands alone and is no part of a list of addresses.")));
            }
            From::list(many.iter().copied()).map_err(wrong_from)?
        }
    };
    check_from(&port, &from).map_err(wrong_from)?;
    let explain = || {
        vec![Step::change("The same with `why`: one line that says what it is for, such as: Jellyfin for the television.", "open", &name, Some(&from.json()), None)]
    };
    let why = ask.why.as_deref().ok_or_else(|| Error::argument(Kind::MissingArgument, "why", format!("`why` is missing: what is {port} opened for? The next one who looks needs it to know whether it may be closed."), explain()))?;
    check_why(why).map_err(|what| Error::argument(Kind::WrongArgument, "why", what, explain()))?;
    let by = match ask.by.as_deref() {
        None => if in_mark() { "agent" } else { "person" }.to_owned(),
        Some(by @ ("person" | "agent")) => by.to_owned(),
        Some(other) => {
            return Err(Error::argument(
                Kind::WrongArgument,
                "by",
                format!("{} is not person or agent.", quoted(other)),
                vec![Step::say(
                    "Leave `--by` out: recfirewall then finds it out itself.",
                )],
            ))
        }
    };
    Ok(Wish::Open(Opening {
        port,
        from,
        why: why.trim().to_owned(),
        by: Some(by),
        since: Some(today()),
    }))
}

pub fn change(ask: &Ask) -> Result<Answer> {
    let wish = wish(ask)?;
    if ask.preview {
        let text = file::read_text(&paths().config).map_err(|mistake| mistake.error())?;
        return Ok(plan(&text, &wish, true)?.answer);
    }
    if !is_root() {
        return Err(needs_root(
            "Changing the firewall needs administrator rights.",
        ));
    }
    let _alone = hold::one_at_a_time()?;
    // A mistake in the file is said before anything starts.
    let read = || file::read_text(&paths().config).map_err(|mistake| mistake.error());
    if let Ok(text) = file::read_text(&paths().config) {
        file::parse(&text).map_err(|mistake| mistake.error())?;
    }
    // Its first start may write the file: the openings taken over from
    // firewalld.
    hold::ensure_running()?;
    let before = read()?;
    let plan = plan(&before, &wish, false)?;
    let expected = nft::expected(&plan.answer.after)?;
    if plan.answer.changed {
        file::write(&paths().config, &plan.text).map_err(|error| {
            Error::new(
                Kind::File,
                format!(
                    "{} cannot be written: {error}. Nothing changed.",
                    paths().config.display()
                ),
                vec![Step::state("Look at the firewall as it is.")],
            )
        })?;
    } else if in_force(&expected)? {
        return Ok(plan.answer);
    }
    let problem = match load_and_look(&expected) {
        Ok(None) => return Ok(plan.answer),
        Ok(Some(problem)) => problem,
        Err(error) => error.message,
    };
    if !plan.answer.changed {
        return Err(not_loaded(&format!(
            "The file did not have to change, but it does not come into force: {problem}"
        )));
    }
    // Back to what it was, and to the rules that go with it.
    let back = file::write(&paths().config, &before)
        .map_err(|error| format!("{} cannot be written: {error}.", paths().config.display()))
        .and_then(|()| {
            // What the service says of this load does not count: when nft fails
            // twice, the rules of before are still there.
            let told = hold::tell_to_load();
            let there = nft::expected(&plan.answer.before).and_then(|expected| in_force(&expected));
            match (there, told) {
                (Ok(true), _) => Ok(()),
                (Err(error), _) | (_, Err(error)) => Err(error.message),
                _ => Err("The rules in force are other ones.".into()),
            }
        });
    Err(not_loaded(&match back {
        Ok(()) => format!("Nothing changed, because the new rules did not come into force: {problem}"),
        Err(back) => format!("The new rules did not come into force: {problem} The rules of before are not in force either: {back}"),
    }))
}

fn not_loaded(message: &str) -> Error {
    Error::new(
        Kind::NotLoaded,
        message,
        vec![Step::state("See which rules are in force now.")],
    )
}

pub fn needs_root(message: &str) -> Error {
    Error::new(
        Kind::NeedsRoot,
        message,
        vec![Step::say("Run the same command with sudo.")],
    )
}

type Expected = std::result::Result<nft::Table, nft::NoTrial>;

/// Whether the kernel has these rules, locked. Where the rules cannot be
/// tried beforehand, the service's word has to do.
fn in_force(expected: &Expected) -> Result<bool> {
    let now = nft::ours(&nft::everything()?);
    Ok(now.is_some_and(|now| {
        now.owned
            && expected
                .as_ref()
                .map_or(true, |expected| now.same(expected))
    }))
}

/// `None`: the file is in force. Else what stopped it.
fn load_and_look(expected: &Expected) -> Result<Option<String>> {
    if let Some(problem) = hold::tell_to_load()?.problem {
        return Ok(Some(problem));
    }
    Ok((!in_force(expected)?)
        .then(|| "The rules in the kernel are other ones than those of the file.".to_owned()))
}

/// `load`, after an edit by hand.
pub fn load() -> Result<LoadAnswer> {
    if !is_root() {
        return Err(needs_root("Loading the rules needs administrator rights."));
    }
    let _alone = hold::one_at_a_time()?;
    let parse = || {
        file::read_text(&paths().config)
            .and_then(|text| file::parse(&text))
            .map_err(|mistake| mistake.error())
    };
    if paths().config.exists() {
        parse()?;
    }
    hold::ensure_running()?;
    let openings = parse()?;
    let expected = nft::expected(&openings)?;
    if let Some(problem) = load_and_look(&expected)? {
        return Err(not_loaded(&format!(
            "{} is not in force: {problem}",
            paths().config.display()
        )));
    }
    let message = format!("{} The active rules match the file.", count(openings.len()));
    Ok(LoadAnswer {
        message,
        open: openings,
    })
}

#[derive(Debug, Serialize)]
pub struct LoadAnswer {
    pub message: String,
    pub open: Vec<Opening>,
}

pub fn count(openings: usize) -> String {
    match openings {
        0 => "Nothing is open.".into(),
        1 => "1 opening.".into(),
        n => format!("{n} openings."),
    }
}

struct Plan {
    text: String,
    answer: Answer,
}

/// What the file becomes, and what to say about it.
fn plan(text: &str, wish: &Wish, preview: bool) -> Result<Plan> {
    let before = file::parse(text).map_err(|mistake| mistake.error())?;
    let listeners = listeners();
    let program = |port: &Port| {
        programs(
            listeners
                .iter()
                .filter(|l| port.covers(&l.port) && !l.this_computer_only()),
        )
    };
    let would = |done: &str, planned: &str| {
        if preview {
            planned.to_owned()
        } else {
            done.to_owned()
        }
    };
    let mut said = Vec::new();
    let mut listening = None;
    let (new, changed) = match wish {
        Wish::Open(opening) => {
            let port = &opening.port;
            listening = program(port);
            let to = opening.from.words();
            let open = covered(&before, port, &opening.from);
            if open {
                said.push(format!(
                    "{port} is already open to {to}. Nothing {}.",
                    would("changed", "would change")
                ));
                let wider: Vec<&Opening> = before
                    .iter()
                    .filter(|o| {
                        o.port.overlaps(port) && !opening.from.senders().covers(&o.from.senders())
                    })
                    .collect();
                if let Some(wider) = wider.first() {
                    said.push(format!("It is open to more than that, by the opening {} for {}. To make it narrower, close that one first.", wider.port, wider.from.words()));
                }
            } else {
                said.push(format!(
                    "{port} {} open to {to}.",
                    would("is now", "would be")
                ));
            }
            said.push(match &listening {
                Some(name) if name == crate::sockets::UNKNOWN => "A program listens there.".into(),
                Some(name) => format!("{name} listens there."),
                None if listeners.iter().any(|l| port.covers(&l.port)) => "The program that listens there takes connections from this computer only, so nobody else can reach it yet.".into(),
                None => "No program listens there now.".into(),
            });
            match opening.from {
                From::Anywhere => said.push("Every network this computer is in can reach it, also the internet if it reaches this computer.".into()),
                From::Private if !open => said.push("Private addresses are not only those at home: a café's network has them too. And a device at home that uses its public IPv6 address is not among them; most programs then try IPv4.".into()),
                _ => {}
            }
            let new = if open {
                text.to_owned()
            } else {
                file::with(text, opening).map_err(|mistake| mistake.error())?
            };
            (new, !open)
        }
        Wish::Close(port) => {
            let new = file::without(text, &|index| {
                before.get(index).is_some_and(|o| o.port == *port)
            })
            .map_err(|mistake| mistake.error())?;
            let exact = before.iter().any(|o| o.port == *port);
            let others: Vec<&Opening> = before
                .iter()
                .filter(|o| o.port != *port && o.port.overlaps(port))
                .collect();
            if !exact {
                if let Some(error) = part_of(port, &others) {
                    return Err(error);
                }
                said.push(format!(
                    "{port} is not open. Nothing {}.",
                    would("changed", "would change")
                ));
            } else {
                said.push(format!("{port} {} closed.", would("is now", "would be")));
                for other in &others {
                    said.push(format!(
                        "The opening {} for {} stays, and lets in what it covers of {port}.",
                        other.port,
                        other.from.words()
                    ));
                }
                let ssh = |p: &Port| {
                    p.proto == Proto::Tcp
                        && (p.first == 22
                            || programs(listeners.iter().filter(|l| l.port == *p))
                                .is_some_and(|name| name.contains("sshd")))
                };
                let mut ports: Vec<Port> = listeners
                    .iter()
                    .map(|l| l.port)
                    .filter(|p| port.covers(p) && ssh(p))
                    .collect();
                let usual = Port {
                    proto: Proto::Tcp,
                    first: 22,
                    last: 22,
                };
                if port.covers(&usual) {
                    ports.push(usual);
                }
                if ports
                    .iter()
                    .any(|ssh| !others.iter().any(|o| o.port.covers(ssh)))
                {
                    said.push("This is the way in over SSH: nobody new can sign in over the network then. A connection that is already there goes on, and can open it again.".into());
                }
            }
            (new, exact)
        }
    };
    let after = file::parse(&new).map_err(|mistake| {
        Error::new(
            Kind::File,
            format!(
                "The file would not be readable after this change ({}). Nothing changed.",
                mistake.what
            ),
            vec![Step::say(format!(
                "Change {} by hand, then load it.",
                paths().config.display()
            ))],
        )
    })?;
    Ok(Plan {
        text: new,
        answer: Answer {
            message: said.join(" "),
            changed,
            preview,
            listening,
            before,
            after,
        },
    })
}

/// A port that is not an opening of its own, but touches others.
fn part_of(port: &Port, others: &[&Opening]) -> Option<Error> {
    let first = others.first()?;
    let steps = others
        .iter()
        .flat_map(|opening| {
            let whole = &opening.port;
            let mut steps = vec![Step::change(
                format!("Close the whole opening {whole}."),
                "close",
                &whole.to_string(),
                None,
                None,
            )];
            let mut rest = Vec::new();
            if whole.first < port.first {
                rest.push(Port {
                    last: port.first - 1,
                    ..*whole
                });
            }
            if whole.last > port.last {
                rest.push(Port {
                    first: port.last + 1,
                    ..*whole
                });
            }
            steps.extend(rest.iter().map(|rest| {
                Step::change(
                    format!("Open {rest} again."),
                    "open",
                    &rest.to_string(),
                    Some(&opening.from.json()),
                    Some(&opening.why),
                )
            }));
            steps
        })
        .collect();
    let message = if others.len() == 1 {
        format!(
            "{port} is not an opening of its own: it is part of {}, \"{}\". Nothing changed.",
            first.port, first.why
        )
    } else {
        let names: Vec<String> = others.iter().map(|o| o.port.to_string()).collect();
        format!(
            "{port} is not an opening of its own: it touches {}. Nothing changed.",
            names.join(", ")
        )
    };
    Some(Error::argument(Kind::PartOfOpening, "port", message, steps))
}

/// Whether this runs in the mark of an AI: a service of recagent's own slice.
fn in_mark() -> bool {
    std::fs::read_to_string("/proc/self/cgroup").is_ok_and(|groups| {
        groups.lines().any(|line| {
            line.strip_prefix("0::/agent.slice/agent-")
                .and_then(|unit| unit.strip_suffix(".service"))
                .and_then(|unit| unit.split_once('-'))
                .is_some_and(|(uid, number)| {
                    let is_number =
                        |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
                    is_number(uid) && is_number(number)
                })
        })
    })
}

/// The date here, as 2026-12-26.
pub fn today() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    // SAFETY: both pointers are to values that live through the call.
    let day = unsafe {
        let mut day: libc::tm = std::mem::zeroed();
        libc::localtime_r(&(now as _), &raw mut day);
        day
    };
    format!(
        "{:04}-{:02}-{:02}",
        day.tm_year + 1900,
        day.tm_mon + 1,
        day.tm_mday
    )
}
