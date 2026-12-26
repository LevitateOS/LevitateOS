"""One answer everywhere, and answers before anything is loaded. firewalld: cli
basic options, gh1152, gh1570. The desktop page and recweb are for the virtual
machines."""

import os
import subprocess

from world import Cli, contains, equal, true


def text(w, *args):
    return subprocess.run([w.binary, *args], capture_output=True, text=True, env=w.env, timeout=60)


def run(w, t):
    w.openings(("8096/tcp", "private"))

    with t.case("before the rules are loaded: no command, state and check answer"):
        for args in ((), ("state",), ("check", "8096/tcp")):
            r = text(w, *args)
            true(f"{args} answers", r.returncode == 0 and r.stdout and "panicked" not in r.stderr, (r.returncode, r.stdout, r.stderr))
        state = w.cli.state()
        equal("active", ("missing", ["8096/tcp"]), (state["active"], [o["port"] for o in state["open"]]))

    w.start()

    with t.case("the text says what the JSON says"):
        r = text(w)
        equal("exit", 0, r.returncode)
        state = w.cli.state()
        for part in (state["message"], "8096/tcp", "A test"):
            contains("text", part, r.stdout)

    with t.case("after a change through any way, every way says the same"):
        ways = {"command": Cli(w)}

        def same(what):
            answers = {name: way.state() for name, way in ways.items()}
            first = answers["command"]["open"]
            for name, answer in answers.items():
                equal(f"{what}: {name}", first, answer["open"])
            checks = {name: way.check("8097/tcp", "192.168.50.2")["cause"] for name, way in ways.items()}
            equal(f"{what}: check", 1, len(set(checks.values())))
            return [o["port"] for o in first]

        for name, way in ways.items():
            way.change("open", "8097/tcp", "private", name)
            equal("open", ["8096/tcp", "8097/tcp"], same(f"opened by {name}"))
            way.change("close", "8097/tcp")
            equal("closed", ["8096/tcp"], same(f"closed by {name}"))
        w.openings(("8096/tcp", "private"), ("9000/udp", "anywhere"))
        w.load()
        equal("by hand", ["8096/tcp", "9000/udp"], same("edited by hand"))

    with t.case("an edit by hand that was not loaded is said"):
        w.openings(("8096/tcp", "private"))
        state = w.door.state()
        equal("active", "differs", state["active"])
        contains("why", "edited", state["reason"])
