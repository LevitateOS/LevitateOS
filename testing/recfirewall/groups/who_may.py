"""Who may. Without root: reading works, changing is refused. polkit, sudo, the
desktop's password and an AI in a mark are for the virtual machines.
firewalld: integration/dbus, dbus_auth_uid (the polkit ones: see README)."""

import json
import os
import subprocess

from world import ACCOUNT, WORK, contains, equal, true


def account(w, *args):
    """As an account without any rights, in the same network."""
    r = subprocess.run([*ACCOUNT, w.binary, *args, "--json"],
                       capture_output=True, text=True, env=w.env, timeout=60)
    return r.returncode, json.loads(r.stdout)


def run(w, t):
    w.openings(("8096/tcp", "private"))
    w.start()
    os.chmod(WORK, 0o755)

    with t.case("reading works, and says what was not looked at"):
        code, state = account(w, "state")
        equal("exit", 0, code)
        equal("what is not known", ("unknown", None, None, None),
              (state["active"], state["locked"], state["other_rules"], state["refused_lately"]))
        equal("openings", ["8096/tcp"], [o["port"] for o in state["open"]])
        contains("why", "administrator", state["reason"])
        code, a = account(w, "check", "8096/tcp")
        equal("check", (0, None), (code, a["refused_lately"]))

    with t.case("changing and loading are refused, previewing works"):
        before = w.read_file()
        for args in (("change", "open", "80/tcp", "--from=anywhere", "--why=x"), ("change", "close", "8096/tcp"), ("load",)):
            code, a = account(w, *args)
            equal(f"{args}", (1, "needs_root"), (code, a["error"]["kind"]))
        equal("the file", before, w.read_file())
        code, a = account(w, "change", "open", "80/tcp", "--from=anywhere", "--why=x", "--preview")
        equal("preview", (0, True), (code, a["changed"]))
        r = subprocess.run([*ACCOUNT, w.binary, "hold"],
                           capture_output=True, text=True, env=w.env, timeout=60)
        true("hold is refused", r.returncode != 0 and "administrator" in r.stderr, r.stderr)
