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
const WRAPPED: &str = "::/96, ::ffff:0:0/96, 2002::/24, 2002:a00::/24, 2002:7f00::/24, 2002:a9fe::/32, 2002:ac10::/28, 2002:c0a8::/32, 2002:e000::/19";

/// The input for `nft -f`. `refused` is what the rules in force remember, so
/// that a change does not make the computer forget it.
pub fn render(openings: &[Opening], refused: &[Refused]) -> String {
    let private = From::Private.senders();
    let mut text = format!(
        "destroy table inet {TABLE}
table inet {TABLE} {{
\tflags persist
\tset private4 {{ type ipv4_addr; flags interval; elements = {{ {} }}; }}
\tset private6 {{ type ipv6_addr; flags interval; elements = {{ {} }}; }}
\tset wrapped {{ type ipv6_addr; flags interval; elements = {{ {WRAPPED} }}; }}
",
        private.v4().join(", "),
        private.v6().join(", "),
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

    let guests: Vec<String> = GUEST_BRIDGES
        .iter()
        .map(|name| format!("\"{name}*\""))
        .collect();
    text += &format!(
        "\tchain input {{
\t\ttype filter hook input priority filter + 10; policy drop;
\t\tiifname \"lo\" accept
\t\tct state established,related accept
\t\tct state invalid drop
\t\tip6 saddr @wrapped ip6 saddr != :: drop
\t\tmeta l4proto {{ icmp, ipv6-icmp }} accept
\t\tip6 daddr fe80::/10 udp dport 546 accept
\t\tmeta iifkind \"bridge\" iifname {{ {} }} udp dport {{ 53, 67 }} accept
\t\tmeta iifkind \"bridge\" iifname {{ {} }} tcp dport 53 accept
",
        guests.join(", "),
        guests.join(", "),
    );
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
    // network can be on a bridge too, so between two bridges only what the
    // container program rewrote passes.
    text += "\tchain forward {
\t\ttype filter hook forward priority filter + 10; policy drop;
\t\tct state established,related accept
\t\tct state invalid drop
\t\tip6 daddr @wrapped reject with icmpv6 addr-unreachable
\t\tct status dnat accept
\t\tmeta iifkind \"bridge\" accept
\t\tmeta l4proto tcp reject with tcp reset
\t\treject with icmpx admin-prohibited
\t}
\tchain between_bridges {
\t\ttype filter hook postrouting priority srcnat + 10; policy accept;
\t\tmeta iifkind \"bridge\" meta oifkind \"bridge\" ct state new ct status & (snat | dnat) == 0 drop
\t}
\tchain output {
\t\ttype filter hook output priority filter + 10; policy accept;
\t\toifname \"lo\" accept
\t\tip6 daddr @wrapped reject with icmpv6 addr-unreachable
\t}
}
";
    text
}

/// One rule for all ports with the same word in `from`, so that a thousand
/// openings cost the kernel no more than one; and one for each list of
/// addresses.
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
            let ports = format!("{proto} dport {{ {} }} accept", merged(&ports).join(", "));
            match from {
                From::Private => rules.extend([
                    format!("ip saddr @private4 {ports}"),
                    format!("ip6 saddr @private6 {ports}"),
                ]),
                From::Multicast => rules.extend([
                    format!("ip daddr 224.0.0.0/4 {ports}"),
                    format!("ip6 daddr ff00::/8 {ports}"),
                ]),
                _ => rules.push(ports),
            }
        }
    }
    for opening in openings
        .iter()
        .filter(|o| matches!(o.from, From::Addresses(_)))
    {
        let senders = opening.from.senders();
        let port = &opening.port;
        for (family, ranges) in [("ip", senders.v4()), ("ip6", senders.v6())] {
            if !ranges.is_empty() {
                rules.push(format!(
                    "{family} saddr {{ {} }} {} dport {{ {} }} accept",
                    ranges.join(", "),
                    port.proto,
                    merged(&[*port]).join(", ")
                ));
            }
        }
    }
    rules
}
