"""Open and close. firewalld: cli ports, features/ports, rhbz1404076, rhbz1914935,
RHEL-247837, gh1011, rhbz1534571."""

from world import EVERY, HOME, NOBODY, equal, true


def ports(w):
    return [o["port"] for o in w.door.state()["open"]]


def run(w, t):
    w.write_file("")
    w.start()

    with t.case("a tcp and a udp port open, survive a restart, and close"):
        w.expect("before", {"8096/tcp": NOBODY, "5300/udp": NOBODY, "8097/tcp": NOBODY})
        a = w.open("8096/tcp", "private")
        true("changed", a["changed"], a)
        w.open("5300/udp", "anywhere")
        after = {"8096/tcp": HOME, "5300/udp": EVERY, "8097/tcp": NOBODY, "8096/udp": NOBODY, "5300/tcp": NOBODY}
        w.expect("open", after)
        w.reboot()
        w.expect("after a restart", after)
        w.close("8096/tcp")
        w.close("5300/udp")
        w.expect("closed", {"8096/tcp": NOBODY, "5300/udp": NOBODY})

    for proto in ("tcp", "udp"):
        with t.case(f"a {proto} range: both ends in, the neighbours out, one port inside counts as open"):
            w.open(f"6000-6010/{proto}", "anywhere")
            inside = {f"{p}/{proto}": EVERY for p in (6000, 6005, 6010)}
            inside.update({f"{p}/{proto}": NOBODY for p in (5999, 6011)})
            w.expect("the range", inside)
            a = w.open(f"6005/{proto}", "anywhere")
            equal("opening a port of the range again changes nothing", False, a["changed"])
            refused = w.door.change("close", f"6005/{proto}")
            equal("closing a part is refused", "part_of_opening", refused.get("error", {}).get("kind"))
            true("with the calls that do it", refused["error"]["next"], refused)
            w.expect("nothing changed", inside)
            # Follow what it says: close the whole, open the rest again.
            for step in refused["error"]["next"]:
                args = step["call"]["arguments"]
                answer = w.door.change(args["action"], args["port"], args.get("from"), args.get("why"))
                true(f"next step {args}", "error" not in answer, answer)
            w.expect("all but that port", {f"6000/{proto}": EVERY, f"6004/{proto}": EVERY,
                                            f"6005/{proto}": NOBODY, f"6006/{proto}": EVERY, f"6010/{proto}": EVERY})
            w.close(f"6000-6004/{proto}")
            w.close(f"6006-6010/{proto}")

    with t.case("opening twice changes nothing"):
        w.open("8096/tcp", "private")
        before = w.read_file()
        a = w.open("8096/tcp", "private", "Another reason")
        equal("changed", False, a["changed"])
        equal("the file", before, w.read_file())
        equal("openings", ["8096/tcp"], ports(w))
        w.close("8096/tcp")
        equal("closing what is not open", False, w.close("8096/tcp")["changed"])

    with t.case("overlapping ranges work, and closing one leaves the other"):
        w.open("7000-7005/tcp", "anywhere")
        w.open("7003-7008/tcp", "private")
        w.expect("both", {"7001/tcp": EVERY, "7004/tcp": EVERY, "7007/tcp": HOME, "7009/tcp": NOBODY})
        w.close("7000-7005/tcp")
        w.expect("the other stays", {"7001/tcp": NOBODY, "7004/tcp": HOME, "7007/tcp": HOME})
        w.close("7003-7008/tcp")

    with t.case("after the last one is closed the list is empty and stays so"):
        equal("openings", [], ports(w))
        w.reboot()
        equal("openings after a restart", [], ports(w))
        w.expect("closed", {"22/tcp": NOBODY, "8096/tcp": NOBODY, "7004/tcp": NOBODY})

    with t.case("a preview says what would change and changes nothing"):
        before = w.read_file()
        a = w.door.change("open", "8096/tcp", "anywhere", "A test", preview=True)
        equal("preview", (True, True, ["8096/tcp"]), (a["preview"], a["changed"], [o["port"] for o in a["after"]]))
        equal("the file", before, w.read_file())
        w.expect("still closed", {"8096/tcp": NOBODY})

    with t.case("back to the shipped file: the next load follows it"):
        import os
        shipped = os.path.join(os.path.dirname(__file__), "../../../tools/recfirewall/data/recfirewall.toml")
        w.open("8096/tcp", "anywhere")
        w.write_file(w.read_file(shipped))
        w.load()
        equal("openings", ["22/tcp", "5353/udp"], ports(w))
        w.expect("as shipped", {"22/tcp": EVERY, "8096/tcp": NOBODY})
