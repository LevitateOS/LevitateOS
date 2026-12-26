"""The computer under test, the devices around it, and the two doors to it.

Everything here runs inside `unshare -Urnm -pf`: this process is root of a
user namespace, with a network and mounts of its own. run.py starts it so.

    home      192.168.50.2 and .3, fd00:50::2 and ::3     a private network
    stranger  203.0.113.9, 2001:db8:99::9                 a public address

The computer under test is 192.168.50.1, fd00:50::1, 203.0.113.1 and
2001:db8:99::1. A device is a network namespace with a small helper in it
(`world.py agent`) that runs commands, serves ports and connects.
"""

import contextlib
import ctypes
import json
import os
import shlex
import socket
import struct
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
WORK = "/run/w"  # a tmpfs of our own
FAR = "203.0.113.9"
#: Runs a program as an account without any rights, in the same network.
ACCOUNT = ["unshare", "--user", "--map-user=1000", "--map-group=1000"]

# ------------------------------------------------------------ inside a network


def family(address):
    return socket.AF_INET6 if ":" in address else socket.AF_INET


def sockaddr(address, port):
    """An address as the socket calls take it; `fe80::1%eth0` names the link."""
    host, _, link = address.partition("%")
    if family(address) == socket.AF_INET:
        return (host, port)
    return (host, port, 0, socket.if_nametoindex(link) if link else 0)


IP_PKTINFO = 8


def answer_from(about):
    """The address a datagram was sent to, as the one to answer from. A group
    is none: the kernel then chooses."""
    for level, kind, data in about:
        if level == socket.IPPROTO_IP and kind == IP_PKTINFO:
            _, _, to = struct.unpack("@i4s4s", data)
            if not 224 <= to[0] < 240:
                return [(level, kind, struct.pack("@i4s4s", 0, to, bytes(4)))]
        if level == socket.IPPROTO_IPV6 and kind == socket.IPV6_PKTINFO:
            if data[0] != 0xFF:
                return [(level, kind, data)]
    return []


class Servers:
    """TCP and UDP servers on IPv4 and IPv6 that answer whoever reaches them."""

    def __init__(self):
        self.sockets = {}
        self.heard = []  # (proto, port, sender)

    def start(self, proto, port, v4=True, v6=True, address=None, only=1):
        kinds = []
        if address:
            kinds.append((family(address), address))
        else:
            if v4:
                kinds.append((socket.AF_INET, "0.0.0.0"))
            if v6:
                kinds.append((socket.AF_INET6, "::"))
        for fam, host in kinds:
            key = (proto, port, fam)
            if key in self.sockets:
                continue
            kind = socket.SOCK_STREAM if proto == "tcp" else socket.SOCK_DGRAM
            s = socket.socket(fam, kind)
            s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            if fam == socket.AF_INET6:
                s.setsockopt(socket.IPPROTO_IPV6, socket.IPV6_V6ONLY, only)
            if proto == "udp":
                # To answer from the address that was asked.
                if fam == socket.AF_INET:
                    s.setsockopt(socket.IPPROTO_IP, IP_PKTINFO, 1)
                else:
                    s.setsockopt(socket.IPPROTO_IPV6, socket.IPV6_RECVPKTINFO, 1)
            s.bind((host, port))
            if proto == "tcp":
                s.listen(128)
            self.sockets[key] = s
            serve = self._tcp if proto == "tcp" else self._udp
            threading.Thread(target=serve, args=(s, port), daemon=True).start()

    def join(self, port, group, interface_address):
        """Also take what is sent to a multicast group on one interface."""
        fam = family(group)
        s = self.sockets[("udp", port, fam)]
        if fam == socket.AF_INET:
            what = socket.inet_aton(group) + socket.inet_aton(interface_address)
            s.setsockopt(socket.IPPROTO_IP, socket.IP_ADD_MEMBERSHIP, what)
        else:
            index = struct.pack("@I", socket.if_nametoindex(interface_address))
            s.setsockopt(
                socket.IPPROTO_IPV6,
                socket.IPV6_JOIN_GROUP,
                socket.inet_pton(fam, group) + index,
            )

    def _tcp(self, s, port):
        while True:
            try:
                connection, peer = s.accept()
            except OSError:
                return
            self.heard.append(("tcp", port, peer[0]))
            threading.Thread(target=self._echo, args=(connection,), daemon=True).start()

    @staticmethod
    def _echo(connection):
        with connection:
            try:
                connection.sendall(b"hello")
                while data := connection.recv(100):
                    connection.sendall(data)
            except OSError:
                pass

    def _udp(self, s, port):
        while True:
            try:
                data, about, _, peer = s.recvmsg(2000, 100)
                self.heard.append(("udp", port, peer[0]))
                s.sendmsg([b"hello"], answer_from(about), 0, peer)
            except OSError:
                if s.fileno() < 0:
                    return


def connect(proto, src, dst, port, wait=1.0):
    """`in`: a server answered. `refused`: told no at once. `silent`: nothing."""
    kind = socket.SOCK_STREAM if proto == "tcp" else socket.SOCK_DGRAM
    with socket.socket(family(dst), kind) as s:
        s.settimeout(wait)
        try:
            if src:
                s.bind(sockaddr(src, 0))
            multicast = dst.startswith(("224.", "ff"))
            if multicast and family(dst) == socket.AF_INET:
                s.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_IF, socket.inet_aton(src))
            if proto == "tcp":
                s.connect(sockaddr(dst, port))
                return "in" if s.recv(5) == b"hello" else "silent"
            if multicast:
                s.sendto(b"?", sockaddr(dst, port))
            else:
                s.connect(sockaddr(dst, port))
                s.send(b"?")
            return "in" if s.recv(5) == b"hello" else "silent"
        except TimeoutError:
            return "silent"
        except OSError:
            return "refused"


class Network:
    """What the helper of a device can be asked, and the computer under test too."""

    def __init__(self):
        self.servers = Servers()
        self.held = {}

    def do(self, ask):
        verb = ask["verb"]
        if verb == "run":
            r = subprocess.run(
                ask["argv"], capture_output=True, text=True, timeout=30, input=ask.get("input")
            )
            return {"code": r.returncode, "out": r.stdout, "err": r.stderr}
        if verb == "serve":
            self.servers.start(**ask["what"])
            return True
        if verb == "join":
            self.servers.join(*ask["what"])
            return True
        if verb == "name":
            name_process(ask["name"])
            return True
        if verb == "hammer":  # keep trying while something else happens
            seen = [set() for _ in ask["probes"]]
            tries = 0
            end = time.monotonic() + ask["seconds"]
            while time.monotonic() < end:
                for results, probe in zip(seen, ask["probes"]):
                    results.add(connect(*probe))
                tries += 1
                time.sleep(0.002)
            return {"seen": [sorted(s) for s in seen], "tries": tries}
        if verb == "heard":
            return self.servers.heard
        if verb == "connect":
            with ThreadPoolExecutor(32) as pool:
                return list(pool.map(lambda probe: connect(*probe), ask["probes"]))
        if verb == "hold":  # a connection that stays
            s = socket.socket(family(ask["dst"]), socket.SOCK_STREAM)
            s.settimeout(2)
            s.connect((ask["dst"], ask["port"]))
            s.recv(5)
            self.held[ask["name"]] = s
            return True
        if verb == "say":  # over a held connection
            s = self.held[ask["name"]]
            try:
                s.sendall(b"still")
                return s.recv(5) == b"still"
            except OSError:
                return False
        if verb == "datagram":  # one packet, no answer expected
            with socket.socket(family(ask["dst"]), socket.SOCK_DGRAM) as s:
                try:
                    if ask.get("src"):
                        s.bind(sockaddr(ask["src"], ask.get("sport", 0)))
                    s.sendto(b"?", sockaddr(ask["dst"], ask["port"]))
                except OSError as error:
                    return str(error)
            return True
        raise ValueError(verb)


def agent():
    """The helper in a device's namespace: one JSON question a line."""
    network = Network()
    print("ready", flush=True)
    for line in sys.stdin:
        try:
            answer = {"ok": network.do(json.loads(line))}
        except Exception as error:  # the asker decides what it means
            answer = {"error": f"{type(error).__name__}: {error}"}
        print(json.dumps(answer), flush=True)


class Device:
    """A helper process: in a network of its own, or a program on the computer."""

    def __init__(self, name, own_network=True):
        self.name = name
        self.process = subprocess.Popen(
            [*(["unshare", "-n"] if own_network else []), sys.executable, "-I", __file__, "agent"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
        )
        assert self.process.stdout.readline().strip() == "ready", "a device did not start"
        self.lock = threading.Lock()

    def ask(self, verb, **more):
        with self.lock:
            self.process.stdin.write(json.dumps({"verb": verb, **more}) + "\n")
            self.process.stdin.flush()
            answer = json.loads(self.process.stdout.readline())
        if "error" in answer:
            raise RuntimeError(f"{self.name}: {answer['error']}")
        return answer["ok"]

    def do(self, what):
        return self.ask(**what)

    def run(self, command):
        r = self.ask("run", argv=shlex.split(command))
        if r["code"]:
            raise RuntimeError(f"{self.name}: {command}: {r['err']}")
        return r["out"]


def run(command, check=True, timeout=60, **more):
    r = subprocess.run(
        shlex.split(command) if isinstance(command, str) else command,
        capture_output=True,
        text=True,
        timeout=timeout,
        **more,
    )
    if check and r.returncode:
        raise RuntimeError(f"{command}: {r.stderr or r.stdout}")
    return r


def settings(interface="all"):
    """No wait for IPv6 duplicate address detection."""
    for name in ("all", "default") if interface == "all" else (interface,):
        with open(f"/proc/sys/net/ipv6/conf/{name}/accept_dad", "w") as file:
            file.write("0")


def name_process(name):
    """What `state` calls the program that listens: the name of this process."""
    ctypes.CDLL(None).prctl(15, name.encode()[:15], 0, 0, 0)
    with open("/proc/self/comm", "w") as file:
        file.write(name)


# ---------------------------------------------------------------------- cases


class Failed(Exception):
    pass


class Skipped(Exception):
    pass


class Report:
    def __init__(self, group):
        self.group = group
        self.only = None

    @contextlib.contextmanager
    def case(self, name):
        start = time.monotonic()
        try:
            yield
        except Skipped as why:
            print(f"SKIPPED {self.group}: {name}\n        {why}", flush=True)
        except Failed as failed:
            print(f"FAIL    {self.group}: {name}\n{failed}", flush=True)
        except Exception as error:
            print(f"FAIL    {self.group}: {name}\n        {type(error).__name__}: {error}", flush=True)
        else:
            took = time.monotonic() - start
            print(f"PASS    {self.group}: {name} ({took:.1f}s)", flush=True)


def fail(what, expected, seen):
    raise Failed(f"        {what}\n        expected: {expected}\n        seen:     {seen}")


def equal(what, expected, seen):
    if expected != seen:
        fail(what, expected, seen)


def true(what, value, seen=None):
    if not value:
        fail(what, "true", value if seen is None else seen)


def contains(what, part, text):
    if part not in str(text):
        fail(what, f"something with {part!r}", text)


# ------------------------------------------------------------------ the world


class Cli:
    """The command. Every answer is (failed, the JSON)."""

    name = "command"

    def __init__(self, world):
        self.world = world

    def _run(self, args, env=None):
        r = subprocess.run(
            [self.world.binary, *args, "--json"],
            capture_output=True,
            text=True,
            timeout=60,
            env=env or self.world.env,
        )
        try:
            answer = json.loads(r.stdout)
        except ValueError:
            raise RuntimeError(f"recfirewall {' '.join(args)}: no JSON: {r.stdout!r} {r.stderr!r}")
        equal(f"the exit code of {args[0]}", 1 if "error" in answer else 0, r.returncode)
        return answer

    def state(self):
        return self._run(["state"])

    def change(self, action=None, port=None, source=None, why=None, preview=False, by=None):
        args = ["change", *[a for a in (action, port) if a is not None]]
        if source is not None:
            args.append("--from=" + (",".join(source) if isinstance(source, list) else source))
        if why is not None:
            args.append("--why=" + why)
        if preview:
            args.append("--preview")
        if by is not None:
            args.append("--by=" + by)
        return self._run(args)

    def check(self, port=None, source=None):
        args = ["check", *([port] if port is not None else [])]
        if source is not None:
            args.append("--from=" + source)
        return self._run(args)


class Mcp:
    """The same through recmcp's three tools, over stdio.

    recmcp serves an agent's own account and never root, so it runs as one
    without rights: it looks, previews and says what is wrong with a change.
    A change that is carried out needs a grant and root's helper, which a
    namespace cannot give.
    """

    name = "MCP"

    def __init__(self, world, binary):
        env = dict(world.env)
        env.update(HOME=WORK, XDG_RUNTIME_DIR=WORK, RECMCP_RECFIREWALL=world.binary)
        passed = [part for name in env if name.startswith("RECFIREWALL_") for part in ("--pass-env", name)]
        self.process = subprocess.Popen(
            [*ACCOUNT, binary, "--dev", "--host-asks", *passed],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
            env=env,
        )
        self.number = 0
        self._request(
            "initialize",
            {"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "recfirewall-tests", "version": "0"}},
        )
        self._send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def _send(self, message):
        self.process.stdin.write(json.dumps(message) + "\n")
        self.process.stdin.flush()

    def _request(self, method, params):
        self.number += 1
        self._send({"jsonrpc": "2.0", "id": self.number, "method": method, "params": params})
        timer = threading.Timer(100, self.process.kill)
        timer.start()
        try:
            while line := self.process.stdout.readline():
                message = json.loads(line)
                if message.get("id") == self.number and "method" not in message:
                    if "error" in message:
                        raise RuntimeError(f"recmcp: {message['error']}")
                    return message["result"]
        finally:
            timer.cancel()
        raise RuntimeError("recmcp ended without an answer")

    def tools(self):
        return [tool["name"] for tool in self._request("tools/list", {})["tools"]]

    def _call(self, tool, arguments):
        """recfirewall's answer as recmcp passes it on. Its `message` is
        recmcp's own words for the whole answer."""
        result = self._request("tools/call", {"name": tool, "arguments": arguments})
        answer = result.get("structuredContent")
        if answer is None:
            raise RuntimeError(f"{tool}: no structured answer: {result}")
        return answer

    def state(self):
        return self._call("firewall_state", {})

    def change(self, action=None, port=None, source=None, why=None, preview=False, by=None):
        arguments = {"action": action, "port": port, "from": source, "why": why}
        arguments = {name: value for name, value in arguments.items() if value is not None}
        if preview:
            arguments["preview"] = True
        return self._call("firewall_change", arguments)

    def check(self, port=None, source=None):
        arguments = {"port": port, "from": source}
        return self._call("firewall_check", {n: v for n, v in arguments.items() if v is not None})


class World:
    def __init__(self, binary, recmcp=None):
        self.binary = binary
        # Never touch the network or the mounts of the computer itself.
        with open("/proc/self/uid_map") as file:
            if file.read().split() == ["0", "0", "4294967295"] or os.getpid() != 1:
                raise RuntimeError("not inside namespaces of its own: start it with run.py")
        run("mount -t tmpfs recfirewall-tests /run")
        for folder in (WORK, f"{WORK}/lib", f"{WORK}/run", f"{WORK}/firewalld"):
            os.makedirs(folder)
        run("ip link set lo up")
        settings()
        # A refusal of UDP is an ICMP error, of which the kernel sends only so
        # many; a test asks for more.
        for limit in ("ipv4/icmp_ratelimit", "ipv6/icmp/ratelimit"):
            with open(f"/proc/sys/net/{limit}", "w") as file:
                file.write("0")
        self.config = f"{WORK}/recfirewall.toml"
        self.env = {
            "PATH": "/usr/sbin:/usr/bin:/sbin:/bin",
            "RECFIREWALL_CONFIG": self.config,
            "RECFIREWALL_STATE_DIR": f"{WORK}/lib",
            "RECFIREWALL_RUN_DIR": f"{WORK}/run",
            "RECFIREWALL_FIREWALLD_ETC": f"{WORK}/firewalld/etc",
            "RECFIREWALL_START_SERVICE": f"{WORK}/start-service",
        }
        exports = "".join(f"export {n}={shlex.quote(v)}\n" for n, v in self.env.items())
        with open(f"{WORK}/start-service", "w") as file:
            file.write(f"#!/bin/sh\n{exports}{shlex.quote(binary)} hold >>{WORK}/hold.log 2>&1 &\n")
        os.chmod(f"{WORK}/start-service", 0o755)
        # The program that listens on the computer under test.
        self.here = Device("here", own_network=False)
        self.here.ask("name", name="jellyfin")
        self.home = self.device(
            "home", "home0", ["192.168.50.1/24", "fd00:50::1/64"],
            ["192.168.50.2/24", "192.168.50.3/24", "fd00:50::2/64", "fd00:50::3/64"],
        )
        self.stranger = self.device(
            "stranger", "pub0", ["203.0.113.1/24", "2001:db8:99::1/64"],
            ["203.0.113.9/24", "2001:db8:99::9/64"],
        )
        self.service = None
        self.cli = Cli(self)
        # Every change goes through here. The MCP door cannot carry one out
        # in a namespace; the group `mcp` holds it against this one.
        self.door = self.cli
        self.recmcp = recmcp

    def device(self, name, interface, ours, theirs, bridge=None, gateway=True):
        """A namespace with a cable to this computer, or to a bridge on it."""
        device = Device(name)
        cable = interface if bridge is None else f"{name}0"
        run(f"ip link add {cable} type veth peer name eth0 netns {device.process.pid}")
        if bridge:
            run(f"ip link set {cable} master {bridge} up")
        else:
            run(f"ip link set {cable} up")
            for address in ours:
                run(f"ip addr add {address} dev {cable}" + (" nodad" if ":" in address else ""))
        for command in ("sysctl -qw net.ipv6.conf.all.accept_dad=0 net.ipv6.conf.eth0.accept_dad=0",
                        "ip link set lo up", "ip link set eth0 up"):
            device.run(command)
        for address in theirs:
            device.run(f"ip addr add {address} dev eth0" + (" nodad" if ":" in address else ""))
        if gateway:
            for address in ours:
                host = address.split("/")[0]
                device.run(f"ip {'-6' if ':' in host else '-4'} route add default via {host}")
        return device

    def write_file(self, text, path=None):
        with open(path or self.config, "w", encoding="utf-8") as file:
            file.write(text)

    def read_file(self, path=None):
        with open(path or self.config, "rb") as file:
            return file.read().decode("utf-8", "replace")

    def openings(self, *openings):
        """A file with these (port, from, why) entries."""
        text = ""
        for port, source, *why in openings:
            text += f'[[open]]\nport = "{port}"\nfrom = {json.dumps(source)}\nwhy = "{why[0] if why else "A test"}"\n\n'
        self.write_file(text)

    # ----------------------------------------------------------- the service

    def start(self):
        """`recfirewall hold`, and wait until it has said how its load went."""
        report = f"{WORK}/run/service.json"
        with contextlib.suppress(FileNotFoundError):
            os.unlink(report)
        log = open(f"{WORK}/hold.log", "a")
        self.service = subprocess.Popen(
            [self.binary, "hold"], env=self.env, stdout=log, stderr=log
        )
        end = time.monotonic() + 30
        while not os.path.exists(report):
            if self.service.poll() is not None or time.monotonic() > end:
                raise RuntimeError(f"the service did not start: {self.log()}")
            time.sleep(0.01)

    def stop(self, how="terminate"):
        if self.service:
            getattr(self.service, how)()
            self.service.wait(timeout=20)
            self.service = None

    def reboot(self):
        """What a restart of the computer does to the rules: gone, then loaded."""
        self.stop()
        run("nft flush ruleset")
        self.start()

    def log(self):
        with contextlib.suppress(FileNotFoundError):
            return self.read_file(f"{WORK}/hold.log")
        return ""

    def load(self):
        return self.cli._run(["load"])

    def open(self, port, source, why="A test"):
        answer = self.door.change("open", port, source, why)
        true(f"open {port} from {source}", "error" not in answer, answer)
        return answer

    def close(self, port):
        answer = self.door.change("close", port)
        true(f"close {port}", "error" not in answer, answer)
        return answer

    # ----------------------------------------------------------- connections

    #: Who tries: name -> (device, its address, the address it connects to).
    ROUTES = {
        "home4": ("home", "192.168.50.2", "192.168.50.1"),
        "home6": ("home", "fd00:50::2", "fd00:50::1"),
        "other4": ("home", "192.168.50.3", "192.168.50.1"),
        "other6": ("home", "fd00:50::3", "fd00:50::1"),
        "far4": ("stranger", "203.0.113.9", "203.0.113.1"),
        "far6": ("stranger", "2001:db8:99::9", "2001:db8:99::1"),
    }
    DEFAULT = ("home4", "home6", "far4", "far6")

    def serve(self, *ports, **how):
        for port in ports:
            number, proto = port.split("/")
            self.here.do({"verb": "serve", "what": {"proto": proto, "port": int(number), **how}})

    def reach(self, ports, who=DEFAULT, wait=1.0):
        """{port: {who: in|refused|silent}}, all tried at once."""
        todo = {}
        for port in ports:
            number, proto = port.split("/")
            for name in who:
                device, src, dst = self.ROUTES[name]
                todo.setdefault(device, []).append(((port, name), (proto, src, dst, int(number), wait)))
        result = {port: {} for port in ports}

        def ask(item):
            device, probes = item
            answers = getattr(self, device).ask("connect", probes=[p for _, p in probes])
            for ((port, name), _), answer in zip(probes, answers):
                result[port][name] = answer

        with ThreadPoolExecutor(2) as pool:
            list(pool.map(ask, todo.items()))
        return result

    def expect(self, what, expected, who=DEFAULT):
        """`expected`: {port: the names that get in}. All others are refused."""
        self.serve(*expected)
        seen = self.reach(list(expected), who)
        want = {p: {n: "in" if n in names else "refused" for n in who} for p, names in expected.items()}
        # TCP is refused with an answer. For UDP that answer is an ICMP error,
        # which the kernel may hold back: no answer is a refusal too.
        for port in expected:
            if port.endswith("/udp"):
                seen[port] = {n: "refused" if s == "silent" else s for n, s in seen[port].items()}
        wrong = {p: seen[p] for p in expected if seen[p] != want[p]}
        if wrong:
            fail(what, {p: want[p] for p in wrong}, wrong)


EVERY = {"home4", "home6", "far4", "far6"}
HOME = {"home4", "home6"}
NOBODY = set()


if __name__ == "__main__":
    if sys.argv[1:] == ["agent"]:
        agent()
