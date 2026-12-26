"""The tools: every answer has the form the README promises, wrong arguments
give `kind` and `next`, and `check` names the right one of its five causes.
firewalld: dbus/*, python/firewalld_misc, firewalld_config, python."""

from world import HOME, NOBODY, contains, equal, true

NULL = type(None)


def form(what, value, required, optional=()):
    """`required` and `optional`: field -> the types it may have."""
    true(f"{what} is an object", isinstance(value, dict), value)
    optional = dict(optional)
    equal(f"{what}: missing fields", [], sorted(set(required) - set(value)))
    equal(f"{what}: fields nobody promised", [], sorted(set(value) - set(required) - set(optional)))
    for name, types in {**required, **optional}.items():
        if name in value:
            true(f"{what}.{name} is {types}", isinstance(value[name], types), value[name])


def steps(what, value):
    for step in value:
        form(f"{what}.next", step, {"say": str}, {"call": dict, "command": str})
        if "call" in step:
            true("names a tool", step["call"]["tool"] in ("firewall_state", "firewall_change", "firewall_check"), step)


def opening(what, value, listening=False):
    required = {"port": str, "from": (str, list), "why": str}
    if listening:
        required["listening"] = (str, NULL)
    form(what, value, required, {"by": str, "since": str})


def state_form(a):
    form("state", a, {"message": str, "active": str, "next": list, "locked": (bool, NULL), "open": list,
                      "listening_but_closed": list, "other_rules": (list, NULL), "refused_lately": (list, NULL)},
         {"reason": str, "file_mistake": dict, "left_from_firewalld": list})
    true("active", a["active"] in ("matches", "differs", "missing", "unknown"), a["active"])
    steps("state", a["next"])
    for o in a["open"]:
        opening("state.open", o, listening=True)
    for c in a["listening_but_closed"]:
        form("state.listening_but_closed", c, {"port": str, "program": str})
    for o in a["other_rules"] or []:
        form("state.other_rules", o, {"table": str, "program": (str, NULL), "ports": list})
    for r in a["refused_lately"] or []:
        form("state.refused_lately", r, {"address": str, "port": str, "times": int})


def change_form(a):
    form("change", a, {"message": str, "changed": bool, "preview": bool, "listening": (str, NULL),
                       "before": list, "after": list})
    for o in a["before"] + a["after"]:
        opening("change.openings", o)


def check_form(a):
    form("check", a, {"message": str, "cause": str, "port": str, "from": (str, NULL), "listening": (str, NULL),
                      "open": list, "refused_lately": (list, NULL), "active": str, "next": list})
    steps("check", a["next"])


def error_form(a, kind, argument=None):
    form("the error answer", a, {"error": dict})
    e = a["error"]
    form("error", e, {"kind": str, "message": str, "next": list}, {"argument": str, "line": int})
    equal("kind and argument", (kind, argument), (e["kind"], e.get("argument")))
    steps("error", e["next"])


def run(w, t):
    w.openings(("22/tcp", "anywhere", "Sign in over SSH"))
    w.serve("22/tcp", "8096/tcp")
    w.serve("5432/tcp", address="127.0.0.1")
    # On one IPv6 address: that a socket on :: takes no IPv4, /proc does not tell.
    w.serve("8100/tcp", address="fd00:50::1")
    w.start()

    with t.case("state, change, check and load have the promised form"):
        state_form(w.door.state())
        a = w.door.change("open", "8097/udp", ["192.168.50.2", "fd00:50::/64"], "Forms")
        change_form(a)
        change_form(w.door.change("close", "8097/udp"))
        check_form(w.door.check("8096/tcp", "192.168.50.2"))
        check_form(w.door.check("8096/tcp"))
        form("load", w.load(), {"message": str, "open": list})

    with t.case("state names the programs that listen, and what is closed"):
        state = w.door.state()
        equal("open[22]", "jellyfin", state["open"][0]["listening"])
        closed = {c["port"]: c["program"] for c in state["listening_but_closed"]}
        equal("closed", {"8096/tcp": "jellyfin", "8100/tcp": "jellyfin"}, closed)
        contains("message", "jellyfin on 8096/tcp", state["message"])

    with t.case("each missing and wrong argument gives kind, argument and next, and changes nothing"):
        before = w.read_file()
        change = w.door.change
        for what, answer, kind, argument in [
            ("no action", change(), "missing_argument", "action"),
            ("a wrong action", change("add", "80/tcp", "private", "x"), "wrong_argument", "action"),
            ("no port", change("open", None, "private", "x"), "missing_argument", "port"),
            ("a wrong port", change("open", "80", "private", "x"), "wrong_argument", "port"),
            ("no from", change("open", "80/tcp", None, "x"), "missing_argument", "from"),
            ("a wrong from", change("open", "80/tcp", "lan", "x"), "wrong_argument", "from"),
            ("no why", change("open", "80/tcp", "private", None), "missing_argument", "why"),
            ("an empty why", change("open", "80/tcp", "private", " "), "wrong_argument", "why"),
            ("a why of two lines", change("open", "80/tcp", "private", "a\nb"), "wrong_argument", "why"),
            ("close with from", change("close", "22/tcp", "private"), "wrong_argument", "from"),
            ("close with why", change("close", "22/tcp", None, "x"), "wrong_argument", "why"),
            ("check without port", w.door.check(), "missing_argument", "port"),
            ("check of a range", w.door.check("80-90/tcp"), "wrong_argument", "port"),
            ("check from a name", w.door.check("80/tcp", "television"), "wrong_argument", "from"),
        ]:
            try:
                error_form(answer, kind, argument)
                true("it has next steps", answer["error"]["next"] or what == "check of a range", answer)
            except Exception as failed:
                raise type(failed)(f"        for {what}:\n{failed}")
        equal("the file", before, w.read_file())
        error_form(w.cli._run(["change", "open", "80/tcp", "--nonsense"]), "wrong_argument")
        error_form(w.cli._run(["change", "open", "80/tcp", "--from=private", "--why=x", "--by=me"]), "wrong_argument", "by")

    with t.case("the next step of a missing why is the call that works"):
        a = w.door.change("open", "80/tcp", "private")
        call = a["error"]["next"][0]["call"]["arguments"]
        b = w.door.change(call["action"], call["port"], call["from"], "Said now")
        true("it works", b.get("changed"), b)
        w.close("80/tcp")

    with t.case("who asked and when are written, and `by` is what was said"):
        w.cli.change("open", "81/tcp", "private", "x", by="agent")
        o = next(o for o in w.door.state()["open"] if o["port"] == "81/tcp")
        equal("by", "agent", o["by"])
        true("since is a date", len(o["since"]) == 10 and o["since"][4] == "-", o)
        w.cli.change("open", "82/tcp", "private", "x")
        o = next(o for o in w.door.state()["open"] if o["port"] == "82/tcp")
        equal("by, unsaid and outside a mark", "person", o["by"])
        w.close("81/tcp")
        w.close("82/tcp")

    with t.case("what an AI is told without asking: everyone, SSH, nothing listening"):
        a = w.door.change("open", "8096/tcp", "anywhere", "x", preview=True)
        contains("the listener", "jellyfin listens there", a["message"])
        contains("everyone", "Every network", a["message"])
        a = w.door.change("close", "22/tcp", preview=True)
        contains("SSH", "SSH", a["message"])
        a = w.door.change("open", "4000/tcp", "private", "x", preview=True)
        contains("nothing listens", "No program listens", a["message"])

    def check(port, source, cause, *said):
        a = w.door.check(port, source)
        check_form(a)
        equal(f"cause of {port} from {source}", cause, a["cause"])
        for part in said:
            contains("the sentence", part, a["message"])
        return a

    with t.case("check, cause 1: no program listens"):
        check("4000/tcp", "192.168.50.2", "not_listening")
        check("8100/tcp", "192.168.50.2", "not_listening", "IPv6 only")

    with t.case("check, cause 1: it listens on every address, but of IPv6 only"):
        # As a web server set to IPv6 only does: [::], and no IPv4.
        w.serve("8101/tcp", "8101/udp", address="::")
        for port in ("8101/tcp", "8101/udp"):
            check(port, "192.168.50.2", "not_listening", "IPv6 only")
            check(port, "fd00:50::2", "no_opening")
        # And one on [::] that takes IPv4 too, as most do.
        w.serve("8102/tcp", "8102/udp", address="::", only=0)
        for port in ("8102/tcp", "8102/udp"):
            check(port, "192.168.50.2", "no_opening")
            check(port, "fd00:50::2", "no_opening")

    with t.case("check, cause 2: it listens for this computer only"):
        check("5432/tcp", "192.168.50.2", "this_computer_only")

    with t.case("check, cause 3: no opening, with the change that would, which then works"):
        w.expect("closed", {"8096/tcp": NOBODY})
        a = check("8096/tcp", "192.168.50.2", "no_opening")
        true("was refused", a["refused_lately"], a)
        call = a["next"][0]["call"]["arguments"]
        b = w.door.change(call["action"], call["port"], call["from"], "As check says")
        true("changed", b.get("changed"), b)
        w.expect("open", {"8096/tcp": HOME})
        check("8096/tcp", "192.168.50.2", "nothing_here", "outside this computer")
        check("8096/tcp", "203.0.113.9", "no_opening", "private addresses")

    with t.case("check, cause 4: the rules of another program refuse it"):
        r = w.here.ask("run", argv=["nft", "-f", "-"], input="table inet other {\n chain i {\n  type filter hook input priority 0;\n  tcp dport 8096 drop\n }\n}\n")
        equal("the other program's table", 0, r["code"])
        a = check("8096/tcp", "192.168.50.2", "other_rules", "inet other")
        seen = w.reach(["8096/tcp"], who=("home4",))
        equal("and it really does not get in", "silent", seen["8096/tcp"]["home4"])
        w.here.ask("run", argv="nft delete table inet other".split())

    with t.case("check, cause 5: nothing here stops it"):
        a = check("8096/tcp", None, "nothing_here")
        check("22/tcp", "203.0.113.9", "nothing_here")

    with t.case("a service that cannot be started is an error, and the file stays"):
        w.stop()
        before = w.read_file()
        a = w.cli._run(["change", "open", "83/tcp", "--from=private", "--why=x"],
                       env=dict(w.env, RECFIREWALL_START_SERVICE="/bin/false"))
        error_form(a, "service")
        equal("the file", before, w.read_file())
