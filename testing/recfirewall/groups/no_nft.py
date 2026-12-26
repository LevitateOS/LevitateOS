"""`nft` is missing or fails. firewalld: integration/failsafe,
failsafe_missing_iptables."""

import os

from world import HOME, NOBODY, WORK, contains, equal, true


def run(w, t):
    w.openings(("8096/tcp", "private"))
    failing = f"{WORK}/nft-fails"
    with open(failing, "w") as file:
        file.write("#!/bin/sh\necho 'Error: it is broken' >&2\nexit 1\n")
    switch = f"{WORK}/broken"
    # Fails to load in the network of the computer only, not in the empty one
    # that the rules are tried in.
    half = f"{WORK}/nft-switch"
    with open(half, "w") as file:
        file.write(f'#!/bin/sh\nif [ -e {switch} ] && [ "$1" = -f ] && ip link show home0 >/dev/null 2>&1; then echo "Error: no more" >&2; exit 1; fi\nexec /usr/sbin/nft "$@"\n')
    for path in (failing, half):
        os.chmod(path, 0o755)

    w.start()
    for name, program in (("missing", f"{WORK}/no-such-nft"), ("failing", failing)):
        with t.case(f"nft {name}: state says it does not know, and why; change is an error"):
            env = dict(w.env, RECFIREWALL_NFT=program)
            state = w.cli._run(["state"], env=env)
            true("active is unknown or missing", state["active"] in ("unknown", "missing"), state["active"])
            true("a reason", state.get("reason"), state)
            true("never that all is well", "match the file" not in state["message"], state["message"])
            before = w.read_file()
            a = w.cli._run(["change", "open", "80/tcp", "--from=anywhere", "--why=x"], env=env)
            true("an error", a.get("error", {}).get("kind") in ("nft", "service", "not_loaded"), a)
            equal("the file is what it was", before, w.read_file())

    w.stop()
    w.env["RECFIREWALL_NFT"] = half
    w.start()
    with t.case("rules that do not load: the file goes back, the old rules hold"):
        before = w.read_file()
        open(switch, "w").close()
        a = w.door.change("open", "80/tcp", "anywhere", "x")
        equal("kind", "not_loaded", a.get("error", {}).get("kind"))
        contains("says why", "no more", a["error"]["message"])
        equal("the file is what it was", before, w.read_file())
        w.expect("old rules", {"8096/tcp": HOME, "80/tcp": NOBODY})
        os.unlink(switch)
        w.open("80/tcp", "anywhere")

    with t.case("no rules loaded: state says missing"):
        w.stop()
        w.here.do({"verb": "run", "argv": ["nft", "flush", "ruleset"]})
        state = w.cli.state()
        equal("active", "missing", state["active"])
        contains("says that all can be reached", "can be reached", state["message"])
