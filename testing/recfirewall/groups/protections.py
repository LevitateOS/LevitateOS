"""The fixed protections and the traffic through the computer (design section 7
and 8). firewalld: features/rpfilter (strict), features/rfc3964_ipv4."""

from world import FAR, equal, true

FIXED = ("8096/tcp", "5300/udp")


def heard(w, port, sender):
    return any(p == port and s == sender for _, p, s in w.here.ask("heard"))


def datagram(w, device, src, dst, port, **more):
    answer = getattr(w, device).ask("datagram", src=src, dst=dst, port=port, **more)
    true("sent", answer is True, answer)
    import time
    time.sleep(0.1)


def run(w, t):
    w.openings(("8096/tcp", "anywhere"), ("5300/udp", "anywhere"))
    w.serve(*FIXED, "546/udp", "547/udp", "53/udp", "53/tcp")
    w.start()

    with t.case("an IPv6 packet from a sender that is not where it says is dropped"):
        w.stranger.run("ip addr add fd00:50::99/128 dev eth0 nodad")
        datagram(w, "stranger", "fd00:50::99", "2001:db8:99::1", 5300)
        true("the false sender of the home network is not heard", not heard(w, 5300, "fd00:50::99"))
        datagram(w, "stranger", "2001:db8:99::9", "2001:db8:99::1", 5300)
        true("the true sender is", heard(w, 5300, "2001:db8:99::9"))
        # Without the rules the same packet arrives: the test can tell.
        w.stop()
        w.here.ask("run", argv="nft flush ruleset".split())
        datagram(w, "stranger", "fd00:50::99", "2001:db8:99::1", 5300)
        true("control: without rules it arrives", heard(w, 5300, "fd00:50::99"))
        w.start()

    with t.case("6to4 with a private address inside is refused, others are not"):
        for address in ("2002:c0a8:101::5", "2002:a00:1::5", "2002:cb00:7107::5"):
            w.stranger.run(f"ip addr add {address}/128 dev eth0 nodad")
            w.here.ask("run", argv=f"ip -6 route add {address}/128 via 2001:db8:99::9 dev pub0".split())
        names = {"wrapped192": "2002:c0a8:101::5", "wrapped10": "2002:a00:1::5", "public6to4": "2002:cb00:7107::5"}
        for name, address in names.items():
            w.ROUTES[name] = ("stranger", address, "2001:db8:99::1")
        seen = w.reach(list(FIXED), who=tuple(names), wait=0.6)
        for port in FIXED:
            equal(f"{port}", {"wrapped192": False, "wrapped10": False, "public6to4": True},
                  {n: s == "in" for n, s in seen[port].items()})

    # "Told", not "at once": the kernel drops an ICMP error that comes while
    # connect() still sends, so a TCP program hears it at the first retry.
    with t.case("nothing is sent to 6to4 with a private address, and the program is told"):
        w.stranger.ask("serve", what={"proto": "tcp", "port": 80})
        seen = w.here.ask("connect", probes=[("tcp", None, "2002:a00:1::5", 80, 3), ("tcp", None, "2002:cb00:7107::5", 80, 3)])
        equal("to a wrapped private and a wrapped public address", ["refused", "in"], seen)

    with t.case("ICMP comes in: ping over IPv4 and IPv6 from both sides"):
        for device, address in (("home", "192.168.50.1"), ("home", "fd00:50::1"),
                                ("stranger", "203.0.113.1"), ("stranger", "2001:db8:99::1")):
            r = getattr(w, device).ask("run", argv=["ping", "-c1", "-W1", address])
            true(f"ping {address} from {device}", r["code"] == 0, r)

    with t.case("a DHCPv6 reply to the link-local address comes in, to another address not"):
        theirs = w.home.run("ip -6 -o addr show dev eth0 scope link").split()[3].split("/")[0]
        ours = w.here.ask("run", argv="ip -6 -o addr show dev home0 scope link".split())["out"].split()[3].split("/")[0]
        datagram(w, "home", f"{theirs}%eth0", f"{ours}%eth0", 546, sport=547)
        true("to the link-local address", any(p == 546 and s.startswith("fe80") for _, p, s in w.here.ask("heard")))
        datagram(w, "home", "fd00:50::2", "fd00:50::1", 546)
        true("to a global address", not heard(w, 546, "fd00:50::2"))

    with t.case("a refusal is an answer: tcp is reset, udp is told so"):
        seen = w.reach(["9999/tcp", "9999/udp"], who=("far4", "far6"), wait=2)
        equal("at once", {p: {"far4": "refused", "far6": "refused"} for p in ("9999/tcp", "9999/udp")}, seen)

    # ------------------------------------------- through this computer

    for name in ("ipv4/ip_forward", "ipv6/conf/all/forwarding"):
        with open(f"/proc/sys/net/{name}", "w") as file:
            file.write("1")
    # A bridge of a container program or a virtual machine, and `br0`, on which
    # this computer's own network is.
    bridges = {
        "virbr0": ("guest", 88), "podman0": ("pod", 89), "br-3f2a": ("docker", 90),
        "br0": ("neighbour", 77),
    }
    for bridge, (name, n) in bridges.items():
        w.here.ask("run", argv=f"ip link add {bridge} type bridge".split())
        for address in (f"10.{n}.0.1/24", f"fd00:{n}::1/64"):
            nodad = ["nodad"] if ":" in address else []
            w.here.ask("run", argv=["ip", "addr", "add", address, "dev", bridge, *nodad])
        w.here.ask("run", argv=f"ip link set {bridge} up".split())
        setattr(w, name, w.device(name, bridge, [f"10.{n}.0.1/24", f"fd00:{n}::1/64"],
                                  [f"10.{n}.0.2/24", f"fd00:{n}::2/64"], bridge=bridge))
    for device in ("stranger", "home"):
        getattr(w, device).ask("serve", what={"proto": "tcp", "port": 80})
        getattr(w, device).ask("serve", what={"proto": "udp", "port": 80})

    def through(device, targets):
        probes = [(proto, None, address, 80, 0.6) for address in targets for proto in ("tcp", "udp")]
        return getattr(w, device).ask("connect", probes=probes)

    beyond = (FAR, "2001:db8:99::9", "192.168.50.2", "fd00:50::2")

    for name in ("guest", "pod", "docker"):
        with t.case(f"a {name} on its bridge gets out, to the internet and to the home network"):
            equal("to all", ["in"] * 8, through(name, beyond))

    with t.case("a stranger on br0 does not get through this computer to another network"):
        seen = through("neighbour", beyond)
        true("nothing gets through", "in" not in seen, seen)
        w.stop()
        w.here.ask("run", argv="nft flush ruleset".split())
        try:
            equal("control: without rules it does", ["in"] * 8, through("neighbour", beyond))
        finally:
            w.start()

    with t.case("from one bridge to another only what was rewritten passes"):
        w.pod.ask("serve", what={"proto": "tcp", "port": 80})
        w.neighbour.ask("serve", what={"proto": "tcp", "port": 80})
        for device, address in (("guest", "10.89.0.2"), ("guest", "10.77.0.2"),
                                ("neighbour", "10.89.0.2"), ("stranger", "10.89.0.2"),
                                ("stranger", "fd00:89::2"), ("home", "10.89.0.2")):
            seen = getattr(w, device).ask("connect", probes=[("tcp", None, address, 80, 0.6)])
            true(f"{device} does not reach {address}", seen[0] != "in", seen)

    with t.case("a port a container program publishes is open, the container's own address is not"):
        rules = """table ip netavark {
  chain NETAVARK-DN { type nat hook prerouting priority dstnat; tcp dport 8080 dnat to 10.89.0.2:80; }
}
"""
        r = w.here.ask("run", argv=["nft", "-f", "-"], input=rules)
        true("the other program's table", r["code"] == 0, r)
        for device, address in (("stranger", "203.0.113.1"), ("home", "192.168.50.1"), ("neighbour", "10.77.0.1")):
            seen = getattr(w, device).ask("connect", probes=[("tcp", None, address, 8080, 0.6)])
            equal(f"{device} reaches the published port", ["in"], seen)
        seen = w.stranger.ask("connect", probes=[("tcp", None, "10.89.0.2", 80, 0.6)])
        true("not past it", seen[0] != "in", seen)
        state = w.door.state()
        equal("state names it", [("Podman", ["8080/tcp"])],
              [(o["program"], o["ports"]) for o in state["other_rules"]])
        w.here.ask("run", argv="nft delete table ip netavark".split())

    with t.case("guests reach DNS of this computer, the network on br0 does not"):
        for device, n, expected in (("guest", 88, "in"), ("pod", 89, "in"), ("docker", 90, "in"), ("neighbour", 77, "refused")):
            seen = getattr(w, device).ask("connect", probes=[("udp", None, f"10.{n}.0.1", 53), ("tcp", None, f"10.{n}.0.1", 53)])
            equal(f"{device}: udp and tcp 53", [expected] * 2, ["refused" if s == "silent" else s for s in seen])
        seen = w.guest.ask("connect", probes=[("tcp", None, "10.88.0.1", 5432)])
        equal("but nothing else", ["refused"], seen)
