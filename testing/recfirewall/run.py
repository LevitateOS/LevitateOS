#!/usr/bin/env python3
"""recfirewall's tests in network namespaces. See README.md beside this file.

    testing/recfirewall/run.py [--recfirewall PATH] [--recmcp PATH] [GROUP...]
"""

import argparse
import importlib
import os
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor, as_completed

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
# Groups at once, and the longest one group may take.
AT_ONCE = 4
LIMIT = 150


def groups():
    names = sorted(n[:-3] for n in os.listdir(f"{HERE}/groups") if n.endswith(".py"))
    return [n for n in names if not n.startswith("_")]


def built():
    subprocess.run(["cargo", "build", "-q", "-p", "recfirewall"], cwd=ROOT, check=True, timeout=1800)
    target = os.environ.get("CARGO_TARGET_DIR", f"{ROOT}/target")
    return f"{target}/debug/recfirewall"


def inside(group, binary, recmcp):
    """In the namespaces: build the world and run one group in it."""
    sys.path.insert(0, HERE)
    import world

    module = importlib.import_module(f"groups.{group}")
    w = world.World(binary, recmcp)
    module.run(w, world.Report(group))
    sys.stdout.flush()
    # The end of this process ends everything in the namespaces.
    os._exit(0)


def one(group, binary, recmcp):
    command = [
        "timeout", "-k", "10", str(LIMIT),
        "unshare", "-Urnm", "-pf", "--kill-child", "--mount-proc",
        sys.executable, "-I", f"{HERE}/run.py", "--inside", group, "--recfirewall", binary,
    ]
    if recmcp:
        command += ["--recmcp", recmcp]
    start = time.monotonic()
    r = subprocess.run(command, stdin=subprocess.DEVNULL, capture_output=True, text=True)
    out = r.stdout
    if r.returncode:
        why = "took too long" if r.returncode == 124 else f"ended with {r.returncode}"
        out += f"FAIL    {group}: the group {why}\n        {r.stderr.strip()[-2000:]}\n"
    return group, out, time.monotonic() - start


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("group", nargs="*", help=" ".join(groups()))
    parser.add_argument("--recfirewall", help="the program to test (default: build it)")
    parser.add_argument("--recmcp", help="a recmcp built with --features system, for the group mcp")
    parser.add_argument("--inside", help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.inside:
        inside(args.inside, args.recfirewall, args.recmcp)
    unknown = set(args.group) - set(groups())
    if unknown:
        parser.error(f"no group {', '.join(sorted(unknown))}; there are: {', '.join(groups())}")
    binary = os.path.abspath(args.recfirewall or built())
    recmcp = args.recmcp and os.path.abspath(args.recmcp)
    print(f"recfirewall: {binary}\nrecmcp: {recmcp or 'none given, the group mcp is skipped'}\n", flush=True)

    chosen = args.group or groups()
    counts = {"PASS": 0, "FAIL": 0, "SKIPPED": 0}
    start = time.monotonic()
    with ThreadPoolExecutor(AT_ONCE) as pool:
        for done in as_completed([pool.submit(one, g, binary, recmcp) for g in chosen]):
            group, out, took = done.result()
            print(out + f"        -- {group} done in {took:.1f}s", flush=True)
            for line in out.splitlines():
                word = line.split(" ", 1)[0]
                if word in counts:
                    counts[word] += 1
    print(
        f"\n{counts['PASS']} passed, {counts['FAIL']} failed, {counts['SKIPPED']} skipped"
        f" in {time.monotonic() - start:.0f}s"
    )
    sys.exit(1 if counts["FAIL"] or not counts["PASS"] else 0)


if __name__ == "__main__":
    main()
