//! The one-time move from firewalld: the open ports and services of the zone
//! in use go into the file. What has no counterpart is listed for the AI or
//! the person, and never guessed at.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context};

use crate::answer::clean;
use crate::file;
use crate::opening::{covered, From, Opening, Port};
use crate::paths::paths;

/// One line for each thing that was left. Its presence says that the move is
/// done.
pub fn left_path() -> PathBuf {
    paths().state_dir.join("left-from-firewalld.txt")
}

/// What somebody still has to look at.
pub fn left() -> Vec<String> {
    let text = fs::read_to_string(left_path()).unwrap_or_default();
    text.lines()
        .map(|line| clean(line.trim()))
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

/// Once, at the first start.
pub fn take_over() -> anyhow::Result<()> {
    if fs::exists(left_path())? {
        return Ok(());
    }
    let mut left = Vec::new();
    if fs::exists(&paths().firewalld_etc)? {
        if let Some(taken) = read(&mut left)? {
            put(&taken, &mut left)?;
        }
    }
    let mut text = String::new();
    if !left.is_empty() {
        text += "# What recfirewall did not take over from firewalld. `recfirewall state` shows it.\n# Delete a line when it is dealt with.\n";
        for line in &left {
            text += &format!("{}\n", clean(line));
        }
    }
    file::write(&left_path(), &text)?;
    Ok(())
}

/// Writes the openings into the file. An opening we ship that was closed in
/// firewalld goes: nothing opens that was closed before.
fn put(taken: &[Opening], left: &mut Vec<String>) -> anyhow::Result<()> {
    let path = &paths().config;
    let shipped = file::parse(file::SHIPPED).map_err(|mistake| anyhow!(mistake.what))?;
    let before = match file::read_text(path) {
        Ok(text) => text,
        Err(_) if !fs::exists(path)? => file::SHIPPED.to_owned(),
        Err(mistake) => return Err(anyhow!(mistake.sentence())),
    };
    let openings = match file::parse(&before) {
        Ok(openings) => openings,
        Err(mistake) => {
            left.push(format!(
                "Everything: {} Open what is still wanted by hand.",
                mistake.sentence()
            ));
            return Ok(());
        }
    };
    let closed = |opening: &Opening| {
        shipped.contains(opening) && !covered(taken, &opening.port, &opening.from)
    };
    let text = |result: file::Read<String>| result.map_err(|mistake| anyhow!(mistake.what));
    let mut after = text(file::without(&before, &|index| {
        openings.get(index).is_some_and(closed)
    }))?;
    let mut now = file::parse(&after).map_err(|mistake| anyhow!(mistake.what))?;
    for opening in taken {
        if !covered(&now, &opening.port, &opening.from) {
            after = text(file::with(&after, opening))?;
            now.push(opening.clone());
        }
    }
    if after != before {
        file::write(path, &after)
            .with_context(|| format!("{} cannot be written", path.display()))?;
    }
    Ok(())
}

/// The openings of the zone in use. `None`: they cannot be known, or nobody
/// ever changed them.
fn read(left: &mut Vec<String>) -> anyhow::Result<Option<Vec<Opening>>> {
    let etc = &paths().firewalld_etc;
    let settings = fs::read_to_string(etc.join("firewalld.conf")).unwrap_or_default();
    let zone = settings
        .lines()
        .filter_map(|line| line.trim().split_once('='))
        .find(|(name, _)| name.trim() == "DefaultZone")
        .map_or("public", |(_, value)| value.trim())
        .to_owned();

    for (folder, what) in [("policies", "The policy"), ("ipsets", "The address set")] {
        for name in names(&etc.join(folder)) {
            left.push(format!(
                "{what} \"{name}\" ({})",
                etc.join(folder).join(format!("{name}.xml")).display()
            ));
        }
    }
    if fs::read_to_string(etc.join("direct.xml")).is_ok_and(|text| {
        elements(&text).is_ok_and(|all| {
            all.iter()
                .any(|e| matches!(e.name.as_str(), "rule" | "chain" | "passthrough"))
        })
    }) {
        left.push(format!(
            "Rules of its own ({})",
            etc.join("direct.xml").display()
        ));
    }
    for name in names(&etc.join("zones"))
        .into_iter()
        .filter(|name| *name != zone)
    {
        left.push(format!(
            "The zone \"{name}\", which is not the default one ({})",
            etc.join("zones").join(format!("{name}.xml")).display()
        ));
    }

    for (connection, other) in connections(&zone) {
        left.push(format!(
            "The network \"{connection}\" was in the zone \"{other}\", with openings of its own"
        ));
    }

    let found = [etc, &paths().firewalld_usr]
        .into_iter()
        .map(|folder| folder.join("zones").join(format!("{zone}.xml")))
        .find(|path| path.is_file());
    let Some(path) = found else {
        return Ok(match zone.as_str() {
            // Nobody changed the zone we ship.
            "public" => None,
            // These two let nothing in, whoever wrote them down.
            "block" | "drop" => Some(Vec::new()),
            _ => {
                left.push(format!(
                    "The zone in use, \"{zone}\": its settings were not found"
                ));
                None
            }
        });
    };
    let text =
        fs::read_to_string(&path).with_context(|| format!("{} cannot be read", path.display()))?;
    let elements = match elements(&text) {
        Ok(elements) => elements,
        Err(error) => {
            left.push(format!(
                "The zone in use, \"{zone}\": {} cannot be read ({error})",
                path.display()
            ));
            return Ok(None);
        }
    };

    let mut ports: Vec<(Port, From)> = Vec::new();
    let mut all_open = false;
    for element in elements.iter().filter(|element| element.depth <= 1) {
        let get = |name: &str| {
            element
                .attributes
                .get(name)
                .map(String::as_str)
                .unwrap_or_default()
        };
        let shown = || format!("In the zone \"{zone}\": {}", element.shown());
        match element.name.as_str() {
            "zone" => match get("target") {
                "" | "default" | "%%REJECT%%" => {}
                "ACCEPT" => {
                    all_open = true;
                    left.push(format!("The zone \"{zone}\" let everything in (target ACCEPT). recfirewall lets in what is listed"));
                }
                other => left.push(format!("The zone \"{zone}\" refused without an answer (target {other}). recfirewall answers")),
            },
            "port" => match Port::parse(&format!("{}/{}", get("port"), get("protocol"))) {
                Ok(port) => ports.push((port, From::Anywhere)),
                Err(_) => left.push(shown()),
            },
            "service" => service(get("name"), &mut ports, left, &zone, 0),
            // These say nothing about who gets in.
            "short" | "description" | "interface" | "forward" | "source" => {}
            _ => left.push(shown()),
        }
    }
    let since = crate::change::today();
    let mut taken: Vec<Opening> = ports
        .into_iter()
        .map(|(port, from)| Opening {
            port,
            from,
            why: "Taken over from firewalld".into(),
            by: None,
            since: Some(since.clone()),
        })
        .collect();
    if all_open {
        // What we ship was open too.
        taken.extend(file::parse(file::SHIPPED).unwrap_or_default());
    }
    Ok(Some(taken))
}

/// The names of the settings in a folder.
fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            entry
                .file_name()
                .to_str()?
                .strip_suffix(".xml")
                .map(str::to_owned)
        })
        .collect();
    names.sort();
    names
}

/// The ports of a service, from firewalld's own description of it. That may
/// be gone together with firewalld; then only well known names are certain.
fn service(
    name: &str,
    ports: &mut Vec<(Port, From)>,
    left: &mut Vec<String>,
    zone: &str,
    depth: usize,
) {
    // Always in: the fixed rules have it.
    if name == "dhcpv6-client" {
        return;
    }
    let mut leave = |why: String| {
        left.push(format!(
            "In the zone \"{zone}\": the service \"{name}\"{why}"
        ))
    };
    if name.is_empty() || name.contains('/') || name.starts_with('.') {
        return leave(" has no usable name".into());
    }
    if depth > 8 {
        return leave(" is part of itself".into());
    }
    let found = [&paths().firewalld_etc, &paths().firewalld_usr]
        .into_iter()
        .map(|folder| folder.join("services").join(format!("{name}.xml")))
        .find(|path| path.is_file());
    let Some(path) = found else {
        match KNOWN.iter().find(|(known, _)| *known == name) {
            Some((_, list)) => {
                for port in list.split(' ').filter_map(|port| Port::parse(port).ok()) {
                    ports.push((
                        port,
                        if name == "mdns" {
                            From::Multicast
                        } else {
                            From::Anywhere
                        },
                    ));
                }
            }
            None => leave(", whose ports are not known here".into()),
        }
        return;
    };
    let elements = match fs::read_to_string(&path)
        .map_err(anyhow::Error::from)
        .and_then(|text| elements(&text))
    {
        Ok(elements) => elements,
        Err(error) => return leave(format!(": {} cannot be read ({error})", path.display())),
    };
    let multicast = |address: &String| {
        address.split('/').next().is_some_and(|a| {
            a.parse::<std::net::IpAddr>()
                .is_ok_and(|a| a.is_multicast())
        })
    };
    let mut from = From::Anywhere;
    for element in elements
        .iter()
        .filter(|element| element.name == "destination")
    {
        if element.attributes.is_empty() || !element.attributes.values().all(multicast) {
            return leave(" is limited to some addresses of this computer".into());
        }
        from = From::Multicast;
    }
    let mut included = Vec::new();
    for element in &elements {
        match element.name.as_str() {
            "service" | "short" | "description" | "destination" => {}
            "port" => {
                let get = |name: &str| {
                    element
                        .attributes
                        .get(name)
                        .map(String::as_str)
                        .unwrap_or_default()
                };
                let port = Port::parse(&format!("{}/{}", get("port"), get("protocol")));
                match port {
                    Ok(port) if crate::opening::check_from(&port, &from).is_ok() => {
                        ports.push((port, from.clone()))
                    }
                    _ => leave(format!(": {}", element.shown())),
                }
            }
            // Another service that belongs to this one.
            "include" => included.extend(element.attributes.get("service")),
            // The ports are taken over; what helps the kernel to follow an
            // old protocol has no counterpart.
            _ => leave(format!(": {}", element.shown())),
        }
    }
    for name in included {
        service(name, ports, left, zone, depth + 1);
    }
}

/// The connections that NetworkManager puts in another zone, as (connection,
/// zone).
fn connections(zone: &str) -> Vec<(String, String)> {
    let folder = paths()
        .firewalld_etc
        .with_file_name("NetworkManager")
        .join("system-connections");
    let mut found: Vec<(String, String)> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let text = fs::read_to_string(entry.path()).ok()?;
            let other = text
                .lines()
                .find_map(|line| line.trim().strip_prefix("zone="))
                .map(str::trim)
                .filter(|other| !other.is_empty() && *other != zone)?;
            let name = entry
                .file_name()
                .to_string_lossy()
                .trim_end_matches(".nmconnection")
                .to_owned();
            Some((name, other.to_owned()))
        })
        .collect();
    found.sort();
    found
}

/// Ports that these names have everywhere.
const KNOWN: [(&str, &str); 38] = [
    ("ssh", "22/tcp"),
    ("mdns", "5353/udp"),
    ("http", "80/tcp"),
    ("https", "443/tcp"),
    ("http3", "443/udp"),
    ("dns", "53/tcp 53/udp"),
    ("ntp", "123/udp"),
    ("ipp", "631/tcp 631/udp"),
    ("ipp-client", "631/udp"),
    ("cockpit", "9090/tcp"),
    ("recweb", "9090/tcp"),
    ("nfs", "2049/tcp"),
    ("samba-client", "137/udp 138/udp"),
    ("samba", "137/udp 138/udp 139/tcp 445/tcp"),
    ("smtp", "25/tcp"),
    ("smtps", "465/tcp"),
    ("smtp-submission", "587/tcp"),
    ("imap", "143/tcp"),
    ("imaps", "993/tcp"),
    ("pop3", "110/tcp"),
    ("pop3s", "995/tcp"),
    ("ldap", "389/tcp"),
    ("ldaps", "636/tcp"),
    ("mysql", "3306/tcp"),
    ("postgresql", "5432/tcp"),
    ("redis", "6379/tcp"),
    ("git", "9418/tcp"),
    ("mosh", "60000-61000/udp"),
    ("openvpn", "1194/udp"),
    ("wireguard", "51820/udp"),
    ("rdp", "3389/tcp"),
    ("kdeconnect", "1714-1764/tcp 1714-1764/udp"),
    ("syncthing", "22000/tcp 22000/udp 21027/udp"),
    ("mqtt", "1883/tcp"),
    ("mqtt-tls", "8883/tcp"),
    ("minecraft", "25565/tcp 25565/udp"),
    ("dhcp", "67/udp"),
    ("dhcpv6", "547/udp"),
];

// ------------------------------------------------------- as much XML as this

struct Element {
    name: String,
    /// 0 for the outermost.
    depth: usize,
    attributes: BTreeMap<String, String>,
    /// What is inside a rule, for a person to read.
    inside: String,
}

impl Element {
    fn shown(&self) -> String {
        let attributes: Vec<String> = self
            .attributes
            .iter()
            .map(|(name, value)| format!(" {name}=\"{value}\""))
            .collect();
        let inside = if self.inside.is_empty() {
            String::new()
        } else {
            format!(" with {}", self.inside.trim())
        };
        format!("{}{}{inside}", self.name, attributes.concat())
    }
}

/// The elements of a settings file in the order they start. Text between them
/// is left out.
fn elements(text: &str) -> anyhow::Result<Vec<Element>> {
    let mut found: Vec<Element> = Vec::new();
    // Where each open element is in `found`.
    let mut open: Vec<usize> = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        rest = &rest[start..];
        for (begin, end) in [("<!--", "-->"), ("<?", "?>"), ("<!", ">")] {
            if rest.starts_with(begin) {
                let at = rest
                    .find(end)
                    .ok_or_else(|| anyhow!("a comment has no end"))?;
                rest = &rest[at + end.len()..];
                break;
            }
        }
        if !rest.starts_with('<') || rest.starts_with("<!") || rest.starts_with("<?") {
            continue;
        }
        rest = &rest[1..];
        if let Some(after) = rest.strip_prefix('/') {
            let end = after.find('>').ok_or_else(|| anyhow!("a tag has no end"))?;
            let ended = open
                .pop()
                .ok_or_else(|| anyhow!("a tag ends that never started"))?;
            if found[ended].name != after[..end].trim() {
                return Err(anyhow!("<{}> has no end", found[ended].name));
            }
            rest = &after[end + 1..];
            continue;
        }
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .ok_or_else(|| anyhow!("a tag has no end"))?;
        let mut element = Element {
            name: rest[..end].to_owned(),
            depth: open.len(),
            attributes: BTreeMap::new(),
            inside: String::new(),
        };
        rest = rest[end..].trim_start();
        let closed = loop {
            if let Some(after) = rest.strip_prefix("/>") {
                rest = after;
                break true;
            }
            if let Some(after) = rest.strip_prefix('>') {
                rest = after;
                break false;
            }
            let (name, after) = rest
                .split_once('=')
                .ok_or_else(|| anyhow!("<{}> cannot be read", element.name))?;
            let after = after.trim_start();
            let quote = after
                .chars()
                .next()
                .filter(|c| matches!(c, '"' | '\''))
                .ok_or_else(|| anyhow!("<{}> cannot be read", element.name))?;
            let (value, after) = after[1..]
                .split_once(quote)
                .ok_or_else(|| anyhow!("<{}> cannot be read", element.name))?;
            element
                .attributes
                .insert(name.trim().to_owned(), plain(value));
            rest = after.trim_start();
        };
        if open.len() > 1 {
            let shown = element.shown();
            found[open[1]].inside += &format!(" {shown}");
        }
        found.push(element);
        if !closed {
            open.push(found.len() - 1);
        }
    }
    if let Some(last) = open.last() {
        return Err(anyhow!("<{}> has no end", found[*last].name));
    }
    if found.is_empty() {
        return Err(anyhow!("it is empty"));
    }
    Ok(found)
}

fn plain(value: &str) -> String {
    value
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}
