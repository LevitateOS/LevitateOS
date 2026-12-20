# Installing with your own AI: the install MCP server

Status: design, 2026-12-20. Nothing built.

## 1. What it is for

LevitateOS is built to be run by the person's own AI. Today that starts after the
install: recmcp exists only on an installed system. The install itself is done by
hand, in the TUIs.

With this design the AI can do the install too:

1. The person boots the install medium and gets the install screen.
2. They run one command, `install-mcp`. Or they choose it in the install guide.
3. The screen shows an address, a pairing code and a QR code. On a network with
   mDNS the system also announces itself as `levitate-install.local`.
4. They tell their own agent, on their laptop: "connect to the installer at
   levitate-install.local, the code is 4719-2236, and install LevitateOS on the
   big disk with encryption".
5. The agent connects, reads the disks, proposes a plan, and runs the four install
   steps. The install screen shows every step as it happens. The person types the
   secrets (passphrase, passwords) on the install screen itself, never into the agent.
6. At the end the agent says the system is ready. After the reboot the installed
   system's own recmcp takes over, as today.

No model is called and no agent is started by anything in this design (REQ-3). The
agent is the person's own, on their own computer.

## 2. What it is not

- Not a second installer. It drives the same four programs the TUIs drive:
  `recpart`, `recstrap`, `recsetup` and `recab`. It records the same install state
  file (`/run/install/state.json`) as the TUIs. A person can start with the agent and
  finish in the TUIs, or the other way round.
- Not on by default. Nothing listens on the network until the person runs the
  command at the console.
- Not on the installed system. It lives on the install medium and stops when the
  install ends or the person stops it.

## 3. The command

```
install-mcp              start, show address, code and QR; Ctrl-C stops
install-mcp --local      only on 127.0.0.1 (an agent on the live system itself)
install-mcp --port N     another port than 7411
```

It runs in the install screen's left pane (the root shell) or in place of the guide
on the right. While it runs, that pane shows:

- the address(es) to reach it on: each IPv4/IPv6 address of each up interface, and
  `levitate-install.local` when mDNS is up;
- the pairing code: eight digits, in two groups;
- a QR code holding the address and the code together (`levitate-install://…`);
- after pairing: which agent is connected (its `clientInfo` name and version) and
  from which address;
- a running log: each tool call, its command line, and its result in one line, the
  same "Running now" view the TUIs use (see `RunningNow` in tools/tui/kit).

When the network is down it says so and says what to do (`nmcli device wifi connect
…`, or plug in a cable) and starts as soon as an address is there.

## 4. Pairing and safety

Whoever reaches this server can erase disks as root. So:

- **A code first.** The server answers nothing but the pairing request until it
  gets the code shown on the screen. The code is used once. It is exchanged for a
  token (a bearer token over the session) that lives only in memory.
- **One agent at a time.** A second pairing needs the person to press a key on the
  install screen. The first agent is then told it was replaced.
- **Five wrong codes** end the server. The screen says so; the person starts it again.
- **TLS** with a certificate made at start. Its fingerprint is in the QR code and on
  the screen, so an agent that reads the QR code pins it. An agent given only the
  address and code is told the fingerprint in the pairing answer and can check it
  against the screen. Plain HTTP is allowed only with `--local`.
- **The disk is erased only after the person agrees on the console.** The agent
  calls `disk.apply`. The install screen then shows the plan (disk, partitions,
  what is lost) and asks the person to type the disk's name, exactly as disk-plan's
  confirm page does. The agent waits on that answer (an MCP task, see 6). The
  agent cannot answer it. This is the one question that always goes to the person.
- **Secrets are typed at the console.** The encryption passphrase, the root
  password and user passwords are asked on the install screen when the step needs
  them. The agent is told "the person typed it" and never sees it. A person who
  wants the agent to choose them can say so at the console (`install-mcp
  --agent-secrets`); then they are tool arguments.
- **It stops at the end.** After `boot.apply` and recab's check succeed, the server
  says goodbye to the agent and stops listening. `install-mcp` started again on the
  same medium offers only reading tools until the person removes the state file.

## 5. Transport and finding it

- **MCP Streamable HTTP**, protocol 2026-07-28 (the version recmcp already speaks),
  at `https://<address>:7411/mcp`.
- **mDNS/DNS-SD**: `levitate-install.local` and a service `_mcp._tcp` with TXT
  records `path=/mcp`, `os=levitateos` (or `emberos`, `acornos`), `fp=<fingerprint>`.
  MCP has no standard discovery yet; this is the usual way on a home network and
  costs nothing. The address on the screen always works without it.
- Avahi is today only in the desktop package locks, not on the live system. Choose
  (decision 1): add Avahi to the live system, or a small built-in responder that
  answers only these two names.
- The live system's firewall, if any, opens port 7411 while the server runs and
  closes it after.

## 6. The tools

They follow the four install steps. Each returns what the program's `--json`
returned, plus one sentence of what to do next. Text written for the agent gives
facts and the way forward; every refusal names its override when one exists.

| Tool | Runs | Changes |
| --- | --- | --- |
| `install.status` | reads the install state file | no |
| `disk.list` | `recpart list-disks --json` (and `--all`) | no |
| `disk.inspect` | `recpart inspect --disk D --json` | no |
| `disk.plan` | `recpart plan …` with mode, root size, encryption, or a layout | no |
| `disk.apply` | `recpart apply --expect PLAN --confirm …` after the person agrees on the console | **erases** |
| `base.check` | `recstrap --check` | no |
| `base.copy` | `recstrap` with progress, then `recfstab` | writes the new system |
| `setup.choices` | `recsetup inspect` (timezones, locales, keymaps, shells, services) | no |
| `setup.plan` | `recsetup plan --json` | no |
| `setup.apply` | `recsetup apply --json`, passwords from the console | configures |
| `boot.plan` | `recsetup plan` for the boot request | no |
| `boot.apply` | `recsetup apply` for boot, then `recab verify-installation` | installs the boot loader |
| `install.log` | the end of the last command's output | no |

- **Long runs are MCP tasks.** `base.copy`, `setup.apply` and `boot.apply` take
  minutes. They return a task at once and report progress: recstrap's JSON progress
  lines, and the `recsetup: step I/N: …` line that recsetup prints on stderr before
  each step.
- **Each plan is the one applied.** `disk.apply` takes the plan file that
  `disk.plan` returned. recpart refuses (E023) when the disk no longer gives that
  plan. The same holds for setup and boot.
- **The state file is shared.** Each apply records its step there, the same way the
  TUIs do, so a TUI started afterwards continues where the agent stopped.
- **Resources:** the install guide's pages (the same content as the right pane), so
  the agent can read the guide the person sees.
- **Prompts:** one, "install this system", which walks through the four steps in
  order and asks the person the questions the TUIs ask (disk, A/B or one root,
  encryption, keyboard, time zone, language, hostname, user).

## 7. Where the code lives

recmcp already has the MCP protocol (both generations), the tool table, tasks,
progress, events and conformance tests. The install server reuses them (decision 2):

- **(a) recmcp with a feature `install`**: a new set of operations
  (`ops/install.rs`), the HTTP transport, and the pairing. One protocol codebase.
- **(b) a separate binary** in tools/recmcp's workspace that links the library.

(a) is smaller. HTTP is then also there for later uses of recmcp, but it stays
off on installed systems until decided otherwise.

The console side (the pairing screen, the confirm question, the secrets prompts)
is a small Ink app in tools/tui (`apps/install/install-mcp`), using the kit, so it
looks like the other install apps. It talks to the server over a local socket.

## 8. Systems

- **LevitateOS and EmberOS** first: systemd, NetworkManager on the live system.
- **AcornOS** after: musl and OpenRC. The server is Rust and builds for musl as
  recmcp does; the network notes on the screen name AcornOS's own commands.
- **AcornOCI** has no installer: nothing to do.

## 9. How it is tested

- **Conformance:** the MCP conformance tests recmcp already runs, over HTTP.
- **Stories:** the console app gets stories in tools/tui with a stand-in server, as
  the other install apps have.
- **The real scenario,** a new install test: boot the ISO in a VM with user-mode
  networking and a forwarded port, start `install-mcp` in the guest, connect a
  scripted MCP client from the host with the code read from the screen, and run the
  four steps. The console answers (disk name, passwords) are typed with the VM
  channel the install tests already use. Then reboot and check the system as the
  install scenario does.
- **Then with a real agent** (OpenCode), as in the owner's morning scenario: "install
  it on the big disk, encrypted", and nothing else typed but the console answers.

## 10. Decisions open

1. mDNS: Avahi on the live system, or a small built-in responder.
2. recmcp with a feature `install`, or a separate binary.
3. The default for secrets: typed at the console (proposed), or the agent chooses.
4. The port: 7411 (proposed), or another.
5. Should the install guide on the right offer "Install with your AI" as a choice, or
   only document the command?
6. TLS with a pinned self-made certificate (proposed), or plain HTTP inside the
   pairing token only.

## 11. Order of work

1. HTTP transport and pairing in recmcp, with conformance tests over HTTP.
2. The read tools (`install.status`, `disk.list`, `disk.inspect`, `setup.choices`,
   the plans).
3. The console app: address, code, QR, log; the confirm question; the secrets.
4. The apply tools as tasks with progress, writing the install state file.
5. mDNS.
6. The image: the binary, the command, and the guide's page.
7. The VM test, then the real-agent run.
