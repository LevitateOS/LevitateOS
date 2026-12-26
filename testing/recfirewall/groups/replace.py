"""Replacing the rules. firewalld: features/reloadpolicy, gh1129, gh330, rhbz2222044."""

import os
import threading

from world import HOME, WORK, equal, true


def table(w):
    r = w.here.ask("run", argv="nft -j list ruleset".split())
    import json
    items = json.loads(r["out"])["nftables"]
    kinds = [next(iter(i)) for i in items]
    return {k: kinds.count(k) for k in ("table", "chain", "rule", "set")}


def run(w, t):
    w.openings(("8096/tcp", "private"), ("5300/udp", "private"))
    w.serve("8096/tcp", "5300/udp", "9000/tcp", "9001/tcp")
    w.start()

    with t.case("under constant attempts, through changes and restarts: nothing closed gets in, nothing open breaks"):
        closed = [("tcp", "203.0.113.9", "203.0.113.1", 8096), ("tcp", "2001:db8:99::9", "2001:db8:99::1", 8096),
                  ("tcp", "203.0.113.9", "203.0.113.1", 9000), ("udp", "203.0.113.9", "203.0.113.1", 5300)]
        opened = [("tcp", "192.168.50.2", "192.168.50.1", 8096), ("tcp", "fd00:50::2", "fd00:50::1", 8096),
                  ("udp", "192.168.50.2", "192.168.50.1", 5300)]
        results, errors = {}, []

        def hammer(device, probes):
            try:
                results[device] = getattr(w, device).ask("hammer", probes=[(*p, 0.5) for p in probes], seconds=6)
            except Exception as error:
                errors.append(error)

        threads = [threading.Thread(target=hammer, args=("stranger", closed)),
                   threading.Thread(target=hammer, args=("home", opened))]
        for thread in threads:
            thread.start()
        rounds = 0
        import time
        end = time.monotonic() + 5
        while time.monotonic() < end:
            w.open("9001/tcp", "private")
            w.close("9001/tcp")
            w.load()
            if rounds % 4 == 3:
                w.stop("kill" if rounds % 8 == 7 else "terminate")
                w.start()
            rounds += 1
        for thread in threads:
            thread.join()
        true("no error", not errors, errors)
        seen = results["stranger"]
        true("closed stayed closed", all("in" not in s for s in seen["seen"]), seen)
        equal("open stayed open", [["in"]] * 3, results["home"]["seen"])
        true("many replacements and many tries", rounds >= 8 and seen["tries"] >= 100, (rounds, seen["tries"]))

    with t.case("nothing double or left behind"):
        before = table(w)
        w.reboot()
        equal("the same as after one fresh start", table(w), before)
        equal("one table", 1, before["table"])
        stray = [f for folder in (WORK, f"{WORK}/run", f"{WORK}/lib") for f in os.listdir(folder) if f.endswith(".new")]
        equal("no half written files", [], stray)
        equal("openings", ["8096/tcp", "5300/udp"], [o["port"] for o in w.door.state()["open"]])
        w.expect("as before", {"8096/tcp": HOME, "9001/tcp": set()})

    with t.case("changes at the same time all come through"):
        answers = []
        threads = [threading.Thread(target=lambda p=p: answers.append(w.cli.change("open", f"{p}/tcp", "private", "x")))
                   for p in range(7000, 7008)]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        equal("all answered", [], [a for a in answers if "error" in a])
        state = w.door.state()
        equal("all are open", 10, len(state["open"]))
        equal("and in force", "matches", state["active"])
