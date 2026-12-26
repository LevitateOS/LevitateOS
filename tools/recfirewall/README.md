# recfirewall

A firewall your AI can manage. One file, `/etc/recfirewall.toml`, says what may
reach this computer, from where and why. recfirewall turns it into one table of
nftables rules, and a small service holds that table, so that no other program can
change or wipe it. It replaces firewalld on LevitateOS, EmberOS and AcornOS.

The design is in [docs/recfirewall.md](../../docs/recfirewall.md), the standard it
is tested against in [docs/recfirewall-tests.md](../../docs/recfirewall-tests.md).
This file is the contract that recmcp, recweb, the desktop page, the recipes and
the tests build on.

## Commands

```
recfirewall state  [--json]
recfirewall change open  PORT --from WHO --why TEXT [--preview] [--by person|agent] [--json]
recfirewall change close PORT                       [--preview] [--by person|agent] [--json]
recfirewall check  PORT [--from ADDRESS] [--json]
recfirewall load   [--json]
recfirewall hold
```

| Command | What it does | Root |
|---|---|---|
| `state` | What can reach this computer now, and why. Without any command: the same, as text | Answers without; then `active` is `unknown`, and what it could not look at is `null` |
| `change` | Writes the file, has it loaded, waits until it is in force. If it is not, the file goes back | Yes. `--preview` works without |
| `check` | Can a device connect to this port, and if not, what stops it | Answers without, from the file alone |
| `load` | Loads the file after an edit by hand | Yes |
| `hold` | The service. The init system starts it, nobody else | Yes |

The subcommand is always the first word; polkit tells them apart by it.

- `PORT`: `8096/tcp`, `53/udp`, or a range, `6000-6010/tcp`. `check` takes one port.
- `--from` of `change`: `private`, `anywhere`, `multicast` (udp only), or addresses.
  Several addresses: `--from 192.168.1.20,10.8.0.0/24`, or `--from` more than once.
  An address is `192.168.1.20`, `10.8.0.0/24`, `fd00::5` or `fd00::/64`. Anything
  else is an error: a netmask, brackets, `%eth0`, a block with an address inside it
  (`10.8.0.5/24`), `0.0.0.0/0`.
- `--why`: one line, any language. No line breaks and no characters that control a
  terminal or turn the direction of the text.
- `--by`: who asks, for the field `by`. Without it: `agent` in the mark of an AI
  (`/agent.slice/agent-UID-N.service`), else `person`. A program that asks for an AI
  outside a mark, as recmcp's root helper does, passes `--by agent`.
- A caller that passes on somebody's text writes `--why=TEXT` and `--from=WHO` as one
  argument each, without a shell.
- `close` takes no `--from` and no `--why`. It closes every opening with exactly that
  port, for everyone it is open to.

**Exit codes:** `0` when it answered, also when nothing changed or `check` found a
cause. `1` for an error. There are no others.

**Output:** with `--json`, one JSON object on standard output, the error too. Without,
text: answers on standard output, errors on standard error.

`change` and `load` wait at most 90 seconds for another change to finish, 90 for the
service to start and 90 for it to load.

## The answers

Fields marked *optional* are left out when there is nothing to say; all others are
always there, `null` where the table says so. An opening is always
`port`, `from`, `why`, and optionally `by` and `since`. `from` is a word or a list of
addresses.

### `next`

In every answer that has one and in every error, `next` is a list, possibly empty:

```json
{
  "say": "Close the whole opening 6000-6010/tcp.",
  "call": {"tool": "firewall_change", "arguments": {"action": "close", "port": "6000-6010/tcp"}},
  "command": "sudo recfirewall change close 6000-6010/tcp"
}
```

`say` is always there; `call` and `command` are optional. `call` names the tool of
recmcp: `firewall_state`, `firewall_change` or `firewall_check`. Its arguments may be
incomplete, because `why` and sometimes `from` are for the caller to say; `say` then
names them. Entries are either steps to do one after the other (`part_of_opening`) or
choices (a missing `from`); `say` tells which.

### `state --json`

```json
{
  "message": "3 openings. The active rules match the file. Listening, but closed to the network: recweb on 9090/tcp. Open past this file: 8080/tcp for Podman.",
  "active": "matches",
  "next": [],
  "locked": true,
  "open": [
    {"port": "22/tcp", "from": "anywhere", "why": "Sign in over SSH", "listening": null},
    {"port": "5353/udp", "from": "multicast", "why": "Find printers and other devices (mDNS)", "listening": "avahi-daemon"},
    {"port": "8096/tcp", "from": "private", "why": "Jellyfin for the television", "by": "agent", "since": "2026-12-26", "listening": "jellyfin"}
  ],
  "listening_but_closed": [{"port": "9090/tcp", "program": "recweb"}],
  "other_rules": [{"table": "inet netavark", "program": "Podman", "ports": ["8080/tcp"]}],
  "refused_lately": [{"address": "192.168.1.20", "port": "8920/tcp", "times": 4}]
}
```

| Field | |
|---|---|
| `active` | `matches`, `differs`, `missing` (no rules, everything is open), `unknown` |
| `reason` | *Optional.* Why `active` is not `matches` |
| `locked` | Whether the service holds the table. `null`: not looked at |
| `file_mistake` | *Optional.* `{"line": 7, "message": "..."}`; `line` is `null` when the file is missing. `open` then has the openings of the last file that worked, and `active` is `differs` (`unknown` without root) |
| `open[].listening` | The program that listens there for the network, several with commas, `"unknown"` when this account may not see which, `null` when nothing does |
| `listening_but_closed` | The same, for programs without an opening. Left out: programs for this computer only, ports for answers (UDP ports of the random range), DHCP |
| `other_rules` | Every table of another program. `program` is `null` when its name does not tell. `ports` are open past the file. `null`: not looked at |
| `refused_lately` | The latest first. An entry goes an hour after its last refusal. At most 1,024 for each of IPv4 and IPv6. `null`: not looked at |
| `left_from_firewalld` | *Optional.* A list of sentences: what was not taken over from firewalld, where SSH is open to more than before, and why the move was not made yet |

### `change --json`

```json
{
  "message": "8096/tcp is now open to private addresses. jellyfin listens there. Private addresses are not only those at home: a café's network has them too. And a device at home that uses its public IPv6 address is not among them; most programs then try IPv4.",
  "changed": true,
  "preview": false,
  "listening": "jellyfin",
  "before": [
    {"port": "22/tcp", "from": "anywhere", "why": "Sign in over SSH"}
  ],
  "after": [
    {"port": "22/tcp", "from": "anywhere", "why": "Sign in over SSH"},
    {"port": "8096/tcp", "from": "private", "why": "Jellyfin for the television", "by": "agent", "since": "2026-12-26"}
  ]
}
```

- `before` and `after` are all openings of the file, not only the one that changed.
- `message` has every warning: open to everyone, the way in over SSH, a program that
  listens for this computer only.
- `listening` is `null` for `close`.
- With `--preview`, `preview` is `true`, `changed` says whether it would change
  something, and `message` says "would be".
- What is open already, also as part of a range or for more people, gives
  `changed: false`. So does closing what is not open. The answer still means that the
  file is in force: `change` starts the service and loads the file if it has to.

### `check --json`

```json
{
  "message": "recweb listens on 9090/tcp, but the firewall has no opening for it. 192.168.1.20 was refused in the last hour: on 9090/tcp once.",
  "cause": "no_opening",
  "port": "9090/tcp",
  "from": "192.168.1.20",
  "listening": "recweb",
  "open": [],
  "refused_lately": [{"address": "192.168.1.20", "port": "9090/tcp", "times": 1}],
  "active": "matches",
  "next": [
    {
      "say": "Open it for private addresses, which 192.168.1.20 is one of; or for [\"192.168.1.20\"] alone. `why` says what it is for.",
      "call": {"tool": "firewall_change", "arguments": {"action": "open", "port": "9090/tcp", "from": "private"}},
      "command": "sudo recfirewall change open 9090/tcp --from private"
    }
  ]
}
```

| `cause` | |
|---|---|
| `not_listening` | No program listens on the port, or only over the other of IPv4 and IPv6: also a program on `::` that takes no IPv4 |
| `this_computer_only` | It listens on `127.0.0.1` or `::1` only |
| `no_opening` | No opening covers the port, or none covers this address. `next` has the change that would |
| `other_rules` | The rules of another program refuse it |
| `nothing_here` | Nothing on this computer stops it. It never says that it works |

`from` is `null` when it was not given. `open` has the openings that let it in.
`refused_lately`: with `--from`, everything that device was refused; without,
everybody who was refused on this port; `null` when not looked at. When another
program's rules depend on things `check` does not know, the message says so.

### `load --json`

```json
{
  "message": "1 opening. The active rules match the file.",
  "open": [{"port": "22/tcp", "from": "anywhere", "why": "Sign in over SSH"}]
}
```

### Errors

```json
{
  "error": {
    "kind": "missing_argument",
    "message": "`why` is missing: what is 8096/tcp opened for? The next one who looks needs it to know whether it may be closed.",
    "argument": "why",
    "next": [
      {
        "say": "The same with `why`: one line that says what it is for, such as: Jellyfin for the television.",
        "call": {"tool": "firewall_change", "arguments": {"action": "open", "port": "8096/tcp", "from": "private"}},
        "command": "sudo recfirewall change open 8096/tcp --from private"
      }
    ]
  }
}
```

`argument` is there for the first three kinds, when it is about one argument; `line`
for `file`, when a line is wrong. The order of the fields has no meaning.

| `kind` | When | Example of `message` |
|---|---|---|
| `missing_argument` | `action`, `port`, `from` or `why` is missing | "`action` is missing: open or close." |
| `wrong_argument` | One is wrong, or the command line is not understood (then without `argument`) | "\"80\" is not a port. It is written as 8096/tcp, 53/udp, or a range, 6000-6010/tcp." |
| `part_of_opening` | `close` for a part of an opening, or for more than one | "6005/tcp is not an opening of its own: it is part of 6000-6010/tcp, \"Games\". Nothing changed." `next`: close the whole, open the rest again |
| `file` | The file is missing, has a mistake or cannot be written | "/etc/recfirewall.toml has a mistake on line 7: `port` is text between quotes." with `"line": 7` |
| `needs_root` | `change`, `load` or `hold` without root | "Changing the firewall needs administrator rights." |
| `nft` | `nft` is missing or fails | "The program nft is not on this computer, so its rules can be neither read nor set." |
| `service` | The service does not start or answer | "The service recfirewall does not start. ..." |
| `not_loaded` | The new rules did not come into force; the file is what it was | "Nothing changed, because the new rules did not come into force: ..." |
| `busy` | Another change does not finish | "Another change of the firewall is under way and does not finish." |

`state` gives no errors: when `nft` is missing or fails it answers with
`"active": "unknown"` and the reason.

## Files

| Path | |
|---|---|
| `/etc/recfirewall.toml` | What may come in. Everybody may read it |
| `/var/lib/recfirewall/last.toml` | The last file that worked, for a start with a mistake in the file |
| `/etc/recfirewall.firewalld-taken-over` | firewalld's settings were taken over. Beside the file, because it belongs to these settings: keep it |
| `/var/lib/recfirewall/left-from-firewalld.txt` | What was not taken over from firewalld, a line each. Delete a line when it is dealt with. An empty file says that there was no firewalld at the first start: keep it |
| `/run/recfirewall/firewalld-waits.txt` | Why the move was not made at this start, if it still has to be |
| `/run/recfirewall/service.json` | What the service says of its last load. Not a contract: ask `state` |
| `/run/recfirewall/service.lock`, `change.lock` | Locked by the running service, and by a change under way |

To install (`data/`):

| From | To |
|---|---|
| the program | `/usr/bin/recfirewall` |
| `recfirewall.toml` | `/etc/recfirewall.toml` |
| `recfirewall.service` | `/usr/lib/systemd/system/`, and enabled with a link in `/usr/lib/systemd/system/sysinit.target.wants/` |
| `recfirewall.openrc` | `/etc/init.d/recfirewall` (mode 755), in the runlevel `boot` |
| `org.levitateos.recfirewall.policy` | `/usr/share/polkit-1/actions/` |

It needs the program `nft` with JSON (`nft -j`), nftables 1.1 or newer, and Linux 6.9
or newer, for a table that outlives its owner. `/etc` and `/var/lib` have to be
mounted before it starts, and `/etc` writable at its first start if `/etc/firewalld`
exists.

## How it works

- **A load.** `nft -f` replaces the table `inet recfirewall` in one step. The service
  then takes the ownership with a netlink message of its own (`src/lock.rs`) and keeps
  that socket open. To replace the table it closes the socket, loads, and takes it
  again. The kernel lets only the owner touch the table, and an owner's table stays when
  the owner goes.
- **A change** waits for the service's word that it loaded this version of the file,
  and then looks in the kernel itself: it loads the openings in an empty network
  namespace, reads them back, and compares that with the table in force. `state` compares
  in the same way. Nothing has to remember what the rules were.
- **What was refused** is carried over from the old table to the new one.
- **SIGHUP** makes the service load the file. A mistake leaves the rules in force.
- **Containers and virtual machines** are known by their bridge: one with a name that
  Podman, Docker or libvirt give (`podman*`, `cni-podman*`, `docker*`, `br-*`, `virbr*`).
  What comes from such a bridge may go out, and its guests reach DNS and DHCP of this
  computer. From one bridge to another only when the container program rewrote the
  address. Any other bridge, such as `br0` with this computer's own network on it, is a
  network like every other: nobody there gets through this computer to another one. A
  bridge for guests with a name of your own is not known as one. With the kernel module
  `br_netfilter` loaded (Docker loads it), traffic between two devices on such a bridge
  also passes these rules and is refused; not tested.

## Taking over from firewalld

The first start that shows the computer's own settings turns firewalld's into
openings. It never opens what firewalld refused, and nobody who could sign in over
SSH is locked out. Where a rule cannot be said in the file, both cannot hold: then
SSH stays open, everything else stays closed, and `state` says so.

- **What counts.** Zones by interface, by address, by NetworkManager's `zone`, and the
  default one; their targets; services, ports and protocols; rich rules and policies in
  the order of their priorities; address sets. `firewalld-standard.conf` when
  `firewalld.conf` is missing. firewalld's own files are gone by then, so
  `src/firewalld/known.rs` has the ports of its services and what its zones let in.
- **For some addresses only** becomes a list in `from`. An opening minus an address
  becomes the list of all others, and `why` says "everyone but".
- **Zones of networks.** An opening holds on every network. So a port opens only for
  those who got in on all of them. The default zone counts as one, because a new network
  would be in it, unless every interface there is has a zone for good. SSH opens for
  everyone who got in on any of them.
- **SSH** is port 22, or the ports in `/etc/ssh/sshd_config`.
- **Listed, not taken over:** rules with a limit, a hardware address, a source port or an
  address of this computer; ICMP rules, protocols other than tcp and udp, helpers,
  masquerading and forwarded ports; the rules in `direct.xml`; zones and address sets
  that nothing used; the order of two policies with the same priority, which depended on
  firewalld's version. What such a rule may have refused stays closed, SSH apart.
- **A file that firewalld could not read** made it run with its standard settings. Then
  what we ship holds, SSH open.
- **Not done yet.** When recab shows temporary or locked settings, or a file cannot be
  read, nothing is taken over or marked as done, and the next start tries again.
- **Settings put back to before the move** (`recab settings restore`): the mark in
  `/etc` is gone with them, so the move is made again, and `state` lists what was open
  until then. When only `/etc/recfirewall.toml` is gone, the last rules that worked hold,
  and `state` has the command that puts it back.
- **A firewalld that still runs** after the update is stopped when these rules are in
  force: by the recipe with systemd, by `start_post` with OpenRC.

## Running it in a namespace

No root is needed, and the computer's own firewall is not touched:

```sh
unshare -Urnm sh -c '
  T=$(mktemp -d); ip link set lo up
  export RECFIREWALL_CONFIG=$T/recfirewall.toml RECFIREWALL_STATE_DIR=$T/lib \
         RECFIREWALL_RUN_DIR=$T/run RECFIREWALL_FIREWALLD_ETC=$T/firewalld
  cp tools/recfirewall/data/recfirewall.toml $T
  recfirewall hold & sleep 1
  recfirewall change open 8096/tcp --from private --why "Jellyfin"
  recfirewall state --json
  kill $!'
```

For real connections, give the namespace a `veth` pair to a second one. Add
`-pf --kill-child --mount-proc` to `unshare` and everything it started ends with it.

| Variable | In place of |
|---|---|
| `RECFIREWALL_CONFIG` | `/etc/recfirewall.toml` |
| `RECFIREWALL_STATE_DIR` | `/var/lib/recfirewall` |
| `RECFIREWALL_RUN_DIR` | `/run/recfirewall` |
| `RECFIREWALL_FIREWALLD_ETC` | `/etc/firewalld`. NetworkManager's connections are looked for beside it, in `NetworkManager/system-connections`, and the SSH server's ports in `ssh` |
| `RECFIREWALL_FIREWALLD_USR` | `/usr/lib/firewalld` |
| `RECFIREWALL_NFT` | The program `nft`, to see what happens when it is missing or fails |
| `RECFIREWALL_START_SERVICE` | `systemctl start` or `rc-service start`: a program, without arguments, that starts `recfirewall hold` in the background and returns. Set it in a test that needs `change` to start the service, so that it never asks the init system outside. It starts with an empty environment, so it has to set these variables itself |

**The computer's own root ignores all of them.** They count only for an account
without root and for root inside a user namespace, neither of which gains anything by
them. So a caller that gets this program run as root, by sudo, pkexec or otherwise, can
not point it at other files, whatever variables come along. A test as real root uses
`unshare -m` and bind mounts instead, or `unshare -Ur` as above.
