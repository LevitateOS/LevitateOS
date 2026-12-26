"""Taking over firewalld's settings (design section 10). firewalld:
cli/firewall-offline-cmd (lokkit migration). Uses the services of the firewalld
installed here, when there is one."""

import os
import shutil

from world import EVERY, NOBODY, WORK, Skipped, contains, equal, true

ZONE = """<?xml version="1.0" encoding="utf-8"?>
<zone>
  <short>Public</short>
  <service name="ssh"/>
  <service name="dhcpv6-client"/>
  <service name="mdns"/>
  <service name="samba"/>
  <port port="8096" protocol="tcp"/>
  <port port="6000-6010" protocol="udp"/>
  <forward/>
</zone>
"""


def fresh(w, files):
    w.stop()
    w.here.ask("run", argv="nft flush ruleset".split())
    for path in ("lib/left-from-firewalld.txt", "lib/last.toml", "recfirewall.toml"):
        if os.path.exists(f"{WORK}/{path}"):
            os.unlink(f"{WORK}/{path}")
    shutil.rmtree(f"{WORK}/firewalld", ignore_errors=True)
    for path, text in files.items():
        full = f"{WORK}/firewalld/{path}"
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, "w") as file:
            file.write(text)
    os.makedirs(f"{WORK}/firewalld/etc", exist_ok=True)
    w.start()


def run(w, t):
    installed = os.path.isdir("/usr/lib/firewalld/services")

    with t.case("open ports and services of the zone in use come into the file"):
        if not installed:
            raise Skipped("firewalld is not installed: its descriptions of services are not here")
        fresh(w, {"etc/firewalld.conf": "DefaultZone=public\n", "etc/zones/public.xml": ZONE})
        state = w.door.state()
        ports = {o["port"]: o["from"] for o in state["open"]}
        equal("ssh and mdns as shipped", ("anywhere", "multicast"), (ports.get("22/tcp"), ports.get("5353/udp")))
        for port in ("8096/tcp", "6000-6010/udp", "445/tcp", "139/tcp", "137/udp", "138/udp"):
            equal(port, "anywhere", ports.get(port))
        true("with the reason", all(o["why"] == "Taken over from firewalld" for o in state["open"] if o["port"] == "8096/tcp"), state["open"])
        equal("in force", "matches", state["active"])
        w.expect("open as before", {"22/tcp": EVERY, "8096/tcp": EVERY, "445/tcp": EVERY, "6005/udp": EVERY,
                                    "9090/tcp": NOBODY, "80/tcp": NOBODY})

    with t.case("only once: what is closed afterwards stays closed"):
        if not installed:
            raise Skipped("firewalld is not installed")
        w.close("8096/tcp")
        w.reboot()
        true("still closed", "8096/tcp" not in [o["port"] for o in w.door.state()["open"]])

    with t.case("what has no counterpart is listed, not guessed"):
        zone = ZONE.replace("<forward/>", '<rule family="ipv4"><source address="10.0.0.0/8"/><port port="81" protocol="tcp"/><accept/></rule>')
        fresh(w, {"etc/firewalld.conf": "DefaultZone=public\n", "etc/zones/public.xml": zone,
                  "etc/zones/home.xml": '<zone><port port="82" protocol="tcp"/></zone>\n',
                  "etc/direct.xml": '<direct><rule ipv="ipv4" table="filter" chain="INPUT" priority="0">-j ACCEPT</rule></direct>\n',
                  "NetworkManager/system-connections/Cafe.nmconnection": "[connection]\nzone=work\n"})
        state = w.door.state()
        left = "\n".join(state.get("left_from_firewalld", []))
        for part in ("rule", '"home"', "direct.xml", '"Cafe"', '"work"'):
            contains("listed", part, left)
        contains("message says so", "Not taken over from firewalld", state["message"])
        w.expect("nothing guessed", {"81/tcp": NOBODY, "82/tcp": NOBODY})

    with t.case("SSH closed in firewalld is not opened by what we ship"):
        fresh(w, {"etc/firewalld.conf": "DefaultZone=public\n", "etc/zones/public.xml": '<zone><port port="8096" protocol="tcp"/></zone>\n'})
        w.expect("as before", {"22/tcp": NOBODY, "8096/tcp": EVERY})

    with t.case("the zone drop takes over as nothing open"):
        fresh(w, {"etc/firewalld.conf": "DefaultZone=drop\n"})
        equal("openings", [], w.door.state()["open"])

    with t.case("a zone file that cannot be read opens nothing and is listed"):
        fresh(w, {"etc/firewalld.conf": "DefaultZone=public\n", "etc/zones/public.xml": "<zone><port"})
        state = w.door.state()
        contains("listed", "cannot be read", state.get("left_from_firewalld"))
