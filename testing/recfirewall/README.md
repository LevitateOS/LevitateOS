# recfirewall's tests

The quick and side by side tests of
[docs/recfirewall-tests.md](../../docs/recfirewall-tests.md): the real program in
network namespaces, proven by real TCP connections and UDP answers over IPv4 and
IPv6. No root, and the computer's own network and rules are not touched.

```sh
testing/recfirewall/run.py                          # all groups; builds recfirewall
testing/recfirewall/run.py from_where refused       # some
testing/recfirewall/run.py --recfirewall PATH       # a program that is built
testing/recfirewall/run.py --recmcp PATH            # also the group `mcp`
```

It needs Python 3, `unshare`, `ip`, `ping` and `nft`. The exit code is 1 when a
case failed. A case that could not be run says `SKIPPED` and why. The `mcp` group
needs a recmcp built with `cargo build -p recmcp --features system`.

`world.py` has the computer under test, a device on the private network, a
stranger with a public address, and the two doors (the command, and MCP over
stdio). Each file in `groups/` runs in namespaces of its own.

| Group | Rows of section 4 |
|---|---|
| `open_close` | Open and close; Back to the shipped file (the next load only) |
| `from_where` | From where |
| `wrong_file` | A wrong file |
| `no_nft` | `nft` is missing or fails |
| `protections` | The fixed protections, and the traffic through the computer on bridges |
| `replace` | Replacing the rules |
| `other_programs` | Other programs' rules |
| `refused` | What was refused (the hour is read off the kernel's timer, not waited for) |
| `tools` | The tools, with the five causes of `check` |
| `one_answer` | One answer everywhere (the command) |
| `mcp` | The tools and One answer everywhere, through recmcp |
| `who_may` | Who may (without root) |
| `networks` | Networks come and go (interfaces that appear, are renamed and go) |
| `takeover` | Taking over old settings: once, later, again, and stopping firewalld with OpenRC |
| `takeover_compare` | The same settings in firewalld's own engine and taken over, for some 60 of them: nothing opens that it refused, nobody loses SSH |
| `takeover_made_up` | The same with settings made up by chance. `MADE_UP=300 MADE_UP_FROM=1000` tries others |
| `side_by_side` | Side by side with firewalld, and Large |

## Side by side

firewalld's own engine (`firewalld_engine.py`) runs in the namespace, on a copy
of its settings mounted over `/etc/firewalld`. Its D-Bus service does not run:
there is no `dbus-daemon` to give it a bus, and it never talks to the computer's
own firewalld. Two limits follow, and the run prints both:

- The time of a `firewall-cmd` call is not measured, only the least it can be
  (the time it takes to start). Under that, ours passes; over it, nothing is
  decided.
- firewalld cannot load 1,000 openings in a user namespace, so the comparison of
  sizes is made with 600. 10,000 addresses work.

One difference is not in section 2 of the standard: a sender in 6to4 with a
private address inside is let in by firewalld and not by recfirewall.

## Left to the virtual machines

A namespace cannot show these, and nothing here stands in for them:

- a change carried out through MCP (a grant, and root's helper through sudo or doas);
- polkit and the desktop's password, `sudo`/`doas`, an AI in a mark;
- the init system: the unit and the OpenRC service, rules in force before the
  network, the service started again after it was killed;
- NetworkManager with real cables, WiFi and VPNs;
- the real Podman and libvirt; bridges when `br_netfilter` is loaded, as Docker
  loads it;
- `recab settings`, an update from 1.3 with two roots and with one;
- the Firewall page of the desktop apps and of recweb;
- SSH closed over SSH and opened again;
- an AI that sees the three tools for the first time.
