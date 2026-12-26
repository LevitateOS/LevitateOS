"""Networks come and go. firewalld: integration/networkmanager, rhbz1773809,
rhbz1928860, gh976, rhel-5802, cli zone interfaces. Real cables, WiFi and VPNs
are for the virtual machines; here interfaces appear, are renamed and go."""

from world import HOME, NOBODY, equal


def run(w, t):
    w.openings(("8096/tcp", "private"), ("8097/tcp", "anywhere"))
    w.start()

    def expect(what):
        w.ROUTES["vpn4"] = ("vpn", "10.9.0.2", "10.9.0.1")
        w.ROUTES["vpn6"] = ("vpn", "fd00:9::2", "fd00:9::1")
        w.expect(what, {"8096/tcp": {"vpn4", "vpn6", *HOME}, "8097/tcp": {"vpn4", "vpn6", *HOME, "far4", "far6"},
                        "8098/tcp": NOBODY}, who=("vpn4", "vpn6", "home4", "home6", "far4", "far6"))

    with t.case("an interface that appears after the load follows the same rules"):
        w.vpn = w.device("vpn", "wg0", ["10.9.0.1/24", "fd00:9::1/64"], ["10.9.0.2/24", "fd00:9::2/64"])
        expect("new interface")

    with t.case("a renamed interface changes nothing"):
        for argv in ("ip link set wg0 down", "ip link set wg0 name office0", "ip link set office0 up",
                     "ip addr replace 10.9.0.1/24 dev office0", "ip -6 addr replace fd00:9::1/64 dev office0 nodad"):
            w.here.ask("run", argv=argv.split())
        w.vpn.run("ip route replace default via 10.9.0.1")
        w.vpn.run("ip -6 route replace default via fd00:9::1")
        expect("renamed")

    with t.case("an interface without an address, and one that goes, change nothing"):
        w.here.ask("run", argv="ip link add idle0 type dummy".split())
        w.here.ask("run", argv="ip link set idle0 up".split())
        expect("with an idle one")
        w.here.ask("run", argv="ip link del idle0".split())
        w.here.ask("run", argv="ip link del office0".split())
        w.expect("after they went", {"8096/tcp": HOME, "8097/tcp": {*HOME, "far4", "far6"}})
        state = w.door.state()
        equal("state", ("matches", True), (state["active"], state["locked"]))
