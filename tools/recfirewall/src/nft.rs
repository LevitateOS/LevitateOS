//! The system's `nft`, and what it says about the rules in the kernel.

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::answer::{clean, Error, Result};
use crate::opening::{Opening, Port, Proto};
use crate::paths::{is_root, paths, SEARCH};
use crate::rules::{render, TABLE};

/// Longer than the slowest computer needs for thousands of addresses.
const LIMIT: Duration = Duration::from_secs(60);

pub struct Ran {
    pub ok: bool,
    pub out: Vec<u8>,
    pub err: String,
}

/// Runs a program with a clean environment and a time limit.
pub fn run(command: &mut Command, input: &str, limit: Duration) -> std::io::Result<Ran> {
    let mut child = command
        .env_clear()
        .env("PATH", SEARCH)
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (stdin, stdout, stderr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    std::thread::scope(|scope| {
        // A program that does not read its input ends this with an error,
        // which says less than the program's own.
        scope.spawn(move || stdin.map(|mut pipe| pipe.write_all(input.as_bytes())));
        fn all(pipe: Option<impl Read>) -> Vec<u8> {
            let mut bytes = Vec::new();
            let _ = pipe.map(|mut pipe| pipe.read_to_end(&mut bytes));
            bytes
        }
        let out = scope.spawn(move || all(stdout));
        let err = scope.spawn(move || all(stderr));
        let end = Instant::now() + limit;
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break Some(status);
            }
            if Instant::now() >= end {
                child.kill()?;
                child.wait()?;
                break None;
            }
            std::thread::sleep(Duration::from_millis(2));
        };
        let (out, err) = (
            out.join().unwrap_or_default(),
            err.join().unwrap_or_default(),
        );
        let mut err = String::from_utf8_lossy(&err).trim().to_owned();
        if status.is_none() {
            err = format!("It did not finish in {} seconds. {err}", limit.as_secs());
        }
        Ok(Ran {
            ok: status.is_some_and(|status| status.success()),
            out,
            err,
        })
    })
}

/// The path of a program of the system.
pub fn program(name: &str) -> Option<PathBuf> {
    SEARCH
        .split(':')
        .map(|folder| Path::new(folder).join(name))
        .find(|path| path.is_file())
}

fn nft(arguments: &[&str], input: &str) -> Result<Ran> {
    let nft = paths().nft.clone().or_else(|| program("nft")).ok_or_else(|| Error::nft("The program nft is not on this computer, so its rules can be neither read nor set."))?;
    run(Command::new(&nft).args(arguments), input, LIMIT)
        .map_err(|error| Error::nft(format!("{} does not start: {error}.", nft.display())))
}

/// The first lines of what nft said, in one line.
fn said(ran: &Ran) -> String {
    let lines: Vec<&str> = ran
        .err
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('^'))
        .take(2)
        .collect();
    clean(&if lines.is_empty() {
        "it gave no reason".to_owned()
    } else {
        lines.join(" / ")
    })
}

/// Loads the rules in one step. On an error the old ones stay.
pub fn load(openings: &[Opening], refused: &[Refused]) -> Result<()> {
    let ran = nft(&["-f", "-"], &render(openings, refused))?;
    if ran.ok {
        return Ok(());
    }
    Err(Error::nft(format!(
        "nft refused the rules: {}.",
        said(&ran)
    )))
}

/// One list of `nft -j`, without the outer wrapping.
fn list(what: &[&str]) -> Result<std::result::Result<Vec<Value>, String>> {
    let ran = nft(&[&["-j", "list"], what].concat(), "")?;
    if !ran.ok {
        return Ok(Err(said(&ran)));
    }
    let answer: Value = serde_json::from_slice(&ran.out)
        .map_err(|error| Error::nft(format!("The answer of nft cannot be read: {error}.")))?;
    match answer {
        Value::Object(mut map) => match map.remove("nftables") {
            Some(Value::Array(items)) => Ok(Ok(items)),
            _ => Err(Error::nft("The answer of nft has no rules in it.")),
        },
        _ => Err(Error::nft("The answer of nft has no rules in it.")),
    }
}

/// Everything in the kernel.
pub fn everything() -> Result<Vec<Value>> {
    list(&["ruleset"])?.map_err(|said| Error::nft(format!("nft cannot read the rules: {said}.")))
}

/// One object of a list: its kind, and itself.
pub fn object(item: &Value) -> Option<(&str, &Value)> {
    item.as_object()?
        .iter()
        .next()
        .map(|(kind, body)| (kind.as_str(), body))
}

/// Whether an object belongs to our table.
pub fn is_ours(item: &Value) -> bool {
    object(item).is_some_and(|(kind, body)| {
        let table = if kind == "table" {
            &body["name"]
        } else {
            &body["table"]
        };
        body["family"] == "inet" && table == TABLE
    })
}

pub struct Table {
    /// Every object of the table in a form that can be compared.
    form: Vec<String>,
    pub owned: bool,
    pub refused: Vec<Refused>,
}

/// Our table in a list. `None`: it is not there.
pub fn ours(items: &[Value]) -> Option<Table> {
    let ours: Vec<&Value> = items.iter().filter(|item| is_ours(item)).collect();
    let table = ours.iter().find_map(|item| item.get("table"))?;
    let owned = table["flags"]
        .as_array()
        .is_some_and(|flags| flags.iter().any(|flag| flag == "owner"))
        || table["flags"] == "owner";
    let mut form = Vec::new();
    let mut refused = Vec::new();
    for item in &ours {
        let Some((kind, body)) = object(item) else {
            continue;
        };
        let name = body["name"].as_str().unwrap_or_default();
        let memory = kind == "set" && (name == "refused4" || name == "refused6");
        if memory {
            refused.extend(
                body["elem"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Refused::read),
            );
        }
        if kind != "table" {
            form.push(format!("{kind} {}", canonical(body, memory)));
        }
    }
    // The order of rules in their chain counts, that of the other objects not.
    form.sort_by_key(|line| {
        if line.starts_with("rule ") {
            String::new()
        } else {
            line.clone()
        }
    });
    refused.sort_by_key(|r| std::cmp::Reverse(r.seconds_left));
    Some(Table {
        form,
        owned,
        refused,
    })
}

impl Table {
    pub fn same(&self, other: &Table) -> bool {
        self.form == other.form
    }
}

/// An object without what differs from one load to the next: handles,
/// counters, and what a memory holds. Sets in one order.
fn canonical(value: &Value, memory: bool) -> Value {
    match value {
        Value::Object(map) => map
            .iter()
            .filter(|(key, _)| {
                !matches!(key.as_str(), "handle" | "index" | "count") && !(memory && *key == "elem")
            })
            .map(|(key, value)| {
                let mut value = canonical(value, false);
                if let ("elem" | "set", Value::Array(items)) = (key.as_str(), &mut value) {
                    items.sort_by_cached_key(Value::to_string);
                }
                (key.clone(), value)
            })
            .collect::<serde_json::Map<_, _>>()
            .into(),
        Value::Array(items) => items.iter().map(|item| canonical(item, false)).collect(),
        other => other.clone(),
    }
}

/// An address that was refused, on which port, and how often.
#[derive(Debug, Clone)]
pub struct Refused {
    pub address: IpAddr,
    pub port: Port,
    pub times: u64,
    pub bytes: u64,
    pub seconds_left: u64,
}

impl Refused {
    fn read(item: &Value) -> Option<Refused> {
        let item = item.get("elem").unwrap_or(item);
        let [address, proto, port] = item["val"]["concat"].as_array()?.as_slice() else {
            return None;
        };
        let proto = match proto
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| proto.to_string())
            .as_str()
        {
            "tcp" | "6" => Proto::Tcp,
            "udp" | "17" => Proto::Udp,
            _ => return None,
        };
        let port = u16::try_from(port.as_u64()?).ok()?;
        Some(Refused {
            address: address.as_str()?.parse().ok()?,
            port: Port {
                proto,
                first: port,
                last: port,
            },
            times: item["counter"]["packets"].as_u64()?,
            bytes: item["counter"]["bytes"].as_u64()?,
            seconds_left: item["expires"].as_u64().unwrap_or(1),
        })
    }
}

/// What the rules in force remember. Nothing when there are none yet.
pub fn remembered() -> Vec<Refused> {
    match list(&["table", "inet", TABLE]) {
        Ok(Ok(items)) => ours(&items).map(|table| table.refused).unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// How the kernel shows these openings: they are loaded in an empty network
/// of their own, which is gone after it, and read back. This is also the
/// kernel's own verdict on rules that are not in force yet.
pub fn expected(openings: &[Opening]) -> Result<std::result::Result<Table, NoTrial>> {
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                // SAFETY: gives this thread alone an empty network, and with it
                // the programs it starts. The thread ends with this block.
                if unsafe { libc::unshare(libc::CLONE_NEWNET) } != 0 {
                    return Ok(Err(NoTrial(std::io::Error::last_os_error().to_string())));
                }
                load(openings, &[])?;
                ours(&everything()?)
                    .map(Ok)
                    .ok_or_else(|| Error::nft("The rules could not be read back."))
            })
            .join()
            .unwrap_or_else(|_| Err(Error::nft("The rules could not be tried.")))
    })
}

/// This computer allows no network to try rules in, as inside a container.
#[derive(Debug)]
pub struct NoTrial(pub String);

pub fn need_root() -> Option<String> {
    (!is_root()).then(|| "Reading the rules needs administrator rights.".to_owned())
}

/// The tables of other programs, as `family name`.
pub fn other_tables(items: &[Value]) -> BTreeSet<(String, String)> {
    items
        .iter()
        .filter(|item| !is_ours(item))
        .filter_map(|item| item.get("table"))
        .filter_map(|table| {
            Some((
                table["family"].as_str()?.to_owned(),
                table["name"].as_str()?.to_owned(),
            ))
        })
        .collect()
}
