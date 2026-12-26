"""firewalld's own engine, without its D-Bus service: the host has no program
that could give it a bus of its own. It reads /etc/firewalld (a copy of ours,
mounted over it), writes its nftables rules into the network it runs in, and
ends; the rules stay.

    firewalld_engine.py load          load, and say how long reading rules took
    firewalld_engine.py bench PORT    load, then time looking and opening PORT
"""

import json
import sys
import time

from firewall.core.fw import Firewall
from gi.repository import GLib

fw = Firewall()
fw.start()
if fw._state != "RUNNING":
    sys.exit(f"firewalld did not start: {fw._state}")
# The entries of its address sets are added when its main loop is idle.
while GLib.MainContext.default().iteration(False):
    pass
answer = {}
if sys.argv[1] == "bench":
    start = time.monotonic()
    zone = fw.get_default_zone()
    json.dumps([fw.zone.list_ports(zone), fw.zone.list_rules(zone), fw.zone.list_services(zone), fw.ipset.get_ipsets()], default=str)
    answer["state"] = time.monotonic() - start
    start = time.monotonic()
    fw.zone.add_port(zone, sys.argv[2], "tcp")
    answer["change"] = time.monotonic() - start
print(json.dumps(answer))
