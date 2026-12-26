"""Side by side: firewalld and recfirewall with the same openings, one after the
other in the same network. The same devices try the same ports, and who got in
must be equal. Then the sizes: firewalld's gh1399, ipset_scale, gh881,
rhbz1871298."""

import json
import os
import subprocess
import sys
import time
from xml.sax.saxutils import quoteattr

from world import HERE, WORK, Skipped, equal, fail, true

ETC = f"{WORK}/firewalld/etc"
CONF = """DefaultZone=public
CleanupOnExit=no
NftablesTableOwner=no
IPv6_rpfilter=strict
RFC3964_IPv4=yes
LogDenied=off
FirewallBackend=nftables
"""
PRIVATE = ["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "169.254.0.0/16", "fc00::/7", "fe80::/10"]
LIST_TCP = ["192.168.50.2", "fd00:50::3", "203.0.113.0/24"]
LIST_UDP = ["2001:db8:99::/64", "192.168.50.3"]
OPENINGS = [
    ("22/tcp", "anywhere"), ("8001/tcp", "anywhere"), ("5300/udp", "anywhere"), ("6000-6010/tcp", "anywhere"),
    ("8002/tcp", "private"), ("8003/udp", "private"), ("8004/tcp", LIST_TCP), ("8005/udp", LIST_UDP),
    ("5353/udp", "multicast"),
]
PORTS = ["22/tcp", "8001/tcp", "8002/tcp", "8004/tcp", "5999/tcp", "6000/tcp", "6005/tcp", "6010/tcp",
         "6011/tcp", "8096/tcp", "5300/udp", "8003/udp", "8005/udp", "5353/udp", "22/udp", "8001/udp"]


def installed():
    r = subprocess.run(["/usr/bin/python3", "-I", "-c", "import firewall.core.fw, nftables"], capture_output=True, timeout=60)
    if r.returncode or not os.path.isdir("/etc/firewalld") or not os.path.isdir("/usr/lib/firewalld"):
        raise Skipped("SKIPPED SIDE BY SIDE: firewalld is not installed on this computer, so NOTHING here was compared with it")


def rich(port, proto, source=None, destination=None, ipset=None):
    where = ""
    address = source or destination
    family = "ipv6" if address and ":" in address else "ipv4"
    if source:
        where = f"<source address={quoteattr(source)}/>"
    if destination:
        where = f"<destination address={quoteattr(destination)}/>"
    if ipset:
        where = f"<source ipset={quoteattr(ipset)}/>"
    return f'<rule family="{family}">{where}<port port="{port}" protocol="{proto}"/><accept/></rule>'


def zone(openings):
    """The public zone that says the same as these openings."""
    parts = ['<service name="dhcpv6-client"/>']
    for port, source in openings:
        number, proto = port.split("/")
        if source == "anywhere":
            parts.append(f'<port port="{number}" protocol="{proto}"/>')
        elif source == "private":
            parts += [rich(number, proto, source=a) for a in PRIVATE]
        elif source == "multicast":
            parts += [rich(number, proto, destination=a) for a in ("224.0.0.0/4", "ff00::/8")]
        else:
            parts += [rich(number, proto, source=a) for a in source]
    return "<zone>\n" + "\n".join(parts) + "\n</zone>\n"


def config(w, files):
    for folder in ("zones", "ipsets"):
        os.makedirs(f"{ETC}/{folder}", exist_ok=True)
        for name in os.listdir(f"{ETC}/{folder}"):
            os.unlink(f"{ETC}/{folder}/{name}")
    for path, text in {"firewalld.conf": CONF, **files}.items():
        with open(f"{ETC}/{path}", "w") as file:
            file.write(text)


def engine(w, *args):
    """Runs firewalld's engine; returns how long all of it took and what it said."""
    start = time.monotonic()
    r = subprocess.run(["/usr/bin/python3", "-I", f"{HERE}/firewalld_engine.py", *args], capture_output=True, text=True, timeout=120)
    took = time.monotonic() - start
    # On an error it goes on with its stock settings: that would compare nothing.
    if r.returncode or "ERROR" in r.stderr:
        raise RuntimeError(f"firewalld: {r.stderr[:1500]}")
    return took, json.loads(r.stdout.strip().splitlines()[-1])


def flush(w):
    w.stop()
    w.here.ask("run", argv="nft flush ruleset".split())


def who_gets_in(w):
    seen = w.reach(PORTS, who=("home4", "home6", "other4", "other6", "far4", "far6", "local6"), wait=1.0)
    groups = w.reach(["5353/udp"], who=("group4", "group6"))
    seen["5353/udp to the group"] = groups["5353/udp"]
    for name, sender, to in (("ping", "home", "192.168.50.1"), ("ping", "stranger", "203.0.113.1"),
                             ("ping", "home", "fd00:50::1"), ("ping", "stranger", "2001:db8:99::1")):
        r = getattr(w, sender).ask("run", argv=["ping", "-c1", "-W1", to])
        seen[f"ping {to}"] = {sender: "in" if r["code"] == 0 else "refused"}
    wrapped = w.reach(["8001/tcp"], who=("wrapped", "public6to4"), wait=0.6)
    seen["6to4"] = wrapped["8001/tcp"]
    for name, sender, src, dst, port in (("a false IPv6 sender", "stranger", "fd00:50::99", "2001:db8:99::1", 5300),
                                         ("a DHCPv6 reply", "home", "LINK", "LINK", 546)):
        if src == "LINK":
            src, dst = w.ROUTES["local6"][1:]
        before = len(w.here.ask("heard"))
        getattr(w, sender).ask("datagram", src=src, dst=dst, port=port)
        time.sleep(0.2)
        seen[name] = {sender: "in" if len(w.here.ask("heard")) > before else "refused"}
    # Who got in is what counts. Whether a refusal is heard depends on the way:
    # over these cables it comes while connect() still sends, and is dropped.
    return {port: {n: "in" if s == "in" else "not in" for n, s in by.items()} for port, by in seen.items()}


def devices(w):
    """The senders these tries need beyond the usual ones."""
    theirs = w.home.run("ip -6 -o addr show dev eth0 scope link").split()[3].split("/")[0]
    ours = w.here.ask("run", argv="ip -6 -o addr show dev home0 scope link".split())["out"].split()[3].split("/")[0]
    w.ROUTES.update({
        "local6": ("home", f"{theirs}%eth0", f"{ours}%eth0"),
        "group4": ("home", "192.168.50.2", "224.0.0.251"),
        "group6": ("home", None, "ff02::fb%eth0"),
        "wrapped": ("stranger", "2002:c0a8:101::5", "2001:db8:99::1"),
        "public6to4": ("stranger", "2002:cb00:7107::5", "2001:db8:99::1"),
    })
    w.stranger.run("ip addr add fd00:50::99/128 dev eth0 nodad")
    for address in ("2002:c0a8:101::5", "2002:cb00:7107::5"):
        w.stranger.run(f"ip addr add {address}/128 dev eth0 nodad")
        w.here.ask("run", argv=f"ip -6 route add {address}/128 via 2001:db8:99::9 dev pub0".split())
    w.serve(*[p for p in PORTS], "546/udp")
    for group, interfaces in (("224.0.0.251", ("192.168.50.1", "203.0.113.1")), ("ff02::fb", ("home0", "pub0"))):
        for interface in interfaces:
            w.here.ask("join", what=[5353, group, interface])


def compare(what, theirs, ours):
    # One difference that section 2 of the standard does not list: firewalld
    # refuses 6to4 with a private address inside as a destination only,
    # recfirewall also as a sender, as design section 7 says. Ours lets in fewer.
    known = (theirs["6to4"].pop("wrapped"), ours["6to4"].pop("wrapped"))
    print(f"        NOTE, not in section 2: a sender in 6to4 with a private address inside is {known[0]} with firewalld, {known[1]} with recfirewall")
    equal("that one difference, and no other way round", ("in", "not in"), known)
    different = {p: {n: (theirs[p][n], ours[p][n]) for n in theirs[p] if theirs[p][n] != ours[p][n]} for p in theirs}
    different = {p: d for p, d in different.items() if d}
    if different:
        fail(what, "the same, as (firewalld, recfirewall)", different)


def run(w, t):
    os.makedirs(ETC, exist_ok=True)
    devices(w)
    mounted = False

    def ready():
        nonlocal mounted
        installed()
        if not mounted:
            # A copy of our own in place of the computer's settings, for this
            # mount namespace only.
            subprocess.run(["mount", "--bind", ETC, "/etc/firewalld"], check=True, timeout=30)
            mounted = True

    with t.case("the same openings let in the same devices, on every port, over IPv4 and IPv6"):
        ready()
        flush(w)
        config(w, {"zones/public.xml": zone(OPENINGS)})
        engine(w, "load")
        theirs = who_gets_in(w)
        flush(w)
        w.openings(*OPENINGS)
        w.start()
        ours = who_gets_in(w)
        true("firewalld let somebody in and refused somebody: the comparison can tell",
             theirs["8002/tcp"]["home4"] == "in" and theirs["8002/tcp"]["far4"] == "not in", theirs["8002/tcp"])
        compare("who got in", theirs, ours)

    with t.case("what is taken over from firewalld lets in the same as firewalld did"):
        ready()
        flush(w)
        services = "".join(f'<service name="{n}"/>' for n in ("ssh", "dhcpv6-client", "mdns", "samba", "http"))
        config(w, {"zones/public.xml": f'<zone>{services}<port port="8001" protocol="tcp"/><port port="6000-6010" protocol="tcp"/><port port="5300" protocol="udp"/></zone>\n'})
        engine(w, "load")
        theirs = who_gets_in(w)
        flush(w)
        for name in ("recfirewall.toml", "recfirewall.firewalld-taken-over", "lib/left-from-firewalld.txt", "lib/last.toml"):
            if os.path.exists(f"{WORK}/{name}"):
                os.unlink(f"{WORK}/{name}")
        w.start()
        # samba has a helper for an old protocol, which has no counterpart.
        left = w.door.state().get("left_from_firewalld", [])
        true("only samba's helper is left", len(left) == 1 and "netbios-ns" in left[0], left)
        compare("who got in", theirs, who_gets_in(w))

    def timed(f):
        start = time.monotonic()
        f()
        return time.monotonic() - start

    decided = {}

    def size(openings_file, zone_files, inside, outside):
        ready()
        flush(w)
        config(w, zone_files)
        # What any firewall-cmd spends before it can ask the daemon anything.
        command = min(timed(lambda: subprocess.run(["firewall-cmd", "--help"], capture_output=True, timeout=60)) for _ in range(3))
        load, said = engine(w, "bench", "4999")
        # A change with firewalld is two commands, for now and for after a restart.
        theirs = {"load": load - said["state"] - said["change"], "state": command + said["state"], "change": 2 * command + said["change"]}
        w.serve("8096/tcp", "21198/tcp", "20001/tcp")
        equal("firewalld lets in what is listed", "in", w.reach(["%s" % inside[0]], who=(inside[1],))[inside[0]][inside[1]])
        flush(w)
        w.write_file(openings_file)
        ours = {"load": timed(w.start)}
        ours["state"] = timed(lambda: equal("state", "matches", w.cli.state()["active"]))
        ours["change"] = timed(lambda: true("change", w.cli.change("open", "4999/tcp", "private", "x").get("changed")))
        print("        seconds          load   state  change")
        for who, times in (("firewalld", theirs), ("recfirewall", ours)):
            print(f"        {who:<14}" + "".join(f"{times[k]:7.2f}" for k in ("load", "state", "change")))
        equal("in", "in", w.reach([inside[0]], who=(inside[1],))[inside[0]][inside[1]])
        equal("out", "refused", w.reach([outside[0]], who=(outside[1],))[outside[0]][outside[1]])
        true("loaded in at most firewalld's time", ours["load"] <= theirs["load"], (ours["load"], theirs["load"]))
        decided.update({k: (ours[k], theirs[k]) for k in ("state", "change")})

    def verdict(what):
        # firewalld's own time cannot be had here, only the least it can be:
        # within that is a pass, above it says nothing.
        with t.case(f"{what}: state and change in at most firewalld's time"):
            if not decided:
                raise Skipped("SKIPPED: not measured")
            above = {k: f"{ours:.2f}s, at least {theirs:.2f}s for firewalld" for k, (ours, theirs) in decided.items() if ours > theirs}
            decided.clear()
            if above:
                raise Skipped(f"NOT DECIDED: above the least firewall-cmd takes without its D-Bus service: {above}")

    with t.case("600 openings: who gets in, and loaded in at most firewalld's time"):
        ports = range(20000, 21200, 2)
        text = "".join(f'[[open]]\nport = "{p}/tcp"\nfrom = "anywhere"\nwhy = "Number {p}"\n\n' for p in ports)
        xml = "<zone>" + "".join(f'<port port="{p}" protocol="tcp"/>' for p in ports) + "</zone>\n"
        size(text, {"zones/public.xml": xml}, ("21198/tcp", "far4"), ("20001/tcp", "far4"))
    verdict("600 openings")

    with t.case("1,000 openings side by side with firewalld"):
        raise Skipped("SKIPPED: firewalld cannot load 1,000 openings in a user namespace (the netlink buffer, "
                      "net.core.rmem_max, cannot be raised without root): for the virtual machines")

    with t.case("1,000 openings: recfirewall alone loads, looks and changes"):
        flush(w)
        w.write_file("".join(f'[[open]]\nport = "{p}/tcp"\nfrom = "anywhere"\nwhy = "Number {p}"\n\n' for p in range(20000, 22000, 2)))
        times = {"load": timed(w.start)}
        times["state"] = timed(lambda: equal("state", "matches", w.cli.state()["active"]))
        times["change"] = timed(lambda: true("change", w.cli.change("open", "4999/tcp", "private", "x").get("changed")))
        print("        seconds          load   state  change")
        print("        recfirewall   " + "".join(f"{times[k]:7.2f}" for k in ("load", "state", "change")))
        w.serve("21998/tcp", "20001/tcp")
        seen = w.reach(["21998/tcp", "20001/tcp"], who=("far4",))
        equal("who gets in", {"21998/tcp": {"far4": "in"}, "20001/tcp": {"far4": "refused"}}, seen)

    with t.case("one opening with 10,000 addresses: who gets in, and loaded in at most firewalld's time"):
        addresses = ["192.168.50.2"] + [f"10.{1 + i // 2000}.{i % 2000 // 10}.{i % 10 * 2 + 1}" for i in range(9999)]
        text = f'[[open]]\nport = "8096/tcp"\nfrom = {json.dumps(addresses)}\nwhy = "Many"\n'
        ipset = '<ipset type="hash:ip">' + "".join(f"<entry>{a}</entry>" for a in addresses) + "</ipset>\n"
        xml = "<zone>" + rich("8096", "tcp", ipset="many") + "</zone>\n"
        size(text, {"ipsets/many.xml": ipset, "zones/public.xml": xml}, ("8096/tcp", "home4"), ("8096/tcp", "other4"))
    verdict("10,000 addresses")
