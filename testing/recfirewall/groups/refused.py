"""What was refused. firewalld: features/set_log_denied, features/nftables_counters,
rhbz1514043."""

import json

from world import HOME, contains, equal, true


def entries(state):
    return sorted((r["address"], r["port"], r["times"]) for r in state["refused_lately"])


def run(w, t):
    w.openings(("8096/tcp", "private"))
    w.serve("8096/tcp")
    w.start()

    with t.case("each refused address and port is there with the right count, over IPv4 and IPv6"):
        w.reach(["9001/tcp"], who=("home4", "home4", "home4"))
        for _ in range(2):
            w.reach(["9001/tcp"], who=("home4",))
        w.reach(["9001/tcp"], who=("home6",))
        w.reach(["9001/tcp"], who=("home6",))
        w.reach(["9002/udp"], who=("far6",))
        w.reach(["8096/tcp"], who=("home4", "far4"))
        expected = sorted([("192.168.50.2", "9001/tcp", 5), ("fd00:50::2", "9001/tcp", 2),
                           ("2001:db8:99::9", "9002/udp", 1), ("203.0.113.9", "8096/tcp", 1)])
        equal("state", expected, entries(w.door.state()))

    with t.case("a change and a restart of the service do not make it forget"):
        before = entries(w.door.state())
        w.open("8097/tcp", "private")
        w.stop()
        w.start()
        equal("state", before, entries(w.door.state()))

    with t.case("an entry goes an hour after the last refusal (the kernel's timer; not waited for)"):
        r = w.here.ask("run", argv="nft -j list set inet recfirewall refused4".split())
        found = next(i["set"] for i in json.loads(r["out"])["nftables"] if "set" in i)
        equal("the set's timeout", 3600, found["timeout"])
        left = [e["elem"]["expires"] for e in found["elem"]]
        true("each has less than an hour to live", left and all(0 < x <= 3600 for x in left), left)

    with t.case("check says whether the device was really refused"):
        a = w.door.check("9001/tcp", "192.168.50.2")
        equal("what it was refused", [("192.168.50.2", "9001/tcp", 5)],
              sorted((r["address"], r["port"], r["times"]) for r in a["refused_lately"]))
        a = w.door.check("9001/tcp", "192.168.50.77")
        equal("a device that never came", [], a["refused_lately"])

    with t.case("1,025 different ones do no harm"):
        ports = [f"{p}/tcp" for p in range(20000, 21025)]
        for at in range(0, len(ports), 200):
            w.reach(ports[at:at + 200], who=("home4",), wait=2)
        state = w.door.state()
        v4 = [r for r in state["refused_lately"] if ":" not in r["address"]]
        true("at most 1,024 of IPv4, and about that many", 1000 <= len(v4) <= 1024, len(v4))
        contains("says that not all fit", "not all of them", state["message"])
        equal("well", "matches", state["active"])
        w.expect("still right", {"8096/tcp": HOME, "30000/tcp": set()})
        w.close("8097/tcp")
        equal("after a change", "matches", w.door.state()["active"])
