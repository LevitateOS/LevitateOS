//! What listens on this computer, from /proc, and which program it is.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::CStr;
use std::fs;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::process::Command;
use std::time::Duration;

use serde_json::Value;

use crate::answer::clean;
use crate::opening::{Port, Proto};
use crate::rules::GUEST_BRIDGES;

/// The name for a program that this account may not look at.
pub const UNKNOWN: &str = "unknown";

#[derive(Debug, Clone)]
pub struct Listener {
    pub address: IpAddr,
    pub port: Port,
    pub program: String,
    kernel: bool,
    /// On `::`, and its program asked for no IPv4.
    v6_only: bool,
}

impl Listener {
    pub fn this_computer_only(&self) -> bool {
        self.address.to_canonical().is_loopback()
    }

    /// Whether a packet to an address of this family reaches it. A socket on
    /// `::` takes IPv4 too, unless its program asked otherwise.
    pub fn takes(&self, v4: bool) -> bool {
        match self.address {
            IpAddr::V6(v6) if v6.is_unspecified() => !(v4 && self.v6_only),
            address => address.to_canonical().is_ipv4() == v4,
        }
    }
}

/// The names of the programs that listen on a port, or `None`.
pub fn programs<'a>(listeners: impl Iterator<Item = &'a Listener>) -> Option<String> {
    let mut names: Vec<&str> = listeners.map(|l| l.program.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    if names.len() > 1 {
        names.retain(|name| *name != UNKNOWN);
    }
    (!names.is_empty()).then(|| names.join(", "))
}

pub fn listeners() -> Vec<Listener> {
    let mut found = Vec::new();
    for (table, proto, state) in [
        ("tcp", Proto::Tcp, "0A"),
        ("tcp6", Proto::Tcp, "0A"),
        ("udp", Proto::Udp, "07"),
        ("udp6", Proto::Udp, "07"),
    ] {
        let text = fs::read_to_string(format!("/proc/self/net/{table}")).unwrap_or_default();
        for line in text.lines().skip(1) {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let (Some(local), Some(inode)) = (fields.get(1), fields.get(9)) else {
                continue;
            };
            if fields.get(3) != Some(&state) {
                continue;
            }
            let Some((address, port)) = local.split_once(':') else {
                continue;
            };
            let (Some(address), Ok(port)) = (address_of(address), u16::from_str_radix(port, 16))
            else {
                continue;
            };
            if port != 0 {
                found.push((
                    address,
                    Port {
                        proto,
                        first: port,
                        last: port,
                    },
                    inode.parse::<u64>().unwrap_or(0),
                ));
            }
        }
    }
    let v6_only = v6_only();
    let names = names(&found.iter().map(|(_, _, inode)| *inode).collect());
    let activated = if names.values().any(|(pid, _)| *pid == 1) {
        activated()
    } else {
        HashMap::new()
    };
    found
        .into_iter()
        .map(|(address, port, inode)| {
            let program = match names.get(&inode) {
                // The kernel's own, such as WireGuard.
                None if inode == 0 => "the kernel".to_owned(),
                None => UNKNOWN.to_owned(),
                // systemd listens for a program it starts when it is needed.
                Some((1, name)) => activated
                    .get(&port.first)
                    .cloned()
                    .unwrap_or_else(|| name.clone()),
                Some((_, name)) => name.clone(),
            };
            Listener {
                address,
                port,
                program,
                kernel: inode == 0,
                v6_only: v6_only.contains(&(port, inode)),
            }
        })
        .collect()
}

/// The sockets that take IPv6 only, by port and inode. /proc does not tell;
/// the kernel does over netlink, to everybody. When it cannot be asked, none.
fn v6_only() -> HashSet<(Port, u64)> {
    const SOCK_DIAG_BY_FAMILY: u16 = 20;
    const INET_DIAG_SKV6ONLY: u16 = 11;
    /// The header of a message, and the kernel's struct inet_diag_msg.
    const HEADER: usize = 16;
    const SOCKET: usize = 72;
    let mut found = HashSet::new();
    // SAFETY: a new descriptor, checked, and owned by nobody else.
    let socket = unsafe {
        let fd = libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_RAW | libc::SOCK_CLOEXEC,
            libc::NETLINK_SOCK_DIAG,
        );
        if fd < 0 {
            return found;
        }
        OwnedFd::from_raw_fd(fd)
    };
    let limit = libc::timeval {
        tv_sec: 5,
        tv_usec: 0,
    };
    // SAFETY: the pointer and the length are those of `limit`.
    unsafe {
        libc::setsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_RCVTIMEO,
            (&raw const limit).cast(),
            size_of_val(&limit) as libc::socklen_t,
        )
    };
    // The states of /proc: TCP that listens, UDP without a peer.
    for (proto, number, state) in [
        (Proto::Tcp, libc::IPPROTO_TCP, 0x0a),
        (Proto::Udp, libc::IPPROTO_UDP, 0x07),
    ] {
        // struct inet_diag_req_v2: every IPv6 socket in this state.
        let mut ask = ((HEADER + 56) as u32).to_ne_bytes().to_vec();
        ask.extend(SOCK_DIAG_BY_FAMILY.to_ne_bytes());
        ask.extend(((libc::NLM_F_REQUEST | libc::NLM_F_DUMP) as u16).to_ne_bytes());
        ask.extend([0; 8]);
        ask.extend([libc::AF_INET6 as u8, number as u8, 0, 0]);
        ask.extend((1u32 << state).to_ne_bytes());
        ask.extend([0; 48]);
        // SAFETY: the pointer and the length are those of `ask`.
        let sent = unsafe { libc::send(socket.as_raw_fd(), ask.as_ptr().cast(), ask.len(), 0) };
        if sent < 0 {
            continue;
        }
        let mut answer = vec![0u8; 1 << 16];
        'more: loop {
            // SAFETY: the pointer and the length are those of `answer`.
            let got = unsafe {
                libc::recv(
                    socket.as_raw_fd(),
                    answer.as_mut_ptr().cast(),
                    answer.len(),
                    0,
                )
            };
            let Ok(got) = usize::try_from(got) else { break };
            let mut rest = &answer[..got.min(answer.len())];
            if rest.is_empty() {
                break;
            }
            while rest.len() >= HEADER {
                let length = u32::from_ne_bytes([rest[0], rest[1], rest[2], rest[3]]) as usize;
                let kind = u16::from_ne_bytes([rest[4], rest[5]]);
                if kind != SOCK_DIAG_BY_FAMILY || !(HEADER..=rest.len()).contains(&length) {
                    // The end, or an error.
                    break 'more;
                }
                let message = &rest[HEADER..length];
                rest = &rest[length.next_multiple_of(4).min(rest.len())..];
                if message.len() < SOCKET {
                    continue;
                }
                let port = u16::from_be_bytes([message[4], message[5]]);
                let inode =
                    u32::from_ne_bytes([message[68], message[69], message[70], message[71]]);
                let mut more = &message[SOCKET..];
                while more.len() >= 4 {
                    let length = usize::from(u16::from_ne_bytes([more[0], more[1]]));
                    if !(4..=more.len()).contains(&length) {
                        break;
                    }
                    if u16::from_ne_bytes([more[2], more[3]]) == INET_DIAG_SKV6ONLY
                        && more.get(4).is_some_and(|only| *only != 0)
                    {
                        found.insert((
                            Port {
                                proto,
                                first: port,
                                last: port,
                            },
                            inode.into(),
                        ));
                    }
                    more = &more[length.next_multiple_of(4).min(more.len())..];
                }
            }
        }
    }
    found
}

/// An address as /proc writes it: 32 bit words in hexadecimal, each in the
/// order of this computer.
fn address_of(text: &str) -> Option<IpAddr> {
    let mut bytes = Vec::new();
    for at in (0..text.len()).step_by(8) {
        bytes.extend(
            u32::from_str_radix(text.get(at..at + 8)?, 16)
                .ok()?
                .to_ne_bytes(),
        );
    }
    if let Ok(v4) = <[u8; 4]>::try_from(bytes.as_slice()) {
        return Some(Ipv4Addr::from(v4).into());
    }
    <[u8; 16]>::try_from(bytes.as_slice())
        .ok()
        .map(|v6| Ipv6Addr::from(v6).into())
}

/// The process behind each socket. A program that got its socket from systemd
/// counts before systemd.
fn names(inodes: &HashSet<u64>) -> HashMap<u64, (u32, String)> {
    let mut names: HashMap<u64, (u32, String)> = HashMap::new();
    let mut pids: Vec<u32> = fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
        .collect();
    pids.sort_unstable();
    for pid in pids {
        let Ok(files) = fs::read_dir(format!("/proc/{pid}/fd")) else {
            continue;
        };
        for file in files.flatten() {
            let Ok(target) = fs::read_link(file.path()) else {
                continue;
            };
            let Some(inode) = target
                .to_str()
                .and_then(|t| t.strip_prefix("socket:[")?.strip_suffix(']')?.parse().ok())
            else {
                continue;
            };
            if !inodes.contains(&inode) || names.get(&inode).is_some_and(|(before, _)| *before != 1)
            {
                continue;
            }
            let name = clean(
                fs::read_to_string(format!("/proc/{pid}/comm"))
                    .unwrap_or_default()
                    .trim(),
            );
            names.insert(
                inode,
                (
                    pid,
                    if name.is_empty() {
                        UNKNOWN.to_owned()
                    } else {
                        name
                    },
                ),
            );
        }
    }
    names
}

/// The service systemd starts for each port it listens on itself.
fn activated() -> HashMap<u16, String> {
    let read = || -> Option<Value> {
        let mut command = Command::new(crate::nft::program("systemctl")?);
        command.args(["list-sockets", "--output=json"]);
        serde_json::from_slice(
            &crate::nft::run(&mut command, "", Duration::from_secs(10))
                .ok()?
                .out,
        )
        .ok()
    };
    let list = read().unwrap_or_default();
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|socket| {
            let port = socket["listen"]
                .as_str()?
                .rsplit_once(':')?
                .1
                .parse()
                .ok()?;
            let unit = socket["activates"]
                .as_str()
                .or_else(|| socket["unit"].as_str())?;
            let name = unit.split(['@', '.']).next()?;
            Some((port, clean(name)))
        })
        .collect()
}

/// The programs that listen for the network, apart from what is no server:
/// the answers a program waits for on a port it got at random, and DHCP's own
/// two ports, which the fixed rules and the kernel take care of.
pub fn worth_naming(listeners: &[Listener]) -> BTreeMap<Port, Vec<&Listener>> {
    let random = fs::read_to_string("/proc/sys/net/ipv4/ip_local_port_range")
        .ok()
        .and_then(|text| {
            let mut numbers = text
                .split_whitespace()
                .filter_map(|n| n.parse::<u16>().ok());
            Some(numbers.next()?..=numbers.next()?)
        })
        .unwrap_or(32768..=60999);
    let guests: Vec<IpAddr> = own_addresses()
        .into_iter()
        .filter(|(name, _)| is_guest_bridge(name))
        .map(|(_, address)| address)
        .collect();
    let mut found: BTreeMap<Port, Vec<&Listener>> = BTreeMap::new();
    for listener in listeners.iter().filter(|l| !l.this_computer_only()) {
        let port = listener.port.first;
        if listener.port.proto == Proto::Udp
            && (matches!(port, 68 | 546) || (random.contains(&port) && !listener.kernel))
        {
            continue;
        }
        // A container program's own DNS and DHCP: its guests reach them.
        if matches!(port, 53 | 67) && guests.contains(&listener.address)
            || port == 67 && !guests.is_empty()
        {
            continue;
        }
        found.entry(listener.port).or_default().push(listener);
    }
    found
}

fn is_guest_bridge(name: &str) -> bool {
    GUEST_BRIDGES.iter().any(|start| name.starts_with(start))
        && fs::exists(format!("/sys/class/net/{name}/bridge")).unwrap_or(false)
}

/// The addresses of this computer, with the name of their network interface.
pub fn own_addresses() -> Vec<(String, IpAddr)> {
    let mut found = Vec::new();
    let mut first: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs gives a list that stays valid until freeifaddrs;
    // every pointer in it is checked before it is followed, and an address is
    // read as the kind its family says.
    unsafe {
        if libc::getifaddrs(&raw mut first) != 0 {
            return found;
        }
        let mut next = first;
        while let Some(entry) = next.as_ref() {
            next = entry.ifa_next;
            let Some(address) = entry.ifa_addr.as_ref() else {
                continue;
            };
            let address: IpAddr = match i32::from(address.sa_family) {
                libc::AF_INET => Ipv4Addr::from(u32::from_be(
                    (*entry.ifa_addr.cast::<libc::sockaddr_in>())
                        .sin_addr
                        .s_addr,
                ))
                .into(),
                libc::AF_INET6 => Ipv6Addr::from(
                    (*entry.ifa_addr.cast::<libc::sockaddr_in6>())
                        .sin6_addr
                        .s6_addr,
                )
                .into(),
                _ => continue,
            };
            found.push((
                CStr::from_ptr(entry.ifa_name)
                    .to_string_lossy()
                    .into_owned(),
                address,
            ));
        }
        libc::freeifaddrs(first);
    }
    found
}
