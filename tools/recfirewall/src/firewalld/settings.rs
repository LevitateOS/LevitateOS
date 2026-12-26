//! firewalld's files as they are on the disk, and what NetworkManager and the
//! SSH server say about them.

use std::collections::BTreeMap;
use std::ffi::CStr;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::Context;

use super::xml::{elements, Element};
use crate::paths::paths;
use crate::rules::GUEST_BRIDGES;

/// firewalld could not use its settings either. It then ran with its standard
/// ones, whatever the others said.
#[derive(Debug)]
pub struct Stock(pub String);

impl fmt::Display for Stock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Stock {}

const FOLDERS: [&str; 4] = ["zones", "policies", "ipsets", "services"];

pub struct Settings {
    etc: BTreeMap<(&'static str, String), Vec<Element>>,
    pub direct: Option<Vec<Element>>,
    pub default_zone: String,
    pub connections: Vec<Connection>,
}

/// One network that NetworkManager knows.
pub struct Connection {
    pub name: String,
    pub zone: Option<String>,
    pub interface: Option<String>,
    /// Whether it takes any wireless interface, or any with a cable.
    any: Option<Kind>,
    pub wireless: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Cable,
    Wireless,
}

fn wireless(interface: &str) -> bool {
    ["wireless", "phy80211"]
        .iter()
        .any(|what| fs::exists(format!("/sys/class/net/{interface}/{what}")).unwrap_or(false))
}

impl Connection {
    /// Whether this interface surely is in this network's zone.
    pub fn takes(&self, interface: &str) -> bool {
        let kind = if wireless(interface) {
            Kind::Wireless
        } else {
            Kind::Cable
        };
        match &self.interface {
            Some(one) => one == interface,
            None => self.any == Some(kind),
        }
    }
}

/// `None`: it is not there. Any other mistake is one, so that nothing counts
/// as absent that could only not be read.
fn text(path: &Path) -> anyhow::Result<Option<String>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("{} cannot be read", path.display())),
    }
}

/// The files in a folder, in the order of their names.
fn files(folder: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let list = match fs::read_dir(folder) {
        Ok(list) => list,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(error) => {
            return Err(error).with_context(|| format!("{} cannot be read", folder.display()))
        }
    };
    let mut found = Vec::new();
    for entry in list {
        let path = entry?.path();
        if !path.is_dir() {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

fn xml(path: &Path) -> anyhow::Result<Option<Vec<Element>>> {
    let Some(text) = text(path)? else {
        return Ok(None);
    };
    match elements(&text) {
        Ok(all) => Ok(Some(all)),
        Err(error) => Err(Stock(format!("{} cannot be read ({error})", path.display())).into()),
    }
}

impl Settings {
    pub fn read() -> anyhow::Result<Settings> {
        let folder = &paths().firewalld_etc;
        let mut etc = BTreeMap::new();
        for kind in FOLDERS {
            for path in files(&folder.join(kind))? {
                let Some(name) = path
                    .file_name()
                    .and_then(|name| name.to_str()?.strip_suffix(".xml"))
                else {
                    continue;
                };
                if let Some(all) = xml(&path)? {
                    etc.insert((kind, name.to_owned()), all);
                }
            }
        }
        // The first is a link to the second on our systems. An editor can
        // leave only the second.
        let mut main = text(&folder.join("firewalld.conf"))?;
        if main.is_none() {
            main = text(&folder.join("firewalld-standard.conf"))?;
        }
        let default_zone = main
            .unwrap_or_default()
            .lines()
            .filter_map(|line| line.trim().split_once('='))
            .find(|(name, _)| name.trim() == "DefaultZone")
            .map(|(_, value)| value.trim().to_owned())
            .filter(|zone| !zone.is_empty())
            .unwrap_or_else(|| "public".into());
        Ok(Settings {
            etc,
            direct: xml(&folder.join("direct.xml"))?,
            default_zone,
            connections: connections()?,
        })
    }

    pub fn path(&self, kind: &str, name: &str) -> PathBuf {
        paths().firewalld_etc.join(kind).join(format!("{name}.xml"))
    }

    /// The names of what somebody wrote in /etc.
    pub fn names(&self, kind: &str) -> Vec<String> {
        self.etc
            .keys()
            .filter(|(of, _)| *of == kind)
            .map(|(_, name)| name.clone())
            .collect()
    }

    /// The person's own file, else the one firewalld came with.
    pub fn find(&self, kind: &'static str, name: &str) -> anyhow::Result<Option<Vec<Element>>> {
        if let Some(all) = self.etc.get(&(kind, name.to_owned())) {
            return Ok(Some(all.clone()));
        }
        if name.is_empty() || name.contains('/') || name.starts_with('.') {
            return Ok(None);
        }
        let path = paths().firewalld_usr.join(kind).join(format!("{name}.xml"));
        xml(&path)
    }
}

/// The folder of another program's settings, beside firewalld's.
fn beside(name: &str) -> PathBuf {
    paths().firewalld_etc.with_file_name(name)
}

pub fn connections() -> anyhow::Result<Vec<Connection>> {
    let mut found = Vec::new();
    for path in files(&beside("NetworkManager").join("system-connections"))? {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        // An editor's or a program's own copies are no networks.
        if name.starts_with('.') || name.ends_with('~') {
            continue;
        }
        let Some(text) = text(&path)? else { continue };
        let mut section = "";
        let mut fields: BTreeMap<(&str, &str), &str> = BTreeMap::new();
        for line in text.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = name;
            } else if let Some((key, value)) = line.split_once('=') {
                fields.insert((section, key.trim()), value.trim());
            }
        }
        let get = |section, key| {
            fields
                .get(&(section, key))
                .filter(|value| !value.is_empty())
                .map(|value| (*value).to_owned())
        };
        // One cable of a bridge or a bond has no addresses of its own, and
        // what NetworkManager is not to use is no network either.
        if ["master", "controller"]
            .iter()
            .any(|key| get("connection", key).is_some())
            || get("connection", "type").as_deref() == Some("loopback")
        {
            continue;
        }
        let interface = get("connection", "interface-name");
        if interface.as_deref().is_some_and(for_guests) {
            continue;
        }
        let shared = ["ipv4", "ipv6"]
            .iter()
            .any(|family| get(family, "method").as_deref() == Some("shared"));
        let wireless = matches!(
            get("connection", "type").as_deref(),
            Some("wifi" | "802-11-wireless")
        );
        let any = match get("connection", "type").as_deref() {
            Some("ethernet" | "802-3-ethernet") => Some(Kind::Cable),
            Some("wifi" | "802-11-wireless") => Some(Kind::Wireless),
            _ => None,
        }
        // Bound to one device by its hardware address: not known which.
        .filter(|_| !fields.keys().any(|(_, key)| *key == "mac-address"));
        found.push(Connection {
            name: get("connection", "id")
                .unwrap_or_else(|| name.trim_end_matches(".nmconnection").to_owned()),
            // NetworkManager puts a network it shares in a zone of its own.
            zone: get("connection", "zone").or_else(|| shared.then(|| "nm-shared".into())),
            interface,
            any,
            wireless,
        });
    }
    Ok(found)
}

/// The networks of containers and virtual machines have fixed rules.
pub fn for_guests(interface: &str) -> bool {
    GUEST_BRIDGES
        .iter()
        .any(|start| interface.starts_with(start))
}

/// The network interfaces there are, apart from those of this computer alone
/// and of guests.
pub fn interfaces() -> Vec<String> {
    let mut found = Vec::new();
    // SAFETY: the list ends with an entry without a name, and is given back
    // after its last use.
    unsafe {
        let list = libc::if_nameindex();
        let mut at = list;
        while !at.is_null() && !(*at).if_name.is_null() {
            found.push(CStr::from_ptr((*at).if_name).to_string_lossy().into_owned());
            at = at.add(1);
        }
        if !list.is_null() {
            libc::if_freenameindex(list);
        }
    }
    found.retain(|name| {
        name != "lo"
            && !for_guests(name)
            && !fs::exists(format!("/sys/class/net/{name}/master")).unwrap_or(false)
    });
    found
}

/// Whether a network that nobody has set up yet can come: over a wireless
/// interface, or over a network card whose driver is not loaded yet, as this
/// runs early in a start. firewalld would have it in the default zone.
pub fn more_can_come(here: &[String]) -> bool {
    let card = |device: &Path| {
        fs::read_to_string(device.join("class")).is_ok_and(|class| class.starts_with("0x02"))
            && !device.join("driver").exists()
    };
    here.is_empty()
        || here.iter().any(|interface| wireless(interface))
        || fs::read_dir("/sys/bus/pci/devices")
            .is_ok_and(|all| all.flatten().any(|device| card(&device.path())))
}

/// The ports the SSH server listens on.
pub fn ssh_ports() -> Vec<u16> {
    let folder = beside("ssh");
    let mut files = files(&folder.join("sshd_config.d")).unwrap_or_default();
    files.push(folder.join("sshd_config"));
    let mut ports = Vec::new();
    for line in files
        .iter()
        .filter_map(|path| text(path).ok()?)
        .collect::<Vec<_>>()
        .iter()
        .flat_map(|text| text.lines())
    {
        let line = line.trim().replace(['=', '"'], " ");
        let mut words = line.split_whitespace();
        let (name, value) = (words.next().unwrap_or_default(), words.next());
        let port = match name.to_lowercase().as_str() {
            "port" => value,
            // An IPv6 address without brackets has no port after it.
            "listenaddress" => value
                .filter(|v| v.starts_with('[') || v.matches(':').count() == 1)
                .and_then(|v| v.rsplit_once(':'))
                .map(|(_, port)| port),
            _ => None,
        };
        if let Some(port) = port.and_then(|port| port.parse().ok()).filter(|p| *p != 0) {
            if !ports.contains(&port) {
                ports.push(port);
            }
        }
    }
    if ports.is_empty() {
        ports.push(22);
    }
    ports
}
