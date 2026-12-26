"""The same comparison as takeover_compare, with settings made up by chance.

    MADE_UP=300 MADE_UP_FROM=1000 testing/recfirewall/run.py takeover_made_up

tries others and more of them; run.py's limit of time holds for all together."""

import os
import random

from groups.takeover_compare import PUBLIC, SSH, compare, installed, port, ready, rule, source, zone


def made_up(dice):
    """Settings nobody thought of."""
    nets = ["192.168.50.2", "192.168.50.0/24", "203.0.113.0/24", "192.168.50.3", "0.0.0.0/0", "fd00:50::2", "fd00:50::/64", "2001:db8:99::/64", "::/0"]

    def what():
        return dice.choice([SSH, SSH, port(80), port(81), port("80-81"), port("8096-8100"), port(5300, "udp"), '<service name="http"/>', '<protocol value="tcp"/>', ""])

    def a_rule():
        address = dice.choice(nets + [None])
        family = "ipv6" if address and ":" in address else "ipv4"
        where = "" if address is None else f'<source address="{address}"{dice.choice(["", "", " invert=" + chr(34) + "true" + chr(34)])}/>'
        if address is None:
            family = dice.choice([None, "ipv4", "ipv6"])
        element = what()
        if not where and not element:
            element = port(443)
        if "/0" in where:
            where = where.replace(' invert="true"', "")
        action = dice.choice(["<accept/>", "<accept/>", "<reject/>", "<drop/>", '<accept><limit value="60/m"/></accept>' if dice.random() < 0.3 else "<accept/>"])
        return rule(where + element + action, family, dice.choice([None, None, -3, -2, -2, 4, 4]))

    def a_zone(bound=""):
        plain = "".join(dice.choice([SSH, port(80), port(81), port("8090-8099"), port(5300, "udp"), port(137, "udp")]) for _ in range(dice.randrange(4)))
        return zone(bound + plain + "".join(a_rule() for _ in range(dice.randrange(4))), dice.choice([None, None, None, "ACCEPT", "DROP", "%%REJECT%%"]),
                    **({"ingress_priority": dice.choice([-2, 0, 3])} if bound and dice.random() < 0.3 else {}))

    files = {PUBLIC: a_zone()}
    free = nets[:4] + nets[5:8]
    dice.shuffle(free)
    for name in dice.sample(["aa", "mm", "zz"], dice.randrange(3)):
        files[f"zones/{name}.xml"] = a_zone("".join(source(free.pop()) for _ in range(dice.randrange(1, 3))))
    if dice.random() < 0.35:
        files["zones/net.xml"] = a_zone(f'<interface name="{dice.choice(["home0", "pub0"])}"/>')
    for name in [n for n in ("pp", "qq") if dice.random() < 0.25]:
        files[f"policies/{name}.xml"] = (f'<policy target="{dice.choice(["CONTINUE", "CONTINUE", "ACCEPT", "REJECT"])}" priority="{dice.choice([-4, -1, 3])}">'
                                    f'<ingress-zone name="{dice.choice(["ANY", "public"])}"/><egress-zone name="HOST"/>{a_rule()}</policy>\n')
    return files


def run(w, t):
    with t.case("firewalld's engine is here to compare with"):
        ready(w)
    first = int(os.environ.get("MADE_UP_FROM", "1"))
    for seed in range(first, first + int(os.environ.get("MADE_UP", "30"))):
        with t.case(f"settings made up by chance, number {seed}"):
            installed()
            files = made_up(random.Random(seed))
            # Everything can be said but a limit, a zone for an interface, and
            # two policies whose order depends on firewalld's version.
            exact = "zones/net.xml" not in files and "limit" not in str(files) and "policies/qq.xml" not in files
            try:
                compare(w, files, exact)
            except Exception:
                print(f"        the settings: {files}", flush=True)
                raise
