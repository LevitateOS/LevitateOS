"""From where. firewalld: cli zone sources, gh1146, gh366, rhbz1601610,
ipset_netmask_allowed, rhbz1779835, rhbz1917766, rhbz1596304."""

from world import EVERY, HOME, NOBODY, contains, equal, true


def run(w, t):
    w.write_file("")
    w.start()

    with t.case("private and anywhere, over IPv4 and IPv6"):
        w.open("8001/tcp", "private")
        w.open("8002/tcp", "anywhere")
        w.open("8003/udp", "private")
        w.open("8004/udp", "anywhere")
        w.expect("who", {"8001/tcp": HOME, "8002/tcp": EVERY, "8003/udp": HOME, "8004/udp": EVERY})

    with t.case("link-local addresses are private"):
        theirs = w.home.run("ip -6 -o addr show dev eth0 scope link").split()[3].split("/")[0]
        ours = w.here.do({"verb": "run", "argv": "ip -6 -o addr show dev home0 scope link".split()})["out"]
        ours = ours.split()[3].split("/")[0]
        w.ROUTES["local6"] = ("home", f"{theirs}%eth0", f"{ours}%eth0")
        w.expect("link-local", {"8001/tcp": {"local6"}}, who=("local6",))

    with t.case("multicast lets discovery in and nothing sent straight here"):
        w.open("5353/udp", "multicast")
        w.serve("5353/udp")
        w.here.do({"verb": "join", "what": [5353, "224.0.0.251", "192.168.50.1"]})
        w.here.do({"verb": "join", "what": [5353, "224.0.0.251", "203.0.113.1"]})
        w.here.do({"verb": "join", "what": [5353, "ff02::fb", "home0"]})
        w.here.do({"verb": "join", "what": [5353, "ff02::fb", "pub0"]})
        w.ROUTES.update({
            "group4": ("home", "192.168.50.2", "224.0.0.251"),
            "group6": ("home", None, "ff02::fb%eth0"),
            "fargroup4": ("stranger", "203.0.113.9", "224.0.0.251"),
        })
        w.expect("to the group", {"5353/udp": {"group4", "group6", "fargroup4"}}, who=("group4", "group6", "fargroup4"))
        w.expect("straight here", {"5353/udp": NOBODY})

    with t.case("a list of addresses, IPv4 and IPv6 mixed, lets in whom it names"):
        everybody = ("home4", "home6", "other4", "other6", "far4", "far6")
        w.open("8010/tcp", ["192.168.50.2", "fd00:50::3", "2001:db8:99::9"])
        w.open("8011/udp", ["192.168.50.3", "203.0.113.0/24"])
        w.open("8012/tcp", ["fd00:50::/64"])
        w.expect("the lists", {
            "8010/tcp": {"home4", "other6", "far6"},
            "8011/udp": {"other4", "far4"},
            "8012/tcp": {"home6", "other6"},
        }, who=everybody)

    with t.case("addresses that overlap or repeat work"):
        a = w.open("8020/tcp", ["192.168.50.0/24", "192.168.50.2", "192.168.50.2", "192.168.50.0/28",
                                "fd00:50::2", "fd00:50::/64", "fd00:50::2"])
        true("opened", a["changed"], a)
        w.expect("overlap", {"8020/tcp": {"home4", "home6", "other4", "other6"}},
                 who=("home4", "home6", "other4", "other6", "far4", "far6"))
        equal("the service is well", "matches", w.door.state()["active"])

    strange = {
        "a netmask": ("192.168.50.0/255.255.255.0", "192.168.50.0/24"),
        "brackets": ("[fd00:50::2]", "without the brackets"),
        "a zone after %": ("fe80::1%eth0", "%"),
        "an invisible character": ("192.168.50.2\u200b", "<U+200B>"),
        "a no-break space inside": ("192.168.50\u00a0.2", "<U+00A0>"),
        "leading zeros": ("192.168.050.002", "address"),
        "an address inside a block": ("10.8.0.5/24", "10.8.0.0/24"),
        "every address": ("0.0.0.0/0", "anywhere"),
        "every IPv6 address": ("::/0", "anywhere"),
        "a mapped address": ("::ffff:192.168.50.2", "192.168.50.2"),
        "a multicast address": ("224.0.0.1", "not the address"),
        "a name": ("television", "not a value"),
        "a word in a list": (["private", "192.168.50.2"], "stands alone"),
        "nft text": ("192.168.50.2 } accept; #", "address"),
    }
    for name, (value, said) in strange.items():
        with t.case(f"{name} is refused with a clear error and loads nothing"):
            before = w.read_file()
            a = w.door.change("open", "8030/tcp", value, "A test")
            error = a.get("error", {})
            equal("the error", ("wrong_argument", "from"), (error.get("kind"), error.get("argument")))
            contains("the sentence", said, error["message"])
            true("says how to go on", error["next"], error)
            equal("the file", before, w.read_file())
            w.expect("closed", {"8030/tcp": NOBODY})

    with t.case("spaces around the addresses are understood"):
        w.open("8040/tcp", [" 192.168.50.2 ", "fd00:50::2\t"])
        w.expect("spaces", {"8040/tcp": HOME}, who=("home4", "home6", "other4", "other6"))

    with t.case("multicast is refused for tcp"):
        a = w.door.change("open", "8050/tcp", "multicast", "A test")
        equal("kind", "wrong_argument", a.get("error", {}).get("kind"))
