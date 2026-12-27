# recfirewall: a firewall your AI can manage

Status: **approved 2026-12-26, being written.** All decisions are made
(section 12). The nftables behaviour marked *(tried)* was tried on
2026-12-26 in a throwaway network namespace with nftables 1.1.5; nothing was
tried on one of our systems.

## 1. What it is for

The person's AI runs this computer. It installs a media server and has to make
it reachable from the living room, and nothing more. For that it must be able to
ask three things and get a straight answer:

1. What can reach this computer now, and why?
2. Let this in, or stop letting it in.
3. This device cannot connect. Is it the firewall?

recfirewall replaces firewalld on LevitateOS, EmberOS and AcornOS. The
operations for the AI are designed first. The command, the web console and the
desktop app use the same ones.

## 2. What is hard today

| Today | What it costs an AI |
|---|---|
| Zones: a port is open *in a zone*, and which zone counts depends on the network connection | It has to find the zone first. recmcp's `firewall` tool refuses when it cannot |
| Two sets of rules, running and permanent | Every change is made twice, and one half can fail |
| Our early rules (`recipes/firewall.rhai`) cover the time before firewalld is ready | A second place with rules, which has to match the first |
| No reason is kept with an open port | Nobody knows later whether 8096 may be closed |
| A refused connection leaves no trace (`LogDenied=off`) | "It does not work" cannot be told from "the firewall stopped it" |
| Reading the open ports can need more rights than the account has | recmcp then answers that it does not know |

firewalld is also a Python service that runs as root all the time and takes orders
over D-Bus.

## 3. The design in short

- **One file**, `/etc/recfirewall.toml`, says what may come in, from where and why.
- **One program**, `recfirewall`, turns it into nftables rules.
- **One small service** holds those rules, so that no other program can change or
  wipe them. It sleeps, and nobody can connect to it (section 7, "The lock").
- **Three operations**: `state`, `change`, `check`. recmcp offers them as three
  tools.
- **No zones, and no running versus permanent.** What the file says is what
  holds, now and after a restart.
- **It guards what comes in.** What this computer sends out is not limited, as today.

nftables itself, the kernel's firewall and its `nft` program, stays upstream.

## 4. The file

```toml
# What may reach this computer. Everything not listed here is refused.
# After an edit by hand: sudo recfirewall load

[[open]]
port = "22/tcp"
from = "anywhere"
why = "Sign in over SSH"

[[open]]
port = "5353/udp"
from = "multicast"
why = "Find printers and other devices (mDNS)"

[[open]]
port = "8096/tcp"
from = "private"
why = "Jellyfin for the television"
by = "agent"
since = "2026-12-26"
```

The first two entries are the shipped file. They let in what the public zone
lets in now; the DHCPv6 replies it also lets in are in the fixed rules (section 7).

| Field | Values |
|---|---|
| `port` | `8096/tcp`, `53/udp`, or a range, `6000-6010/tcp` |
| `from` | `anywhere`; `private`; `multicast` (only for discovery, as mDNS); or a list of addresses, `["192.168.1.20", "10.8.0.0/24"]` |
| `why` | One line in plain words. Required |
| `by`, `since` | Written by the program: `person` or `agent`, and the date. Information only; they decide nothing |

`private` means the address ranges that are never on the internet
(`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `169.254.0.0/16`, `fc00::/7`,
`fe80::/10`). Two limits, which the tools say too:

- It is not "at home". A café's WiFi has private addresses as well.
- A device at home that connects with its public IPv6 address is not in it. Most
  programs then try IPv4, which works.

An unknown field, a wrong port or a missing `why` is an error that names the
line. Nothing is loaded then, and the rules that hold stay.

There are no names for services, as firewalld's `https`. An AI knows the port,
and a number means the same to everybody.

## 5. The three operations

They are commands with JSON answers, `recfirewall state|change|check --json`.
recmcp passes them on as tools and decides nothing about them, as it does with
Recipe and recab.

### `firewall_state`

No arguments. It answers with everything at once:

```json
{
  "message": "3 openings. The active rules match the file. recweb listens on 9090/tcp and is closed to the network.",
  "active": "matches",
  "locked": true,
  "open": [
    {"port": "22/tcp", "from": "anywhere", "why": "Sign in over SSH", "listening": null},
    {"port": "8096/tcp", "from": "private", "why": "Jellyfin for the television", "listening": "jellyfin"}
  ],
  "listening_but_closed": [{"port": "9090/tcp", "program": "recweb"}],
  "other_rules": [],
  "refused_lately": [{"address": "192.168.1.20", "port": "8920/tcp", "times": 4}]
}
```

(`5353/udp` is left out of the example.)

- `active` is `matches`, `differs` (somebody changed the rules past the file),
  `missing` (no rules are loaded, so everything is open) or `unknown`, with the
  reason and the next step.
- `listening: null` shows an opening that nothing uses, which is a candidate to close.
- `listening_but_closed` is usually the answer to "I installed it and cannot
  reach it".
- `other_rules` are the tables of other programs, such as Podman's, with the
  ports they publish. Those are open **past this file** (section 8).

### `firewall_change`

| Argument | |
|---|---|
| `action` | `open` or `close` |
| `port` | as in the file |
| `from` | required for `open`. There is no default: a wrong guess is how a port ends up open to everyone |
| `why` | required for `open` |
| `preview` | `true` says what would change, and changes nothing |

The answer has `before`, `after` and `changed`. Opening what is open already is
no error: `changed` is `false`.

What it says without being asked, because an AI would otherwise find out late:

- Opening: whether a program listens on that port now, and which.
- Opening to `anywhere`: that every network this computer is in can reach it.
- Closing the SSH port: that nobody new can sign in over the network. A
  connection that is already there goes on *(tried)*, so an agent that closed its
  own way in can still open it again before it leaves.

Closing part of an opening (one port out of a range) is refused, with the
opening's name and the two calls that do it.

### `firewall_check`

`port`, and optionally `from`, the address of the device that cannot connect.
It answers one question, "can it connect, and if not, what stops it?", and stops
at the first thing that does:

1. No program listens on that port.
2. The program listens on this computer only (`127.0.0.1`), so no firewall
   change will help.
3. No opening covers this port, or none covers this address. The answer has the
   `firewall_change` call that would.
4. Another program's rules refuse it.
5. Nothing here stops it. Then the cause is outside this computer: another
   network, a router, a guest WiFi that keeps devices apart.

It also says whether that device was really refused in the last hour, how often,
and on which port. A device that tried and is not in the list never arrived.

It reads the rules and sends no packets, so point 5 says "nothing here stops
it" and never "it works".

### Errors

Every error has a `kind`, a sentence, and `next`: the call or command to go on
with. For example: `from` is missing → the values it takes, and what each means.

### The page for a person

One page, "Firewall", in the desktop app and in recweb. It asks the same three
commands and shows their answers in the same words. It has no rules, defaults or
warnings of its own, so a person and their AI never see two different firewalls.

From top to bottom:

| Part | From | What it shows |
|---|---|---|
| Status | `state`: `message`, `active`, `left_from_firewalld`, `next` | One sentence. When `active` is not `matches`: the reason. What was not taken over from firewalld, one line each, and the next step the answer gives |
| **Open** | `open` | One row for each opening: its reason first, then the port, from where, and the program that listens, or "Nothing uses this now". **Close...** |
| **Wants to be reached** | `listening_but_closed` | One row for each program that listens and is closed to the network. **Open...** with the port filled in |
| **Refused in the last hour** | `refused_lately` | The address, the port and how often. **Why?** fills in the check below |
| **Opened by other programs** | `other_rules` | The ports that Podman and others publish. To read only |
| **A device cannot connect** | `check` | A port and, if known, the device's address. The answer is the cause, in one sentence. When it is a missing opening: **Open...** |

A part with nothing in it is left out, except **Open** ("Nothing is open").

**Open...** asks for the port, from where, and why. From where is a choice with
nothing picked beforehand, because `from` has no default:

- Private addresses: "Devices on the network you are in, also in a café"
- Everyone: "Every network this computer is in, also the internet if it reaches you"
- Only these addresses: a field for them

`multicast` is not offered. An opening that has it is shown as "Discovery on the
network" and can be closed.

**Before a change** the page shows what `change` answers with `preview`, such as
that nobody new can sign in after SSH is closed, and then **Open it** or **Close
it**. In recweb this also says when the port is the one this page came in on.

**When it fails** the page shows the sentence and `next` from the error, with
"Copy for agent", as the other pages do.

**The password.**

- *On the desktop* the page reads as the person first, without asking for one.
  Whether the rules are really active, and what was refused, needs root: those
  parts then say "Not looked at yet", with **Look**. It works as the look for
  changes in Recab does: polkit keeps the password for a few minutes for `state`
  and `check`, and asks each time for `change`.
- *In recweb* reading uses administrator access when it is on, and a change needs
  it, as for everything else there. Without it the parts "Refused in the last
  hour" and "Opened by other programs" say "Not looked at: needs administrator
  access".

**Where it is.** Each system has it in one place: LevitateOS and AcornOS on the
desktop, EmberOS, which has no desktop, in recweb. No other system has recweb.

- *A desktop with two roots:* in the app that is now titled "Recab"
  (`tools/gui/recab`, earlier "System"), as a third entry beside "A and B" and
  "Settings of both".
- *A desktop with one root:* the same page in the Updater (`tools/gui/updater`),
  which such a computer has in place of Recab. The Updater is one page without a
  list of pages today. It gets the list that Recab has, with two entries,
  "Updates" and "Firewall", and still starts on "Updates".
- *Both launchers* get `firewall` as a keyword, so that a search in the menu
  finds the page's app.
- *recweb:* a page of its own. The firewall part of its Network page, with zones
  and services, goes; the connections stay there.

## 6. Who may do what

- **Reading:** everybody may read the file and what listens. Comparing with the
  kernel's rules and naming other people's programs needs root *(tried: an
  account without rights gets nothing from `nft`)*. Without root the answer has
  what it can and says `unknown` for the rest.
- **Changing needs root.** An AI in a mark (`docs/ai-accounts.md`) has it, and is
  not asked, as decided on 2026-12-21: firewall rules are ordinary settings.
- **An AI without a mark** goes through recmcp's root helper with the level
  `change`, as today. The helper's two operations `network.port` and
  `network.service` become one, `firewall.change`.
- **The save point stays:** recmcp has recab save the settings before the first
  lasting change, as today.

**recmcp's scope.** `tools/recmcp/docs/scope.md` says that `firewall` can go,
because it wraps an ordinary command. With recfirewall the rule gives the other
answer: this computer has a way of its own, and has to tell it. So the tool
`firewall` goes, and these three come.

## 7. The rules it loads

One table, `inet recfirewall`, replaced as a whole in one step. When a new
version has an error, the old one stays in force *(tried)*.

In order, for what comes in:

1. this computer to itself: in;
2. answers to what this computer started, and connections that exist: in;
3. broken packets: dropped;
4. ICMP, which networks need to work: in;
5. DHCPv6 replies: in;
6. the openings of the file;
7. the rest: the address and port are remembered, then refused with an answer.

"Refused with an answer" is what firewalld does too: the other side sees at once
that it may not, and does not wait *(tried: 0.01 s)*.

The memory of point 7 is a list the kernel keeps by itself, with a counter for
each address and port *(tried)*. It holds 1,024 entries of IPv4 and of IPv6 for
an hour, is never written to disk, and is gone after a restart. The kernel does
this; the service has no part in it.

What firewalld also does and must not get lost: the check that an IPv6 packet
comes from where it says (`IPv6_rpfilter=strict`), and the refusal of private IPv4
addresses wrapped in IPv6 (6to4, `RFC3964_IPv4=yes`) *(tried)*. The second is the
one rule that also holds for what this computer sends out, as today.

### The lock

The kernel lets one running program own a table. While it runs, nobody else can
change, delete or wipe the table, root included *(tried: adding a rule and
deleting the table fail, `nft flush ruleset` leaves it alone)*. So
`recfirewall hold` runs as a service, on systemd and on OpenRC.

- **It does one thing:** it loads the file when it starts and when it is told to
  load again, and sleeps in between. It opens no port, no socket and no D-Bus
  name, and takes no orders but "load again" and "stop".
- **A change** writes the file, tells the service to load it, and waits until the
  new rules are in force. If they do not load, the file goes back to what it was,
  and the answer says why.
- **When it stops, crashes or is updated,** the rules stay in force without the
  lock *(tried)*. The init system starts it again. The new one takes the rules
  over and replaces them in one step *(tried)*. After an update the running service
  is still the old program, and the next change or load starts it again first.
- **When it does not run,** `firewall_state` says so: `"locked": false`, with the
  command that starts it. A change starts it.
- **Stopping it opens nothing.** Whoever wants everything open says so in the file.

It protects against mistakes, not against root: root can stop the service and
then change the rules.

## 8. Containers and virtual machines

Podman, Docker and libvirt load tables of their own. Two facts decide how that
goes together:

- Any table can refuse, and an "accept" elsewhere does not undo it *(tried)*.
- A port that a container program publishes never passes the rules for incoming
  traffic: it is open even when those refuse everything *(tried)*.

So recfirewall also has rules for traffic **through** this computer: what a
container or virtual machine starts goes out, published ports work, and a
stranger on the network cannot reach a container's own address past its published
ports *(tried, with a bridge)*.

Published ports stay open, because that is what the person asked the container
program for. `firewall_state` lists them under `other_rules`.

No recipe of ours installs Podman, Docker or libvirt today, so none of this was
tried with the real programs.

## 9. Starting, and when something is wrong

- **At start** the service loads the rules before the network comes up: a unit
  before `network-pre.target` on systemd, a service before `net` on OpenRC. The
  early rules and their two helper units go.
- **Each root starts its own firewall.** The unit is enabled in `/usr`, not in
  `/etc`, because both roots share `/etc` and one of them may still have firewalld.
- **The last rules that worked** are kept in `/var/lib/recfirewall/`. If the file
  has an error at start, those are loaded, and `state` says so with the line that
  is wrong. If there are none either, the fixed rules are loaded with no
  openings: closed, never open.
- **Undo:** `recab settings` covers the file like every other setting. After a
  restore, the next start loads what came back.

## 10. Moving from firewalld

Computers with 1.2 or 1.3 have firewalld, and some have ports opened in it.

- **Once, at the first start with recfirewall**, it reads the zone files in
  `/etc/firewalld` and writes the open ports and services into its own file, with
  `why = "Taken over from firewalld"`.
- **What it cannot take over** (rules of its own, forwards, other zones than the
  one in use) it does not guess. `state` lists them until the AI or the person
  has dealt with each.
- **Going back to the older root:** it starts firewalld with its own old settings,
  which stay in `/etc/firewalld`. Ports opened or closed since then are not in
  them. The release notes have to say this.
- **To check first:** whether Recipe leaves changed files in `/etc/firewalld` alone
  when firewalld goes. If not, they have to be read before that.
- **With one root** the change happens in the running system. recfirewall loads
  its rules first and firewalld stops after that, so there is no moment without.

## 11. What changes where

| Where | What |
|---|---|
| `tools/recfirewall` (new) | The program, in Rust |
| `recipes/firewall.rhai` | recfirewall and `nftables` in place of firewalld, on all three systems; `plasma-firewall` and `firewalld-gui` go; the early rules go |
| `tools/recmcp` | Three tools for one; `firewall.change` in the helper; the network part of `system` reads `recfirewall state`; `limits.rs`: firewalld's lines go |
| `recipes/web-console.rhai`, `tools/recweb` | The firewalld service file stays until no supported release has firewalld; a Firewall page comes and the firewall part of the Network page goes; three operations in place of `network.port` and `network.service`; the Services page's warning about firewalld goes |
| `tools/gui` | The Firewall page, once, in `kit/`; Recab and the Updater both show it. The Updater gets a list of pages |
| `tools/recfirewall/data` | A polkit policy: `state` and `check` keep the password for a few minutes, everything else asks each time |
| `testing/install-tests` | `mcp.rs` and `recmcp_limits.rs` call `firewall-cmd` |
| Documentation and website | The pages that name firewalld |

### Left out

Port forwarding, sharing a connection, limits on what goes out, speed limits,
and rules per program. An AI that needs one writes an nftables table of its own,
and `state` shows it under `other_rules`. It can refuse more than recfirewall
does, but not open what recfirewall refuses.

### How it is proven

recfirewall is held to firewalld's standard: every test firewalld has is answered
by one of ours or left out with a reason, in [recfirewall-tests.md](recfirewall-tests.md).
Changes go through the MCP tools, the proof is a real connection, and there are no
unit tests (decided 2026-12-26). The largest part runs in network namespaces, also
side by side with firewalld. What needs a whole system is this:

On all three systems, in virtual machines, with a second machine on the network:

1. The network comes up with the rules already in force, also with a broken file.
2. From outside, only what the file opens answers, over IPv4 and IPv6.
3. Open, close, restart: the same answer from `state` and from outside.
4. `check` names the right cause for each of its five answers.
5. An update from 1.3 with ports opened in firewalld keeps them, on two roots and
   on one, and no port is open in between that was closed before.
6. SSH is closed over SSH, and opened again over the same connection.
7. Podman and libvirt: published ports work, a guest reaches the internet, and a
   stranger does not reach it.
8. The lock: `nft flush ruleset` by root leaves the rules alone; the service is
   killed, and the rules stay and are locked again.
9. The page and `recfirewall state` say the same, in Recab, the Updater and recweb,
   after a change made by an AI, by the page and by hand in the file.
10. An AI that has never seen recfirewall gets "make Jellyfin reachable from my
   television" right with only the three tools. This is the test of what it is for.

## 12. Decisions for the owner

1. **Decided 2026-12-26: `from` does not take the name of a network, such as
   "Home", in the first version.** An opening is for private addresses, everyone,
   or listed addresses, as written above. A name would solve the café: open at
   home, closed elsewhere. It costs a hook that NetworkManager calls on every
   change of network, and a rule that depends on where the computer is, which is
   what makes zones hard.
2. **Decided 2026-12-26: a person sees the firewall on one page, in the desktop
   app and in recweb**, with the same answers as the AI gets (section 5, "The page
   for a person"). It replaces Plasma's page and AcornOS's firewall-config, which
   stop working without firewalld.
3. **Decided 2026-12-26: SSH stays open to everyone in the shipped file**, as
   today, on all three systems. The installer and the documents count on it.
4. **Decided 2026-12-26: all of it goes into the next release** after 1.3: the
   program, the MCP tools, the pages, the move from firewalld and the tests in
   virtual machines.
5. **Decided 2026-12-26: on a desktop with one root the same page is in the
   Updater**, so every desktop has it.
6. **Decided 2026-12-26: the rules are locked against other programs**, by one
   small service that holds them (section 7, "The lock"). firewalld does the same.
7. **Decided 2026-12-27: finding Windows computers and network scanners stays
   closed**, on all three systems. Their answers come from UDP source port 3702
   (WS-Discovery), and the shipped file does not let them in, as in 1.3. A person
   or their AI makes an opening when it is needed. The opening that lets the
   answers in is 32768-60999/udp, for the address of that scanner or computer
   only: they arrive at a random port, so opening 3702/udp does not help.
8. **Decided 2026-12-27: recfirewall has its own public repository**, as our other
   tools: github.com/LevitateOS/recfirewall, the submodule `tools/recfirewall`. This
   design and its tests (`testing/recfirewall`) stay in the superproject.
