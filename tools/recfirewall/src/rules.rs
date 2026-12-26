//! The openings as nftables rules: one table, replaced as a whole.

use crate::nft::Refused;
use crate::opening::{merged, From, Opening, Port, Proto};

pub const TABLE: &str = "recfirewall";
/// How many refused addresses and ports the kernel remembers, of IPv4 and of
/// IPv6 each.
pub const REMEMBERED: usize = 1024;
/// The names Podman, Docker and libvirt give the networks of their guests.
/// A bridge that carries this computer's own network has another name.
pub const GUEST_BRIDGES: [&str; 5] = ["podman", "cni-podman", "docker", "br-", "virbr"];

/// The IPv4 addresses that are never on the internet, inside 6to4 addresses
/// (RFC 3964, section 5.3.1): 0/8, 10/8, 127/8, 169.254/16, 172.16/12,
/// 192.168/16 and 224/3. And the two older ways to write IPv4 as IPv6.
const WRAPPED: [&str; 9] = [
    "::/96",
    "::ffff:0:0/96",
    "2002::/24",
    "2002:a00::/24",
    "2002:7f00::/24",
    "2002:a9fe::/32",
    "2002:ac10::/28",
    "2002:c0a8::/32",
    "2002:e000::/19",
];

/// The matches that together take any of these values: one for all single
/// ones, and one for each range or block.
///
/// Never a set with a range in it. While the table is replaced, the kernel
/// can for a moment find nothing in such a set (seen on Linux 6.12), and a
/// connection that is let in would be refused.
fn any_of(key: &str, values: &[String]) -> Vec<String> {
    let (ranges, single): (Vec<&str>, Vec<&str>) = values
        .iter()
        .map(String::as_str)
        .partition(|value| value.contains(['-', '/']));
    let mut matches: Vec<String> = ranges.iter().map(|one| format!("{key} {one}")).collect();
    match single.as_slice() {
        [] => {}
        [one] => matches.push(format!("{key} {one}")),
        many => matches.push(format!("{key} {{ {} }}", many.join(", "))),
    }
    matches
}

/// The input for `nft -f`. `refused` is what the rules in force remember, so
/// that a change does not make the computer forget it.
pub fn render(openings: &[Opening], refused: &[Refused]) -> String {
    let mut text = format!(
        "destroy table inet {TABLE}
table inet {TABLE} {{
\tflags persist
"
    );
    for (set, kind, v4) in [
        ("refused4", "ipv4_addr", true),
        ("refused6", "ipv6_addr", false),
    ] {
        text += &format!("\tset {set} {{ type {kind} . inet_proto . inet_service; size {REMEMBERED}; flags dynamic, timeout; timeout 1h; counter;");
        let known: Vec<String> = refused
            .iter()
            .filter(|r| r.address.is_ipv4() == v4)
            .take(REMEMBERED)
            .map(|r| {
                format!(
                    "{} . {} . {} timeout 1h expires {}s counter packets {} bytes {}",
                    r.address,
                    r.port.proto,
                    r.port.first,
                    r.seconds_left.clamp(1, 3600),
                    r.times,
                    r.bytes
                )
            })
            .collect();
        if !known.is_empty() {
            text += &format!(" elements = {{ {} }};", known.join(", "));
        }
        text += " }\n";
    }

    // An IPv6 packet has to come from where it says. A computer that looks
    // for its neighbours or for a free address has no route back yet.
    text += "\tchain arriving {
\t\ttype filter hook prerouting priority mangle + 10; policy accept;
\t\ticmpv6 type { nd-router-advert, nd-neighbor-solicit } accept
\t\tmeta nfproto ipv6 fib saddr . mark . iif oif missing drop
\t}
";

    text += "\tchain input {
\t\ttype filter hook input priority filter + 10; policy drop;
\t\tiifname \"lo\" accept
\t\tct state established,related accept
\t\tct state invalid drop
";
    for block in WRAPPED {
        text += &format!("\t\tip6 saddr {block} ip6 saddr != :: drop\n");
    }
    text += "\t\tmeta l4proto { icmp, ipv6-icmp } accept
\t\tip6 daddr fe80::/10 udp dport 546 accept
";
    for name in GUEST_BRIDGES {
        let guest = format!("meta iifkind \"bridge\" iifname \"{name}*\"");
        text += &format!("\t\t{guest} udp dport {{ 53, 67 }} accept\n");
        text += &format!("\t\t{guest} tcp dport 53 accept\n");
    }
    for rule in rules_of(openings) {
        text += &format!("\t\t{rule}\n");
    }
    text += "\t\tmeta l4proto { tcp, udp } update @refused4 { ip saddr . meta l4proto . th dport counter }
\t\tmeta l4proto { tcp, udp } update @refused6 { ip6 saddr . meta l4proto . th dport counter }
\t\tmeta l4proto tcp reject with tcp reset
\t\treject with icmpx admin-prohibited
\t}
";

    // Through this computer: what a container or virtual machine starts, and
    // the ports a container program publishes (it rewrites their address).
    // Bridges are how all of them connect their guests. A computer's own
    // network can be on a bridge too, so only the bridges with the names of
    // the container programs may go out, and between two bridges only what
    // the container program rewrote passes.
    let mut wrapped = String::new();
    for block in WRAPPED {
        wrapped += &format!("\t\tip6 daddr {block} reject with icmpv6 addr-unreachable\n");
    }
    let mut guests = String::new();
    for name in GUEST_BRIDGES {
        guests += &format!("\t\tmeta iifkind \"bridge\" iifname \"{name}*\" accept\n");
    }
    text += &format!(
        "\tchain forward {{
\t\ttype filter hook forward priority filter + 10; policy drop;
\t\tct state established,related accept
\t\tct state invalid drop
{wrapped}\t\tct status dnat accept
{guests}\t\tmeta l4proto tcp reject with tcp reset
\t\treject with icmpx admin-prohibited
\t}}
\tchain between_bridges {{
\t\ttype filter hook postrouting priority srcnat + 10; policy accept;
\t\tmeta iifkind \"bridge\" meta oifkind \"bridge\" ct state new ct status & (snat | dnat) == 0 drop
\t}}
\tchain output {{
\t\ttype filter hook output priority filter + 10; policy accept;
\t\toifname \"lo\" accept
{wrapped}\t}}
}}
"
    );
    text
}

/// One lookup for all single ports with the same word in `from`, so that a
/// thousand openings cost the kernel no more than one; a rule more for each
/// range; and the same for each list of addresses.
fn rules_of(openings: &[Opening]) -> Vec<String> {
    let mut rules = Vec::new();
    for proto in [Proto::Tcp, Proto::Udp] {
        for from in [From::Anywhere, From::Private, From::Multicast] {
            let ports: Vec<Port> = openings
                .iter()
                .filter(|o| o.port.proto == proto && o.from == from)
                .map(|o| o.port)
                .collect();
            if ports.is_empty() {
                continue;
            }
            let ports = any_of(&format!("{proto} dport"), &merged(&ports));
            let senders = from.senders();
            let whom = match from {
                From::Private => [
                    any_of("ip saddr", &senders.v4()),
                    any_of("ip6 saddr", &senders.v6()),
                ]
                .concat(),
                From::Multicast => vec![
                    "ip daddr 224.0.0.0/4".to_owned(),
                    "ip6 daddr ff00::/8".to_owned(),
                ],
                _ => vec![String::new()],
            };
            accept(&mut rules, &whom, &ports);
        }
    }
    for opening in openings
        .iter()
        .filter(|o| matches!(o.from, From::Addresses(_)))
    {
        let senders = opening.from.senders();
        let port = &opening.port;
        let ports = any_of(&format!("{} dport", port.proto), &merged(&[*port]));
        let whom = [
            any_of("ip saddr", &senders.v4()),
            any_of("ip6 saddr", &senders.v6()),
        ]
        .concat();
        accept(&mut rules, &whom, &ports);
    }
    rules
}

fn accept(rules: &mut Vec<String>, whom: &[String], ports: &[String]) {
    for who in whom {
        for port in ports {
            rules.push(format!("{who} {port} accept").trim_start().to_owned());
        }
    }
}
