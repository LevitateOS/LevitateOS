"""The same through recmcp's tools firewall_state, firewall_change and
firewall_check. firewalld: dbus/*."""

import subprocess

from world import ACCOUNT, Mcp, Skipped, contains, equal, true


def without_words(answer):
    return {name: value for name, value in answer.items() if name not in ("message", "next")}


def run(w, t):
    if not w.recmcp:
        with t.case("MCP: state, check, preview and every wrong argument"):
            raise Skipped("SKIPPED MCP: no --recmcp given, so NOTHING went through the tools")
        return
    w.openings(("8096/tcp", "private"))
    w.serve("8096/tcp", "8097/tcp")
    w.start()
    mcp = Mcp(w, w.recmcp)

    def command(*args):
        """The command as the same account without rights."""
        import json
        r = subprocess.run([*ACCOUNT, w.binary, *args, "--json"], capture_output=True, text=True, env=w.env, timeout=60)
        return json.loads(r.stdout)

    with t.case("the three tools are there"):
        names = mcp.tools()
        equal("tools", ["firewall_change", "firewall_check", "firewall_state"],
              sorted(n for n in names if n.startswith("firewall")))

    with t.case("state and check say what the command says to the same account"):
        equal("state", without_words(command("state")), without_words(mcp.state()))
        contains("in words too", "8096/tcp", mcp.state()["message"])
        for port, source in (("8096/tcp", "192.168.50.2"), ("8097/tcp", "192.168.50.2"), ("9999/tcp", None)):
            args = ["check", port, *([f"--from={source}"] if source else [])]
            equal(f"check {port}", without_words(command(*args)), without_words(mcp.check(port, source)))

    with t.case("a change by the command shows in the tools' answer"):
        w.cli.change("open", "8097/tcp", "anywhere", "Seen through MCP")
        equal("openings", ["8096/tcp", "8097/tcp"], [o["port"] for o in mcp.state()["open"]])
        w.cli.change("close", "8097/tcp")
        equal("openings", ["8096/tcp"], [o["port"] for o in mcp.state()["open"]])

    with t.case("preview takes each argument, a list of addresses too, and changes nothing"):
        before = w.read_file()
        for source in ("private", "anywhere", ["192.168.50.2", "fd00:50::/64"]):
            a = mcp.change("open", "8097/tcp", source, "Preview", preview=True)
            equal("preview", (True, True), (a["preview"], a["changed"]))
            equal("from", source, a["after"][-1]["from"])
        a = mcp.change("close", "8096/tcp", preview=True)
        equal("close", [], a["after"])
        equal("the file", before, w.read_file())

    with t.case("each missing and wrong argument gives the command's kind and argument, and next"):
        for arguments in (
            {}, {"action": "add", "port": "80/tcp"}, {"action": "open"}, {"action": "open", "port": "80"},
            {"action": "open", "port": "80/tcp"}, {"action": "open", "port": "80/tcp", "from": "lan"},
            {"action": "open", "port": "80/tcp", "from": "private"},
            {"action": "open", "port": "80/tcp", "from": "private", "why": " "},
            {"action": "close", "port": "8096/tcp", "from": "private"},
            {"action": "open", "port": "80/tcp", "from": ["192.168.1.1/8"], "why": "x"},
        ):
            a = mcp.change(arguments.get("action"), arguments.get("port"), arguments.get("from"), arguments.get("why"))
            args = ["change", *[arguments[k] for k in ("action", "port") if k in arguments]]
            if "from" in arguments:
                source = arguments["from"]
                args.append("--from=" + (",".join(source) if isinstance(source, list) else source))
            if "why" in arguments:
                args.append("--why=" + arguments["why"])
            b = command(*args)
            true(f"{arguments} is an error", "error" in a and "error" in b, (a, b))
            pick = lambda e: (e["kind"], e.get("argument"), bool(e["next"]))
            equal(f"{arguments}", pick(b["error"]), pick(a["error"]))

    with t.case("without a grant a change is refused, and nothing changes"):
        before = w.read_file()
        a = mcp.change("open", "8097/tcp", "private", "x")
        true("refused", a.get("kind") == "needs-admin", a)
        contains("says how to allow it", "allow change", a["message"])
        equal("the file", before, w.read_file())

    with t.case("a change carried out through MCP"):
        raise Skipped("SKIPPED: it needs a grant and root's helper (sudo), which a namespace cannot give: for the virtual machines")
