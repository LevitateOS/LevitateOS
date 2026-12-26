"""What firewalld let in, against what is let in after its settings were taken
over, for many made-up settings. Its own engine loads them, the same devices
try the same ports, then recfirewall takes the same files over and they try
again. Two things have to hold for every one of them:

- nothing is open that firewalld refused, apart from SSH where a rule cannot be
  said in recfirewall's file, and then `state` says that;
- whoever could sign in over SSH still can.

What is lost has to be in the list `state` shows. firewalld's own files under
/usr are hidden from recfirewall, as they are gone after the update."""

import os
import random
import shutil
import subprocess

from world import WORK, equal, fail, true

from groups.side_by_side import CONF, ETC, engine, flush, installed

PORTS = ["22/tcp", "80/tcp", "81/tcp", "443/tcp", "2222/tcp", "8096/tcp", "8097/tcp", "8100/tcp", "137/udp", "5300/udp"]
WHO = ("home4", "home6", "other4", "other6", "far4", "far6")


def rule(inside, family="ipv4", priority=None):
    more = f' priority="{priority}"' if priority is not None else ""
    more += f' family="{family}"' if family else ""
    return f"<rule{more}>{inside}</rule>"


def source(address):
    return f'<source address="{address}"/>'


def port(number, proto="tcp"):
    return f'<port port="{number}" protocol="{proto}"/>'


def zone(inside, target=None, **more):
    said = f' target="{target}"' if target else ""
    said += "".join(f' {k.replace("_", "-")}="{v}"' for k, v in more.items())
    return f"<zone{said}>{inside}</zone>\n"


SSH = '<service name="ssh"/>'
HOME_NET = source("192.168.50.0/24")
PUBLIC = "zones/public.xml"

#: name: (files, whether the same is let in exactly). `DEFAULT` is the zone.
SETUPS = {
    "SSH only by a rich rule for one address": ({PUBLIC: zone(rule(source("192.168.50.2") + SSH + "<accept/>") + port(80))}, True),
    "SSH only by a rich rule for a network, with a port": ({PUBLIC: zone(rule(HOME_NET + port(22) + "<accept/>"))}, True),
    "SSH only by rich rules for both families": ({PUBLIC: zone(rule(HOME_NET + SSH + "<accept/>") + rule(source("fd00:50::/64") + SSH + "<accept/>", "ipv6"))}, True),
    "a rich rule for one family without an address": ({PUBLIC: zone(SSH + rule(port(80) + "<accept/>") + rule(port(81) + "<accept/>", "ipv6"))}, True),
    "a rich rule that takes an address out of an opening": ({PUBLIC: zone(SSH + port(80) + rule(source("192.168.50.3") + port(80) + "<reject/>"))}, True),
    "a rich rule that takes an address out of SSH": ({PUBLIC: zone(SSH + rule(source("203.0.113.0/24") + SSH + "<drop/>"))}, True),
    "a rich rule that takes everything from an address": ({PUBLIC: zone(SSH + port(80) + port(5300, "udp") + rule(source("203.0.113.9") + "<drop/>"))}, True),
    "a refusal comes before what lets in, whatever the order": ({PUBLIC: zone(rule(HOME_NET + port(80) + "<accept/>") + rule(source("192.168.50.2") + port(80) + "<reject/>"))}, True),
    "priorities: let in first, refused later": ({PUBLIC: zone(SSH + rule(source("192.168.50.2") + port(80) + "<accept/>", priority=-10) + rule(HOME_NET + port(80) + "<reject/>", priority=-5) + port(80))}, True),
    "priorities: refused last does not take away": ({PUBLIC: zone(SSH + port(80) + rule(HOME_NET + port(80) + "<reject/>", priority=5) + rule(port(81) + "<accept/>", priority=7) + rule(HOME_NET + port(81) + "<drop/>", priority=6))}, True),
    "priorities: refused first closes SSH": ({PUBLIC: zone(SSH + port(80) + rule(SSH + "<reject/>", None, priority=-1))}, True),
    "everyone but one address": ({PUBLIC: zone(SSH + rule('<source address="192.168.50.2" invert="true"/>' + port(80) + "<accept/>"))}, True),
    "a rule without a port lets everything in": ({PUBLIC: zone(rule(source("192.168.50.2") + "<accept/>"))}, True),
    "a whole protocol": ({PUBLIC: zone('<protocol value="tcp"/>' + rule(source("192.168.50.3") + '<protocol value="udp"/><accept/>'))}, True),
    "an address set": ({PUBLIC: zone(rule('<source ipset="mine"/>' + SSH + "<accept/>") + rule('<source ipset="mine"/>' + port(80) + "<accept/>")),
                        "ipsets/mine.xml": '<ipset type="hash:net"><entry>192.168.50.2</entry><entry>203.0.113.0/24</entry></ipset>\n'}, True),
    "an address with a netmask": ({PUBLIC: zone(rule(source("192.168.50.0/255.255.255.0") + SSH + "<accept/>"))}, True),
    "a log changes nothing about who gets in": ({PUBLIC: zone(rule(HOME_NET + SSH + '<log prefix="x"><limit value="1/m"/></log><accept/>'))}, True),

    "a zone for addresses, which lets SSH in": ({PUBLIC: zone(port(80)), "zones/work.xml": zone(source("192.168.50.0/24") + SSH + port(8096))}, True),
    "a zone for addresses, which refuses": ({PUBLIC: zone(SSH + port(80)), "zones/drop.xml": zone(source("192.168.50.3") + source("2001:db8:99::/64"), "DROP")}, True),
    "a trusted zone for addresses": ({PUBLIC: zone(port(80)), "zones/trusted.xml": zone(source("192.168.50.2") + source("fd00:50::2"), "ACCEPT")}, True),
    "zones for addresses that overlap, by name": ({PUBLIC: zone(""), "zones/aa.xml": zone(source("192.168.50.0/24") + SSH), "zones/bb.xml": zone(source("192.168.50.2") + port(80))}, True),
    "zones for addresses that overlap, by priority": ({PUBLIC: zone(""), "zones/aa.xml": zone(source("192.168.50.0/24") + SSH, ingress_priority=5), "zones/bb.xml": zone(source("192.168.50.2") + port(80), ingress_priority=-5)}, True),
    "a zone for an address set": ({PUBLIC: zone(port(81)), "zones/work.xml": zone('<source ipset="mine"/>' + SSH), "ipsets/mine.xml": '<ipset type="hash:ip"><entry>203.0.113.9</entry></ipset>\n'}, True),
    "a trusted zone with a refusal": ({PUBLIC: zone(SSH), "zones/trusted.xml": zone(source("192.168.50.0/24") + rule(source("192.168.50.3") + port(80) + "<reject/>"), "ACCEPT")}, True),

    "SSH only in the zone of one interface": ({PUBLIC: zone(port(80)), "zones/home.xml": zone('<interface name="home0"/>' + SSH + port(80) + port(8096))}, False),
    "SSH only in the default zone": ({PUBLIC: zone(SSH + port(80)), "zones/dmz.xml": zone('<interface name="pub0"/>' + port(80) + port(81))}, False),
    "a trusted interface": ({PUBLIC: zone(port(80)), "zones/trusted.xml": zone('<interface name="home0"/>', "ACCEPT")}, False),
    "an interface that refuses everything": ({PUBLIC: zone(SSH + port(80)), "zones/block.xml": zone('<interface name="pub0"/>', "%%REJECT%%")}, False),
    "every interface in one zone that is not the default": ({"DEFAULT": "drop", "zones/home.xml": zone('<interface name="home0"/><interface name="pub0"/>' + SSH + port(8096))}, True),
    "every interface in one zone, by the start of its name": ({"DEFAULT": "drop", "zones/home.xml": zone('<interface name="home+"/><interface name="pub+"/>' + SSH + port(8096))}, True),
    "interfaces and addresses": ({PUBLIC: zone(""), "zones/home.xml": zone('<interface name="home0"/>' + port(80)), "zones/work.xml": zone(source("192.168.50.2") + SSH + port(81))}, False),

    "the target ACCEPT": ({PUBLIC: zone("", "ACCEPT")}, True),
    "the target ACCEPT with refusals": ({PUBLIC: zone(rule(source("192.168.50.2") + SSH + "<reject/>") + rule(port(80) + "<drop/>", None), "ACCEPT")}, True),
    "the target ACCEPT, everything refused last": ({PUBLIC: zone(SSH + port(80) + rule("<reject/>", None, priority=32767), "ACCEPT")}, True),
    "the target DROP": ({PUBLIC: zone(port(80), "DROP")}, True),
    "the target REJECT": ({PUBLIC: zone(SSH, "%%REJECT%%")}, True),
    "the zone trusted as it comes": ({"DEFAULT": "trusted"}, True),
    "the zone block as it comes": ({"DEFAULT": "block"}, True),
    "the zone dmz as it comes": ({"DEFAULT": "dmz"}, True),
    "a default zone that is not there": ({"DEFAULT": "gone", PUBLIC: zone(port(80))}, True),

    "a policy that lets in": ({PUBLIC: zone(port(80)), "policies/in.xml": f'<policy target="CONTINUE"><ingress-zone name="ANY"/><egress-zone name="HOST"/>{SSH}</policy>\n'}, True),
    "a policy that refuses first": ({PUBLIC: zone(SSH + port(80)), "policies/no.xml": '<policy target="CONTINUE" priority="-5"><ingress-zone name="public"/><egress-zone name="HOST"/>' + rule(HOME_NET + port(80) + "<reject/>") + "</policy>\n"}, True),
    "a policy that ends in a refusal": ({PUBLIC: zone(SSH + port(80)), "policies/no.xml": f'<policy target="REJECT" priority="-5"><ingress-zone name="public"/><egress-zone name="HOST"/>{port(81)}</policy>\n'}, True),
    "a policy after the zone": ({PUBLIC: zone(port(80)), "policies/late.xml": f'<policy target="ACCEPT" priority="5"><ingress-zone name="public"/><egress-zone name="HOST"/>{rule(port(81) + "<drop/>", None)}</policy>\n'}, True),
    "policies of the same priority": ({PUBLIC: zone(SSH), "policies/aa.xml": f'<policy target="CONTINUE" priority="-5"><ingress-zone name="ANY"/><egress-zone name="HOST"/>{port(80)}{rule(port(81) + "<drop/>", None)}</policy>\n',
                                      "policies/bb.xml": f'<policy target="CONTINUE" priority="-5"><ingress-zone name="ANY"/><egress-zone name="HOST"/>{port(81)}{rule(port(80) + "<drop/>", None)}</policy>\n'}, False),
    "priorities: the same one, in either order": ({PUBLIC: zone(rule(HOME_NET + SSH + "<drop/>", priority=-2) + rule(SSH + "<accept/>", None, priority=-2) + rule(port(80) + "<accept/>", priority=4) + rule(port("80-81") + "<reject/>", priority=4)
                                                           + rule(source("192.168.50.2") + port(81) + "<accept/>", priority=4) + rule(source("192.168.50.0/24") + "<drop/>", priority=4) + rule(port(443) + "<drop/>", priority=4) + rule('<service name="https"/><accept/>', priority=4), "ACCEPT")}, True),
    "a policy that is off": ({PUBLIC: zone(SSH), "policies/off.xml": f'<policy target="ACCEPT"><disable/><ingress-zone name="ANY"/><egress-zone name="HOST"/></policy>\n'}, True),

    "a service of one's own": ({PUBLIC: zone('<service name="mine"/>'), "services/mine.xml": f'<service>{port(80)}{port(5300, "udp")}<include service="ssh"/></service>\n'}, True),
    "SSH described anew": ({PUBLIC: zone(SSH + port(80)), "services/ssh.xml": f"<service>{port(2222)}</service>\n"}, True),
    "a service with a helper": ({PUBLIC: zone(SSH + '<service name="samba-client"/>')}, True),

    "SSH with a limit": ({PUBLIC: zone(port(80) + rule(SSH + '<accept><limit value="30/m"/></accept>', None))}, False),
    "another port with a limit": ({PUBLIC: zone(SSH + rule(port(80) + '<accept><limit value="30/m"/></accept>', None))}, False),
    "a refusal with a limit": ({PUBLIC: zone(SSH + port(80) + rule(port(80) + '<reject><limit value="1/h"/></reject>', None))}, False),
    "SSH for one address of this computer": ({PUBLIC: zone(port(80) + rule('<destination address="192.168.50.1"/>' + SSH + "<accept/>"))}, False),
    "a refusal for one address of this computer": ({PUBLIC: zone(SSH + port(80) + rule('<destination address="192.168.50.1"/>' + port(80) + "<reject/>"))}, False),
    "SSH behind another port": ({PUBLIC: zone(port(80) + '<forward-port port="2222" protocol="tcp" to-port="22"/>')}, False),
    "a port that is sent on to another": ({PUBLIC: zone(SSH + port(80) + '<forward-port port="80" protocol="tcp" to-port="81"/>')}, False),
    "a refusal by the sender's port": ({PUBLIC: zone(SSH + port(80) + rule('<source-port port="1-1023" protocol="tcp"/><reject/>', None))}, False),
    "a zone that cannot be read": ({PUBLIC: zone(port(80)), "zones/work.xml": "<zone><port"}, False),
    "a rule without its family": ({PUBLIC: zone(port(80) + rule(HOME_NET + port(81) + "<accept/>", None))}, False),
}


def write(files):
    for name in os.listdir(ETC):
        path = f"{ETC}/{name}"
        shutil.rmtree(path) if os.path.isdir(path) else os.unlink(path)
    files = dict(files)
    default = files.pop("DEFAULT", "public")
    files["firewalld.conf"] = CONF.replace("DefaultZone=public", f"DefaultZone={default}")
    for path, text in files.items():
        os.makedirs(os.path.dirname(f"{ETC}/{path}"), exist_ok=True)
        with open(f"{ETC}/{path}", "w") as file:
            file.write(text)


def forget():
    """As before the first start of recfirewall."""
    for path in ("lib/left-from-firewalld.txt", "lib/last.toml", "recfirewall.toml", "recfirewall.firewalld-taken-over"):
        if os.path.exists(f"{WORK}/{path}"):
            os.unlink(f"{WORK}/{path}")


def who_gets_in(w):
    tcp = w.reach([p for p in PORTS if p.endswith("tcp")], WHO)
    udp = w.reach([p for p in PORTS if p.endswith("udp")], WHO, wait=0.4)
    return {(p, n) for p, by in {**tcp, **udp}.items() for n, said in by.items() if said == "in"}


def compare(w, files, exact=False, broken=False):
    """Returns (more, lost), after the checks that hold for all settings."""
    write(files)
    flush(w)
    try:
        engine(w, "load")
    except RuntimeError:
        # It says that it goes on with its standard settings, or with another
        # zone, and does: that is what counts.
        if not broken:
            raise
    theirs = who_gets_in(w)
    flush(w)
    forget()
    w.start()
    ours = who_gets_in(w)
    state = w.door.state()
    left = state.get("left_from_firewalld", [])
    more, lost = ours - theirs, theirs - ours

    def wrong(what, seen):
        fail(what, "(firewalld let in, open now, listed)", (sorted(theirs), sorted(ours), left, w.read_file(), seen))

    if state["active"] != "matches":
        wrong("the rules in force are those of the file", state.get("reason"))
    if any(p != "22/tcp" for p, _ in more):
        wrong("nothing is open that firewalld refused", sorted(more))
    if more and not any("SSH on 22/tcp" in line for line in left):
        wrong("more SSH than before is said", sorted(more))
    if any(p == "22/tcp" for p, _ in lost):
        wrong("whoever could sign in over SSH still can", sorted(lost))
    if lost and not left:
        wrong("what is lost is listed", sorted(lost))
    if exact and (more or lost):
        wrong("exactly the same is let in", (sorted(more), sorted(lost)))
    return more, lost, theirs, left


def ready(w):
    """Our settings in place of the computer's, in this mount namespace only."""
    installed()
    w.env["RECFIREWALL_FIREWALLD_USR"] = f"{WORK}/gone"
    os.makedirs(ETC, exist_ok=True)
    w.serve(*PORTS)
    subprocess.run(["mount", "--bind", ETC, "/etc/firewalld"], check=True, timeout=30)
    # An answered datagram opens the way for the next one from the same port. A
    # try must not get in by one of the try before.
    for name in ("timeout", "timeout_stream"):
        with open(f"/proc/sys/net/netfilter/nf_conntrack_udp_{name}", "w") as file:
            file.write("0")


def run(w, t):
    with t.case("firewalld's engine is here to compare with"):
        ready(w)
    for name, (files, exact) in SETUPS.items():
        with t.case(name):
            installed()
            broken = name in ("a zone that cannot be read", "a rule without its family", "a default zone that is not there")
            more, lost, theirs, left = compare(w, files, exact, broken)
            if not exact:
                true("it is not the same, and the list says why", left)
            if name == "SSH only in the zone of one interface":
                equal("80 was open on both networks and still is", set(), {(p, n) for p, n in lost if p == "80/tcp"})
                true("8096 is named with its zone", any("8096/tcp" in line and '"home"' in line for line in left), left)
