"""Taking over firewalld's settings (design section 10). firewalld:
cli/firewall-offline-cmd (lokkit migration). firewalld's own files under /usr
are hidden, as they are gone when recfirewall starts for the first time.
What firewalld itself let in with such settings: takeover_compare."""

import os
import shlex
import shutil
import subprocess
import time

from world import EVERY, HERE, HOME, NOBODY, WORK, Skipped, contains, equal, run as command, true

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


MARK = f"{WORK}/recfirewall.firewalld-taken-over"
LEFT = f"{WORK}/lib/left-from-firewalld.txt"
LAST = f"{WORK}/lib/last.toml"
SSH = '<service name="ssh"/>'


def zone(inside, target=""):
    return f"<zone{target and f' target={chr(34)}{target}{chr(34)}'}>{inside}</zone>\n"


def port(number, proto="tcp"):
    return f'<port port="{number}" protocol="{proto}"/>'


def left(w):
    return "\n".join(w.door.state().get("left_from_firewalld", []))


def opened(w):
    return {o["port"]: o["from"] for o in w.door.state()["open"]}


def recab(word):
    """What recab says of the settings of this start; None: no word."""
    os.makedirs("/run/recab", exist_ok=True)
    if word:
        with open("/run/recab/settings", "w") as file:
            file.write(f"{word}\nwhy\n")
    elif os.path.exists("/run/recab/settings"):
        os.unlink("/run/recab/settings")


def fresh(w, files):
    w.stop()
    w.here.ask("run", argv="nft flush ruleset".split())
    for path in ("lib/left-from-firewalld.txt", "lib/last.toml", "recfirewall.toml", "recfirewall.firewalld-taken-over"):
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
    w.env["RECFIREWALL_FIREWALLD_USR"] = f"{WORK}/gone"

    with t.case("open ports and services of the zone in use come into the file"):
        fresh(w, {"etc/firewalld.conf": "DefaultZone=public\n", "etc/zones/public.xml": ZONE})
        state = w.door.state()
        ports = {o["port"]: o["from"] for o in state["open"]}
        equal("ssh and mdns as shipped", ("anywhere", "multicast"), (ports.get("22/tcp"), ports.get("5353/udp")))
        for one in ("8096/tcp", "6000-6010/udp", "445/tcp", "139/tcp", "137/udp", "138/udp"):
            equal(one, "anywhere", ports.get(one))
        true("with the reason", all(o["why"] == "Taken over from firewalld" for o in state["open"] if o["port"] == "8096/tcp"), state["open"])
        equal("in force", "matches", state["active"])
        w.expect("open as before", {"22/tcp": EVERY, "8096/tcp": EVERY, "445/tcp": EVERY, "6005/udp": EVERY,
                                    "9090/tcp": NOBODY, "80/tcp": NOBODY})

    with t.case("only once: what is closed afterwards stays closed"):
        w.close("8096/tcp")
        w.reboot()
        true("still closed", "8096/tcp" not in [o["port"] for o in w.door.state()["open"]])

    with t.case("what has no counterpart is listed, not guessed"):
        public = ZONE.replace("<forward/>", '<masquerade/><icmp-block name="echo-request"/>'
                              '<rule><port port="81" protocol="tcp"/><accept><limit value="1/m"/></accept></rule>')
        fresh(w, {"etc/firewalld.conf": "DefaultZone=public\n", "etc/zones/public.xml": public,
                  "etc/zones/home.xml": zone(port(82)),
                  "etc/ipsets/friends.xml": '<ipset type="hash:ip"><entry>192.168.50.2</entry></ipset>\n',
                  "etc/direct.xml": '<direct><rule ipv="ipv4" table="filter" chain="INPUT" priority="0">-p tcp --dport 83 -j ACCEPT</rule></direct>\n'})
        said = left(w)
        for part in ("masquerade", "icmp-block", "81", '"home"', "direct.xml", '"friends"', "netbios-ns"):
            contains("listed", part, said)
        contains("message says so", "Not taken over from firewalld", w.door.state()["message"])
        w.expect("nothing guessed", {"81/tcp": NOBODY, "82/tcp": NOBODY, "83/tcp": NOBODY, "8096/tcp": EVERY})

    with t.case("SSH closed in firewalld is not opened by what we ship"):
        fresh(w, {"etc/firewalld.conf": "DefaultZone=public\n", "etc/zones/public.xml": '<zone><port port="8096" protocol="tcp"/></zone>\n'})
        w.expect("as before", {"22/tcp": NOBODY, "8096/tcp": EVERY})

    with t.case("the zone drop takes over as nothing open"):
        fresh(w, {"etc/firewalld.conf": "DefaultZone=drop\n"})
        equal("openings", [], w.door.state()["open"])

    with t.case("a zone file that cannot be read: firewalld's standard settings, and it is listed"):
        fresh(w, {"etc/firewalld.conf": "DefaultZone=drop\n", "etc/zones/public.xml": "<zone><port"})
        contains("listed", "cannot be read", left(w))
        w.expect("SSH as firewalld had it then", {"22/tcp": EVERY, "80/tcp": NOBODY})

    with t.case("SSH let in only by rich rules, and only for some"):
        fresh(w, {"etc/zones/public.xml": zone(port(80) + '<rule family="ipv4"><source address="192.168.50.0/24"/><service name="ssh"/><accept/></rule>')})
        equal("written with the addresses", ["192.168.50.0/24"], opened(w).get("22/tcp"))
        w.expect("as before", {"22/tcp": {"home4"}, "80/tcp": EVERY})
        equal("nothing is left", "", left(w))

    with t.case("a zone bound to addresses: its ports are open to those"):
        fresh(w, {"etc/zones/public.xml": zone(""), "etc/zones/work.xml": zone('<source address="192.168.50.0/24"/><source address="fd00:50::/64"/>' + SSH)})
        w.expect("as before", {"22/tcp": HOME})
        equal("nothing is left", "", left(w))

    with t.case("a network that NetworkManager has in another zone: SSH stays, the rest only where all let it in"):
        fresh(w, {"etc/zones/public.xml": zone(port(80)), "etc/zones/work.xml": zone(SSH + port(80) + port(81)),
                  "NetworkManager/system-connections/Cafe.nmconnection": "[connection]\nid=Cafe\ntype=wifi\nzone=work\n"})
        w.expect("the way in stays", {"22/tcp": EVERY, "80/tcp": EVERY, "81/tcp": NOBODY})
        said = left(w)
        for part in ("SSH on 22/tcp", "81/tcp", '"Cafe"', '"work"'):
            contains("listed", part, said)

    with t.case("a zone in NetworkManager's settings alone counts too"):
        fresh(w, {"NetworkManager/system-connections/Cafe.nmconnection": "[connection]\nid=Cafe\ntype=ethernet\nzone=block\n"})
        os.rmdir(f"{WORK}/firewalld/etc")
        w.stop()
        for path in (MARK, LEFT, LAST, w.config):
            os.unlink(path)
        w.start()
        w.expect("the only cable network was closed", {"22/tcp": NOBODY})

    with t.case("rules past the zones (direct.xml): what they refuse stays closed, SSH that they let in stays"):
        rules = ("-p tcp --dport 80 -j DROP", "-s 192.168.50.0/24 -p tcp --dport 22 -j ACCEPT", "-p tcp --dport 81 -m recent --update -j REJECT")
        direct = "".join(f'<rule ipv="ipv4" table="filter" chain="INPUT" priority="0">{r}</rule>' for r in rules)
        fresh(w, {"etc/zones/public.xml": zone(port(80) + port(81) + port(8096)), "etc/direct.xml": f"<direct>{direct}</direct>\n"})
        w.expect("nothing opens", {"22/tcp": {"home4"}, "80/tcp": {"home6", "far6"}, "81/tcp": {"home6", "far6"}, "8096/tcp": EVERY})
        contains("listed", "direct.xml", left(w))
        contains("and SSH too", "SSH on 22/tcp", left(w))

    with t.case("the SSH server on another port"):
        fresh(w, {"etc/zones/public.xml": zone(""), "etc/zones/home.xml": zone('<interface name="home0"/>' + port(2222)),
                  "ssh/sshd_config": "# Port 1\nPort 2222\n"})
        w.expect("its way in stays", {"2222/tcp": EVERY, "22/tcp": NOBODY})
        contains("and it is said", "SSH on 2222/tcp", left(w))

    with t.case("firewalld.conf is gone, firewalld-standard.conf counts"):
        fresh(w, {"etc/firewalld-standard.conf": "DefaultZone=block\n"})
        w.expect("closed as before", {"22/tcp": NOBODY})
        fresh(w, {"etc/firewalld-standard.conf": "DefaultZone=block\n", "etc/firewalld.conf": "DefaultZone=public\n"})
        w.expect("firewalld.conf comes first", {"22/tcp": EVERY})
        fresh(w, {"etc/firewalld-standard.conf": "DefaultZone=block\n"})
        os.symlink("nowhere.conf", f"{WORK}/firewalld/etc/firewalld.conf")
        w.stop()
        for path in (MARK, LEFT, LAST, w.config):
            os.unlink(path)
        w.start()
        w.expect("a link to nothing is no file", {"22/tcp": NOBODY})

    with t.case("every target of a zone"):
        for target, others in (("ACCEPT", EVERY), ("DROP", NOBODY), ("%%REJECT%%", NOBODY), ("default", NOBODY)):
            fresh(w, {"etc/zones/public.xml": zone(SSH + port(80), target)})
            w.expect(target, {"22/tcp": EVERY, "80/tcp": EVERY, "8096/tcp": others})
            equal(f"{target} is listed", target in ("ACCEPT", "DROP"), f"target {target}" in left(w))

    with t.case("services come from recfirewall's own list, and what else they need is listed"):
        services = ("cockpit", "ftp", "http", "ipsec", "plex", "recweb", "nonsense")
        fresh(w, {"etc/zones/public.xml": zone("".join(f'<service name="{n}"/>' for n in services))})
        ports = opened(w)
        for one in ("9090/tcp", "21/tcp", "80/tcp", "500/udp", "32400/tcp"):
            true(f"{one} is open", one in ports, ports)
        said = left(w)
        for part in ("ftp", "esp", '"nonsense"'):
            contains("listed", part, said)

    for word in ("temporary", "locked"):
        with t.case(f"a first start with {word} settings takes nothing over, the next one does"):
            recab(word)
            shipped = f"{HERE}/../../tools/recfirewall/data/recfirewall.toml"
            w.stop()
            try:
                fresh(w, {"etc/zones/public.xml": zone(port(8096))})
                equal("nothing is marked as done", [False] * 3, [os.path.exists(p) for p in (MARK, LEFT, LAST)])
                contains("state says it", "taken over at the next start", w.door.state()["message"])
                shutil.copy(shipped, w.config)
                w.reboot()
                w.expect("what we ship", {"22/tcp": EVERY, "8096/tcp": NOBODY})
                equal("not kept as the last that worked", False, os.path.exists(LAST))
            finally:
                recab("shared")
            w.reboot()
            w.expect("taken over", {"22/tcp": NOBODY, "8096/tcp": EVERY})
            true("done", os.path.exists(MARK) and os.path.exists(LAST))
            true("and no longer said", "next start" not in w.door.state()["message"])
            recab(word)
            w.reboot()
            true("a later such start says nothing", "next start" not in w.door.state()["message"])
            recab(None)

    with t.case("settings that cannot be read are tried again, and not marked as done"):
        fresh(w, {})
        w.stop()
        for path in (MARK, LEFT, LAST, w.config):
            os.unlink(path)
        # A folder in place of the file: reading it fails, also for root.
        os.makedirs(f"{WORK}/firewalld/etc/firewalld.conf")
        w.reboot()
        equal("not done", False, os.path.exists(MARK) or os.path.exists(LEFT))
        contains("state says it", "were not taken over", w.door.state()["message"])
        os.rmdir(f"{WORK}/firewalld/etc/firewalld.conf")
        os.makedirs(f"{WORK}/firewalld/etc/zones")
        w.write_file(zone(port(8096)), f"{WORK}/firewalld/etc/zones/public.xml")
        w.reboot()
        w.expect("then it works", {"8096/tcp": EVERY, "22/tcp": NOBODY})

    with t.case("no firewalld at the first start: what we ship, also when it comes later"):
        fresh(w, {})
        w.stop()
        os.rmdir(f"{WORK}/firewalld/etc")
        for path in (MARK, LEFT, LAST, w.config):
            os.unlink(path)
        shutil.copy(f"{HERE}/../../tools/recfirewall/data/recfirewall.toml", w.config)
        w.reboot()
        equal("the list is empty", (True, 0), (os.path.exists(LEFT), os.path.getsize(LEFT)))
        os.makedirs(f"{WORK}/firewalld/etc/zones")
        w.write_file(zone(port(8096)), f"{WORK}/firewalld/etc/zones/public.xml")
        w.reboot()
        w.expect("nothing changed", {"22/tcp": EVERY, "8096/tcp": NOBODY})

    with t.case("the settings go back to before the move: it is made again, and says what is gone"):
        fresh(w, {"etc/zones/public.xml": zone(port(8096))})
        w.open("80/tcp", "anywhere", "Added later")
        os.unlink(MARK)
        shutil.copy(f"{HERE}/../../tools/recfirewall/data/recfirewall.toml", w.config)
        w.reboot()
        w.expect("as firewalld had it", {"22/tcp": NOBODY, "8096/tcp": EVERY, "80/tcp": NOBODY})
        said = left(w)
        for part in ("put back to before recfirewall", "80/tcp", "Added later"):
            contains("said", part, said)
        w.open("81/tcp", "anywhere")
        os.unlink(MARK)
        os.unlink(w.config)
        w.reboot()
        w.expect("the same without the file", {"22/tcp": NOBODY, "8096/tcp": EVERY, "81/tcp": NOBODY})

    with t.case("only the file is gone: the last rules hold, and the step that is offered puts it back"):
        fresh(w, {"etc/zones/public.xml": zone(port(8096))})
        w.open("80/tcp", "anywhere", "Added later")
        os.unlink(w.config)
        w.reboot()
        w.expect("as it was", {"22/tcp": NOBODY, "8096/tcp": EVERY, "80/tcp": EVERY})
        state = w.door.state()
        equal("state", ("differs", None), (state["active"], state["file_mistake"]["line"]))
        steps = [s["command"] for s in state["next"] if "last.toml" in s.get("command", "")]
        equal("one step", 1, len(steps))
        done = subprocess.run(["sh", "-c", steps[0].replace("sudo ", "").replace("recfirewall load", f"{shlex.quote(w.binary)} load")],
                              env=w.env, capture_output=True, text=True, timeout=60)
        equal("it works", 0, done.returncode)
        equal("state", "matches", w.door.state()["active"])
        w.expect("as it was", {"22/tcp": NOBODY, "8096/tcp": EVERY, "80/tcp": EVERY})

    openrc(w, t)


def openrc(w, t):
    """start_post of the OpenRC service, with OpenRC's own words stood in for."""
    service = os.path.realpath(f"{HERE}/../../tools/recfirewall/data/recfirewall.openrc")
    script = f"{WORK}/start-post"
    with open(script, "w") as file:
        file.write("ebegin() { echo \"$*\"; }\neend() { return \"$1\"; }\neerror() { echo \"$*\"; }\n"
                   f". {service}\nstart_post\n")
    busybox = shutil.which("busybox") or os.path.realpath(f"{HERE}/../../.artifacts/tools/busybox-static")
    shells = [["sh"]] + ([[busybox, "sh"]] if os.path.exists(busybox) else [])
    if not os.path.exists("/run/recfirewall"):
        os.symlink(f"{WORK}/run", "/run/recfirewall")
    daemon = "/usr/sbin/firewalld"
    program = f"{WORK}/sleeper.py"
    with open(program, "w") as file:
        file.write("import signal, sys, time\nif sys.argv[1:] == ['deaf']:\n    signal.signal(signal.SIGTERM, signal.SIG_IGN)\ntime.sleep(300)\n")

    with t.case("OpenRC: a firewalld that still runs stops once the rules are in force, and only it"):
        if not os.path.exists(daemon):
            raise Skipped("firewalld is not installed: no process can have its name")
        # Its name and place, with a program that only waits.
        command(["mount", "--bind", program, daemon])
        others = {
            "in a network of its own": subprocess.Popen(["unshare", "-n", "/usr/bin/python3", daemon]),
            "a program about that file": subprocess.Popen(["/usr/bin/python3", program, daemon]),
            "no Python": subprocess.Popen(["tail", "-f", daemon], stdout=subprocess.DEVNULL),
        }
        for shell in shells:
            fresh(w, {})
            w.stop()
            command("nft flush ruleset")
            os.unlink(f"{WORK}/run/service.json")
            theirs = subprocess.Popen(["/usr/bin/python3", "-sP", daemon, "--nopid"])
            post = subprocess.Popen([*shell, script], stdout=subprocess.PIPE, text=True)
            time.sleep(1)
            equal("it runs until the rules are in force", (None, None), (theirs.poll(), post.poll()))
            w.start()
            said, _ = post.communicate(timeout=60)
            equal(f"start_post in {shell}", 0, post.returncode)
            contains("it says so", "Stopping firewalld", said)
            true("firewalld ended", theirs.wait(timeout=5) is not None)
            equal("the others run", {n: None for n in others}, {n: p.poll() for n, p in others.items()})
            again = subprocess.run([*shell, script], capture_output=True, text=True, timeout=60)
            equal("without firewalld it says nothing", (0, "", ""), (again.returncode, again.stdout, again.stderr))
        for process in others.values():
            process.kill()

    with t.case("OpenRC: a firewalld that does not listen is ended all the same"):
        if not os.path.exists(daemon):
            raise Skipped("firewalld is not installed")
        theirs = subprocess.Popen(["/usr/bin/python3", daemon, "deaf"])
        time.sleep(0.5)
        done = subprocess.run([*shells[-1], script], capture_output=True, text=True, timeout=60)
        equal("start_post", 0, done.returncode)
        equal("ended by force", -9, theirs.wait(timeout=5))
