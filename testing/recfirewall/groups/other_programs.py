"""Other programs' rules, and the lock. firewalld:
features/iptables_no_flush_on_shutdown, features/nftables_table_owner."""

from world import HOME, NOBODY, contains, equal, true


def nft(w, *args, input=None):
    return w.here.ask("run", argv=["nft", *args], input=input)


def run(w, t):
    w.openings(("8096/tcp", "private"))
    loaded = nft(w, "-f", "-", input="table ip other {\n chain c {\n  type filter hook input priority 0;\n  tcp dport 1234 accept\n }\n}\n")
    assert loaded["code"] == 0, loaded
    theirs = nft(w, "list", "table", "ip", "other")["out"]
    w.start()

    with t.case("ours never changes or wipes a table of somebody else"):
        w.open("8097/tcp", "private")
        w.close("8097/tcp")
        w.load()
        w.stop()
        w.start()
        equal("their table", theirs, nft(w, "list", "table", "ip", "other")["out"])

    with t.case("nobody changes or wipes ours while the service runs, root included"):
        mine = nft(w, "list", "table", "inet", "recfirewall")["out"]
        for command in (("add", "rule", "inet", "recfirewall", "input", "accept"),
                        ("insert", "rule", "inet", "recfirewall", "input", "accept"),
                        ("flush", "table", "inet", "recfirewall"),
                        ("flush", "chain", "inet", "recfirewall", "input"),
                        ("delete", "table", "inet", "recfirewall")):
            r = nft(w, *command)
            true(f"nft {' '.join(command)} fails", r["code"] != 0, r)
        nft(w, "flush", "ruleset")
        equal("theirs is gone by flush ruleset", "", nft(w, "list", "table", "ip", "other")["out"])
        after = nft(w, "list", "table", "inet", "recfirewall")["out"]
        true("ours is not", "8096" in after and "policy drop" in after, after)
        w.expect("and holds", {"8096/tcp": HOME, "8097/tcp": NOBODY})
        equal("state", ("matches", True), (w.door.state()["active"], w.door.state()["locked"]))

    with t.case("when the service is killed the rules stay, and state says they are not locked"):
        w.stop("kill")
        w.expect("rules stay", {"8096/tcp": HOME, "8097/tcp": NOBODY})
        state = w.door.state()
        equal("state", ("matches", False), (state["active"], state["locked"]))
        true("says how to start it", any("start" in s.get("command", "") for s in state["next"]), state["next"])

    with t.case("somebody changes the unlocked rules: state says differs; the service takes them back"):
        r = nft(w, "insert", "rule", "inet", "recfirewall", "input", "tcp", "dport", "8097", "accept")
        true("changed past the file", r["code"] == 0, r)
        state = w.door.state()
        equal("state", "differs", state["active"])
        contains("says why", "past", state["reason"])
        w.start()
        w.expect("the file again", {"8096/tcp": HOME, "8097/tcp": NOBODY})
        equal("locked again", ("matches", True), (w.door.state()["active"], w.door.state()["locked"]))

    with t.case("a change starts a service that does not run"):
        w.stop("kill")
        w.open("8098/tcp", "private")
        state = w.door.state()
        equal("locked", ("matches", True), (state["active"], state["locked"]))
        w.expect("open", {"8098/tcp": HOME})
        true("and root cannot wipe it", nft(w, "delete", "table", "inet", "recfirewall")["code"] != 0)

    with t.case("a second service does not start beside the first"):
        r = w.here.ask("run", argv=["env", *[f"{n}={v}" for n, v in w.env.items()], w.binary, "hold"])
        true("refused", r["code"] != 0, r)
        contains("says why", "already runs", r["err"])
