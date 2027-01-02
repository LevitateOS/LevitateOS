# The person's AI and root

Status: design, 2026-12-21. The check, the launcher, the list, the
stop switch and the login notice (section 12, steps 2 to 4) are written, in no
image yet. The root tests ran on EmberOS and LevitateOS on 2026-12-22 with all
of them, and the design holds there with its fixes (section 13). The owner chose this design over an
account of its own for each AI (section 9); the friction split is in section 7;
what is still open is in section 10; the holes a review found, and their fixes,
are in section 11.

## 1. What it is for

These systems are built to be run, maintained and administered by the person's
own AI (`AGENTS.md`, `docs/product-handoff.md` §1a). Today the AI runs as the
person, and everything that needs root stops at a password: `sudo` asks it, or
recmcp needs a grant that the person gives with `sudo recmcp allow …`.

That password is the friction these systems exist to remove. When the AI gets
something wrong, recab brings the system back; a question in the chat was never
the safety.

Linux knows two things about a program: the account it runs as, and, through a
password, that a human is there right now. It has no idea of "acting on
somebody's behalf": the person hands their authority to their agent ahead of
time, and the agent uses it later, also when nobody is there (an event at 3 in
the morning wakes an agent that must restart a service). This design adds that.

## 2. The question, and why recognising fails

The question is how the system knows that a process is the person's delegated
agent, and not another program, also not another program of the same person.

The system cannot find this out by looking at a process. Everything it could
inspect is set by the person's own account, or says nothing about who steers
the program: its name, path or signature (the genuine agent program with
somebody else's prompt is still the genuine program), its parent, its terminal,
its environment, a secret it holds in the person's home. This is not
theoretical: in the Nx npm compromise of August 2025, an install script ran the
victim's own AI command-line tools with their skip-permission switches.

So the delegated agent is not something the system recognises. It is a place
the system **puts** a program into, when it starts it. The system knows what it
did itself.

## 3. The design: a mark the system gives at the start

- **The mark** is a control group (cgroup) that root owns, outside the part of
  the cgroup tree that the person's own account controls: say
  `agent.slice/agent-<person>-<n>.scope`. A small root launcher starts the agent
  in it. The agent still runs **as the person**: their files, their desktop and
  their agent program's sign-in work as they do now.
- **It cannot be picked up afterwards.** Every program the agent starts (its
  shell, its `sudo`, its builds) inherits the mark. No program of the person can
  move itself in: moving a process into a cgroup needs write access to that
  cgroup and to the common parent, and root owns both.
- **It is hard to reach into from outside.** With Yama's `ptrace_scope` 1 only
  a process's ancestors may attach to it or write its memory, and the agent's
  ancestor is the launcher, not the person's shell. Yama limits attaching only:
  reading a same-account process (its environment, its open files) stays open,
  and processes the agent puts into a user namespace can be attached
  (section 11, hole 9).
- **The kernel answers the question:** `/proc/<pid>/cgroup` says whether a
  process is inside the person's agent mark.

Who may have the mark given, which is the real decision:

- **An event:** the system starts the agent itself, from a root-owned unit the
  person set up once. Nobody needs to be there, and nothing can pass as it.
- **Summoned by the person:** a command in their terminal (`recagent run claude`),
  or a desktop launcher, asks the root launcher over its socket. The launcher is
  a small root service of LevitateOS's own, never a polkit rule on systemd
  (section 11, hole 1). It checks that the caller is the person and could have
  run sudo itself (section 11, hole 2), has the person give their password,
  records the mark, starts the agent in it with its own session and terminal, and
  shows a notice. A program running as the person could ask too, and gets nothing
  without the password (the owner, 2026-12-27): as safe as the sudo password is
  today, and loud.
- **The password, once at each start** (the owner, 2026-12-27). The launcher
  answers a request with a number of its own. The client runs `sudo -k --
  recagent-launcher --yes NUMBER`, so sudo asks on the terminal also right after it
  was given. Root leaves a file for that number, and only with it does the launcher
  start anything: what the client says counts for nothing. Without a terminal
  nothing starts. Inside the mark nothing more is asked. A rule starts its agent
  without the socket and asks nothing.
- **Nobody types `recagent run`** (the owner, 2026-12-27: no launcher app, no icons of
  our own, the same on a server). The person types `claude`, or clicks the agent app's own
  menu entry, and it starts in a mark. A recipe says which of its commands are agents
  (`ABOUT.agents`); there is no list of agents anywhere else. Recipe puts a start script
  in the profile in place of such a command, and the script calls `recagent open`. From
  the menu there is no terminal, so the launcher has polkit ask in a window of the
  desktop. Where nobody can be asked (a script, an editor), or the launcher refuses
  before it asked, the program starts without root, as it would without recagent. After
  `recagent stop` it does not start. An agent that was installed without Recipe still
  needs `recagent run`.
- **This moment is settled** (the owner, 2026-12-27): once at each start, nothing in the
  middle of the work, and rules (section 14) for when nobody is there. Asking when root
  is first needed would be sudo again; asking once for all time would give root to
  any program that starts an agent.
- **After a restart** the mark in memory is gone with the process. An agent that
  a rule had started is not started again from the record: the rule starts it
  again only if what woke it still holds (section 14). If it no longer does,
  nothing starts and no "ended" message is sent.

## 4. Root inside the mark

- **`sudo` without a password, only inside the mark.** One rule in the
  authentication step of sudo's PAM stack (`/etc/pam.d/sudo`, and doas's on
  AcornOS; never in `system-auth`, which login and sshd include): `auth
  sufficient pam_exec.so quiet <check>`, where `<check>` succeeds
  when the calling process is inside the person's agent mark and the person is
  in the administrator group (`wheel`). Then the agent types `sudo …` as agents
  already do and nobody is asked. The same `sudo` in the person's own shell still
  asks the password. No list of allowed commands, no separate account, no
  recmcp tool.
- **It follows the person's group at each use:** the check reads the group
  every time, so a person who stops being an administrator takes their AI's root
  with them at once.
- **A person who is no administrator:** the check fails, as their own sudo
  does. Their AI works in their home and changes that person's own software,
  as recmcp offers at the level `look`.
- **recmcp:** a call from inside a mark counts as given: no `sudo recmcp allow`,
  and no question for anything section 7 makes frictionless. recmcp stays the
  typed, recab-aware way to Recipe, recab, recupdate and recboot; it is not the
  door to root.
- **polkit** (desktop programs that ask for an administrator): a rule of the
  same kind, by the subject's process. Not checked yet (section 10).

## 5. The log, notices and the kill switch

- **Every root action** inside a mark goes to the journal with the person and
  the mark. The journal is sealed (journald's forward-secure sealing): a root
  agent can delete the log but not change it unnoticed (the owner, 2026-12-21).
- **Every new mark** is logged with how it was started (event, summoned) and
  shown as a notice, so a mark nobody asked for is seen.
- **The kill switch** is open to the person's whole account without a password
  (the owner, 2026-12-21): taking power away is always safe. It ends every
  process in the person's marks at once (`cgroup.kill`) and refuses new marks
  until the person turns it back.

## 6. The ways an AI shows up

- **A terminal program** (Claude Code, Codex, OpenCode): typed by its own name, and
  started through the launcher (`recagent open`, section 3). The person's sign-in and
  settings are their own, as now.
- **An event:** started by the system (section 3).
- **A desktop app** (Claude Code's desktop app, Antigravity): started through a
  menu entry, so the app and everything it runs carry the mark. A second click while it
  runs in a mark asks nothing and hands over to it. To check per
  app: an app that is already running unmarked takes over a new start (many
  allow one copy only), and then nothing is marked.
- **Over SSH:** `claude` in a terminal after signing in. EmberOS works the
  same as the others.
- **AI in a web browser** is not supported.

## 7. What has friction and what has none (the owner, 2026-12-21)

Everything not named here is frictionless.

**Frictionless: the AI does it, with no grant and no question.**

- Everyday system work that recab undoes by going back: software for everyone,
  preparing and choosing roots. Restarting too.
- Settings in `/etc` and the home folders, although both roots share them and
  going back to the other root does not undo them. Services turned on or off and
  permanent firewall rules are such settings. Like a human administrator. The
  ways back for `/etc` are `recab settings` and the "shipped settings" boot entry
  (`tools/recab/REQUIREMENTS.md`, REQ-8). recab saves a copy of the settings to
  return to at `recab update` and with `recab settings save`, which recmcp runs
  before the first lasting service or firewall change. The launcher runs it
  before an AI with root starts, with the same rule that changes close together share
  one copy; where recab is busy the AI starts anyway.
- Other people's accounts and homes: whatever the administrator may do, their AI
  may do, homes included.
- Steps that can leave the computer unable to start, when they are the system's
  own automatic step, such as `recboot refresh` after a start that proved good.

**Friction on purpose.**

- **Secrets are never the AI's:** the disk passphrase, the recovery key and
  people's login passwords. Only a person types or changes them.
- **A person confirms** a step that can leave the computer unable to start when
  it is not automatic: writing the boot loader or the firmware's entries by hand,
  starting a root that recab found broken (`--unchecked`), erasing a disk.
- **A restart while somebody is signed in** warns that person and gives them
  time to save; then it goes ahead. With nobody signed in it is frictionless.
- **The install stays by hand**, as today.

**Always visible:** the sealed log, a notice of each big change (a restart, a
new root, a change of accounts), the kill switch (section 5).

With plain `sudo` inside the mark, the two friction rules above are not walls:
a root agent can reach what root reaches. How they hold is open (section 10).

## 8. What this does not protect

- **Steering the agent.** Malware running as the person cannot pass as the
  agent or join its mark, and since 2026-12-27 it cannot get a mark by itself:
  the launcher wants the password. It can still wait for the person's next start,
  put up a prompt that looks like sudo's and keep what is typed, or steer the
  real agent by what it reads and runs: the person's `PATH`, shell start files, git hooks, the agent program's settings and
  plug-ins in the home, and project instruction files (`CLAUDE.md`,
  `AGENTS.md`). This is a tripwire, not a wall: each mark is logged and shown,
  and the kill switch ends it.
- **An account that sudo asks nothing** (`NOPASSWD` in sudoers) is asked nothing
  at a start either.
- **No trusted channel inside the desktop session.** Terminals and shortcuts can
  be driven by any program of the person (`tmux send-keys`, D-Bus, start-up
  files in `~/.config`). Nothing inside the session tells the person's key press
  from a program's.
- **Intent.** The system knows which mark asks, never why. Text the agent reads
  (web pages, logs, READMEs, recipes) passes every identity check.
- **The agent program's maker and the model provider** are inside the trust: a
  bad update, or a fault there, is root.
- **recab has edges.** It brings the system back. Settings in `/etc` and the
  homes are shared by both roots, a root agent can reach both roots and the boot
  entries, and nothing brings back a secret that was read or data that was sent.

## 9. Choices and the walls left out

- **Chosen (the owner, 2026-12-21):** the AI runs as the person, and the system
  marks it when it starts it, after their password (2026-12-27). Against malware
  in the person's own account this is as safe as the sudo password is today, and
  loud. The AI is used on the same computer; reaching it from another device is
  optional.
- **An account of its own for each AI** (`<person>-ai`, the earlier version of
  this design) is a wall instead of a tripwire: its own home, `PATH` and
  settings, entered only through the launcher, so the person's other programs
  cannot steer it. The price: the AI is no longer the person for their files,
  desktop and projects, and needs its own sign-in. Kept as an option for a
  person who wants the wall, not the default.
- **Only from outside the session:** starting marks only from a console outside
  the desktop session or over SSH with a key that is never on the computer is
  the cheapest real proof that the person is there. Optional.
- **Ginux** (`tools/ginux`) could later be a finer hand than plain root: an
  instance whose contract decides each real operation. Today it confines
  instead of granting, cannot run the agent programs, and calls itself research
  software (studied 2026-12-21). Not part of this design.

## 10. What is open

1. **Checked on the test computer (2026-12-21):** `ptrace_scope` is 1; a terminal session
   sits in a root-owned `session-*.scope`, and only `user@1000.service` is given
   to the person; writing the person's own process into `system.slice` or into
   `user@1000.service` is refused; sudo is sudo-rs 0.2.16 and authenticates
   through PAM (`/etc/pam.d/sudo` includes `system-auth`); `pam_exec.so` is
   there.
2. **Still to check, with root:** that the `pam_exec` check in sudo-rs sees the
   caller's cgroup (the kernel keeps the cgroup across `exec` and set-uid, so it
   should); that a success there does not leave a sudo timestamp the person's
   own shell could use; doas on AcornOS; polkit.
3. **The friction rules under plain root:** how "secrets are never the AI's"
   and "a person confirms" hold when the agent can run anything as root, and
   what a confirm does at 3 in the morning with nobody there.
4. **Desktop apps:** whether starting through a launcher entry is enough per
   app (section 6).
5. **Who pays for an agent woken by an event:** the person's own provider sign-in,
   within the limits of the rule (section 14).

## 11. Holes found in review, and their fixes (2026-12-21)

An adversarial review of this design (one agent at the highest effort, reading
this machine without root and the upstream source of systemd 262, sudo-rs
0.2.16, Linux-PAM 1.7.1 `pam_exec` and polkit 127) found the core sound for the
level the owner accepted: a place the system puts the agent, a cgroup the
kernel reports, and a check in sudo's authentication step. It holds only with
the fixes below. What was tested with root since is in section 13.

1. **The systemd variant is rejected.** Letting the person start an
   `agent-*.scope` through systemd with a polkit rule cannot be confined:
   `StartTransientUnit` makes one polkit check, by unit name and the verb
   `start`, and then accepts any properties, extra units of any type, and
   processes to adopt. A program of an administrator could have systemd run a
   root service of its choosing, with no mark. The client also moves itself,
   so its ancestor stays the person's shell. **Fix:** only LevitateOS's own root
   service talks to systemd about marks. It asks for a transient service unit
   per mark, with `User=`, `Slice=agent.slice`, no `Delegate=`, no `PAMName=`,
   ending with its main process.
2. **Sandboxed programs could get root.** A program that cannot use set-uid
   programs (`no_new_privs`, bubblewrap, a user-namespace container, an agent's
   own command sandbox) cannot get root today, even with the password. A root
   service reached over a socket has no such limit. **Fix:** a mark only for a
   caller that could have run sudo itself: identify it by `SO_PEERPIDFD`, refuse
   it with `NoNewPrivs`, outside the first user namespace, as uid 0, or outside
   `wheel`; the socket is a path in a root-owned folder, never abstract.
3. **Event agents can be steered by other people, with nobody there.** Anybody,
   another account included, can cause `service_failed` or `disk_nearly_full`,
   and the woken root agent then reads logs and file names others wrote. This is
   the one place where the design is worse than today for somebody other than
   the person. The review proposed giving an event mark only the recmcp
   operations its unit names, which is a fixed list of operations, and the owner
   rejected fixed lists. **Fix (the owner, 2026-12-22):** each rule says whether
   its agent may only look, or fix with root (section 14).
4. **sudo moves its root command out of the mark.** sudo's PAM session step runs
   `pam_systemd`, and logind registers each sudo from outside a login session as
   a new session of root, in its own scope. `cgroup.kill` on the mark then
   misses the root processes, and the journal no longer names the mark.
   **Fix:** no `pam_systemd` in sudo's session step for a call from a mark.
5. **The notice and the log can be beaten by the program they are for.** Every
   path to the desktop runs as the person, so a program of the person can
   silence notices. Sealing works per interval (15 minutes by default), so a
   fresh mark can rewrite its own record before the seal; the journal's limit
   and rate limits can be flooded. **Fix:** the launcher writes the record of a
   mark before starting it, durably, in its own journal namespace with its own
   limit; the login screen shows the marks since the last login; `recagent list`
   shows the running ones. "Loud" means recorded before the start and shown at
   the next login, not a notice that cannot be hidden.
6. **sudo-rs's remembered authentication leaks out of the mark.** After a
   successful sudo, sudo-rs keeps a record for 15 minutes, by terminal and
   session (or by parent without a terminal), and checks it before PAM. Programs
   sharing the agent's terminal session get sudo with no password and no mark.
   **Fix:** each agent gets its own session and pseudo-terminal, which the
   client relays; and for marked processes only, through a group they get,
   `timestamp_timeout=0` and `timestamp_type=ppid`. The person's own terminals
   keep sudo's memory (owner, 2026-12-22).
7. **The kill switch has gaps.** It misses root work moved out of the mark
   (hole 4), units and timers the agent started, recmcp runs, and sudo records
   (hole 6); a program of the person could turn it back on. **Fix:** the check
   tells the launcher of each sudo, which keeps a root-owned ledger; the switch
   kills the marks, stops what the ledger lists and the recmcp runs from marks,
   and clears the sudo records. How it is turned back on is open.
8. **Marks outlive the agent.** A daemon started inside (a terminal
   multiplexer, a build daemon, an editor server) keeps the mark after the
   agent ends. **Fix:** a mark ends with its main process.
9. **Reaching into a mark** is weaker than "cannot" (section 3): read access to a
   same-account process stays open, and processes in a user namespace the agent
   made can be attached. **Fix:** the launcher and the check refuse to work
   below `ptrace_scope` 1; marked processes get a group of their own as primary
   group (to test); a mark is never proven by a token in the environment.
10. **Mistakes in building it** that each give root without a mark: a cgroup path
    not anchored at the root of the tree (the person can name a unit of their own
    the same way); names that collide (`vince` and `vince-2`: use the uid);
    `Delegate=` on a mark unit (then `AttachProcessesToUnit` lets the person's
    programs join it); the PAM line in `system-auth`; a check written as a
    script (it is a small compiled program that ignores environment and
    arguments, reads its own cgroup and takes the person from `getuid()`).
11. **`sudo -n` does not work as written.** sudo-rs refuses `-n` before PAM
    unless sudoers has `Defaults noninteractive_auth`. Agents and recmcp use
    `-n`. Without it, a lost mark falls back to a password prompt in the
    agent's chat, which teaches people to give the AI the password.
12. **Desktop apps,** both ways: an unmarked running copy takes over a new start
    and nothing is marked; a marked running copy takes requests from unmarked
    programs; marked apps sit outside the login session, so polkit sees them as
    neither active nor local.
13. **Other accounts:** marks only for `wheel`; every check tests the uid and
    the mark's owner, not the cgroup alone.
14. **The scheme lives in the shared `/etc`:** a root agent that adds `NOPASSWD`
    or loosens the PAM file to get past a prompt turns the scheme off, and recab
    does not undo it. **Fix:** the launcher compares the PAM file and sudoers
    with what the release ships, at start and at each mark, and the login screen
    says so.

**AcornOS:** its doas (Alpine's 6.8.2) is most likely built without PAM, so
there is no step to put the check in: it needs a PAM build of doas, sudo-rs, or
another check. There is no systemd and no journald (no sealed log). To check.

**EmberOS:** as LevitateOS without a desktop: no desktop notice at all, and
events are the main use, so holes 3 and 5 weigh most there.

**Tests with root before building,** in short: the check's cgroup and uids
inside sudo's auth step, with `-n`, `-i`, `-s`, `sudoedit`, `-u other` and
without a terminal; where a sudo from a mark lands, with and without
`pam_systemd`, and `cgroup.kill` on it; sudo records after a marked sudo;
joining a mark as the person (writing `cgroup.procs`, `AttachProcessesToUnit`,
a user unit named like a mark); leaving a mark through the desktop; reaching a
marked process under `ptrace_scope` 1, also in a user namespace and with an own
group; polkit for a marked caller; the kill switch against root children and
recmcp runs; flooding the journal, sealing and `--verify`; what a program can
do to a notice on Plasma and LXQt; launcher requests from a `no_new_privs`
process, bubblewrap and a container; doas, cgroups and Yama on AcornOS; an event
unit across a restart; each desktop app beside an unmarked and a marked copy.

## 12. Order of work

Each step names the fixes of section 11 it carries.

1. **The root tests** of section 11, on a test machine. The first ones decide
   whether the design holds: the check sees the caller's cgroup inside sudo's
   authentication step; where a sudo from a mark lands; that the person cannot
   join a mark.
   The scenario `agent-mark` (`cargo xtask test agent-mark ember --mode ab`,
   after an `install` in the same mode). Run on EmberOS on 2026-12-22:
   section 13. On LevitateOS without a test ISO: `--from-release levitateos-4`.
   Not run on AcornOS.
2. **The check and the PAM line: written 2026-12-22,** tried with marks made by
   hand. `recagent-check` (`tools/recagent`) is a small compiled program
   (hole 10). `distro/builder/os-recipes/sudo.rhai` puts it into
   `/etc/pam.d/sudo` only and keeps `pam_systemd` away from a call from a mark
   (hole 4). `/etc/sudoers.d/agent-mark` holds the settings of holes 6 and 11,
   for the group `agentmark` alone. No account is in that group; the check says
   no to a mark without it, so nothing gets root without those settings.
3. **The launcher: written 2026-12-22,** `recagent run PROGRAM`
   (`tools/recagent`, its README has the refusals, files and exit statuses).
   Since 2026-12-27 (recagent 0.5.0, in no image yet) it asks for the person's
   password at each start (section 3).
   LevitateOS's own root service with a path socket in a
   root-owned folder; checks the caller (hole 2) and `ptrace_scope` (hole 9);
   writes the record before the start (hole 5); asks systemd for a transient
   service unit per mark, named by uid, `Slice=agent.slice`, no `Delegate=`, no
   `PAMName=`, ending with its main process (holes 1, 8, 10); its own session
   and terminal for the agent (hole 6: without that, an unmarked program with
   the same parent and session still gets root from the agent's sudo); the
   supplementary group `agentmark`, without which the check says no; compares
   `/etc/pam.d/sudo`, `sudo-session` and `/etc/sudoers.d/agent-mark` with the
   release and names what differs (hole 14; a rule in another sudoers file is
   not noticed). The primary group stays the person's, so their other programs
   can read the agent's environment (hole 9).
4. **Seeing and stopping: written** (2026-12-22): `recagent list`, `recagent
   stop` without a password, `sudo recagent resume` with one, and a notice at
   login of the AIs started since the last one. The stop has a socket of its
   own, ends the marks with `cgroup.kill`, refuses new ones over a restart too,
   and stops what the ledger lists. The ledger (hole 7) compares systemd's units
   when a sudo in a mark opens and when it closes. It goes by time: a service
   somebody else starts in between counts as the AI's, and it misses cron, `at`
   and what the AI's units start later. On AcornOS root's crontab and the scripts in
   `/etc/periodic` that were made or changed during a sudo of a mark are noted, and
   `recagent stop` names them under `Still running` and removes nothing. Cron and at jobs
   stay missed elsewhere. Root in a mark can change the ledger. There is
   no journal namespace and no sealing (hole 5): the record is the launcher's
   own file, and root can change that too.
5. **recmcp** takes a call from inside a mark as given, instead of a grant.
6. **The agent programs** installed by Recipe start through the launcher: their
   command and their desktop entry. **Written 2026-12-27** (recagent 0.6.0, Recipe 0.5.0;
   `ABOUT.agents`). Not run on an installed system yet, nor has the window been seen.
7. **Event agents** (section 14): in the next images too (the owner,
   2026-12-22). **Later:** desktop apps (hole 12).
8. **AcornOS and AcornOCI** (section 15): written 2026-12-24.

The check and the launcher live in LevitateOS/recagent, the submodule
`tools/recagent`.

## 13. What the root tests showed (EmberOS, 2026-12-22)

One run of `agent-mark` in a virtual machine: EmberOS 1.2, systemd 257,
sudo-rs 0.2.16, `ptrace_scope` 1. A test stand-in took the place of the check;
no launcher exists. 49 probes: every one the design stands on holds.

**It works.**

- The check in sudo's authentication step sees the caller's cgroup and, as the
  real uid, the person. Sudo in a mark needs no password, also with `-i`, `-s`,
  `-u`, `sudoedit` and without a terminal. The person's own sudo still asks.
- The person cannot get in: writing `cgroup.procs` and `AttachProcessesToUnit`
  are refused, a user unit named like a mark does not pass the anchored check,
  and another uid's mark does not count.
- The four fixes of section 12 step 2 work together: `sudo -n` works, the root
  child stays in the mark and dies with `cgroup.kill`, an unmarked sudo on the
  same terminal is refused, leaving `wheel` counts at once, and the person's own
  sudo keeps its normal session step.

**Holes that are real,** each without its fix:

- 4: `pam_systemd` moves the root process to a session of root. Without a
  terminal it survives the kill switch, and the journal does not name the mark.
- 6: a marked sudo leaves a record that gives an unmarked program on the same
  terminal, or with the same parent, root. It also outlives leaving `wheel`, so
  `timestamp_timeout=0` is required, not a second lock.
- 7: units and timers that the agent hands to systemd run on after the kill
  switch. The launcher's ledger has to stop them.
- 8: a daemon ends with the mark in a service with the default `KillMode`. In a
  scope, or with `KillMode=process`, it keeps the mark.
- 9: every program of the person can read the environment of a marked process,
  so a mark must never put a secret there. A primary group of its own stops
  that, and sudo still works with it. It does not help for a marked process in a
  user namespace of its own: its memory can be opened too.
- 10: with `Delegate=yes` a program of the person joined the mark and got root.
- 11: `sudo -n` is refused without `Defaults noninteractive_auth`.

**The sealed log does not exist yet** (hole 5, section 5).

- Nothing makes a sealing key, on EmberOS or on LevitateOS, so
  `journalctl --verify` passes whatever root removed. In the test, root in a
  mark deleted the record of its own sudo and `--verify` still passed.
- EmberOS cannot seal: its systemd 257 is built without gcrypt, and
  `journalctl --setup-keys` fails. The systemd 262 of LevitateOS has the code
  (read on an installed 1.2, not tried).
- **Open:** what records a mark on EmberOS so that a root agent cannot remove it
  unnoticed.

**With the real check** (second run, the same day; the image does not carry it, so
the test installs the program, the PAM lines and the sudoers file):

- Everything above holds with `recagent-check` in the place of the stand-in.
- The person's own terminal remembers their sudo as before. A sudo in a mark is
  checked every time, also on a terminal that remembers the person's.
- A sudo inside the sudo of a mark leaves the mark without the fix of hole 4. With
  it, it stays and dies with `cgroup.kill`.
- The check says no without the group, with `ptrace_scope` 0, for root, in
  another uid's mark, in a user namespace and outside a mark.
- **Left for the launcher:** without a terminal, an unmarked program with the same
  parent and session as the agent still gets root from its record (hole 6).

**With the launcher** (third run, the same day, copied into the same image):

- `recagent run` gives a program root through `sudo -n`, with and without a
  terminal; the same `sudo -n` beside it is refused. Hole 6 is closed: right after
  a launched sudo, an unmarked sudo of the same parent is refused in both cases.
- The program is in a mark, with a session and terminal of its own and the
  person's groups. Arguments, environment, folder, umask, streams and exit status
  pass unchanged, and none of them shows in systemd, on the disk or in the journal
  beyond the program's name.
- The record is written before the program runs, and its end after. A daemon that
  ignores SIGTERM ends with the mark, and the mark ends when the client is killed.
- Refused, each with its reason: root, an account outside `wheel`, `no_new_privs`,
  a user namespace, a smaller bounding set, `ptrace_scope` 0, and a caller in a
  mark. Forty silent connections and garbage kept nobody waiting.
- Not tried: a caller in a container.

**On LevitateOS** (the published 1.2, a desktop install, systemd 262, the same day,
with the check and the launcher copied in): every probe answers as on EmberOS,
but for three that EmberOS could not answer or failed.

- polkit: a rule can let a marked caller through by its process, and a login
  session is still asked.
- journald can seal once a key is made. No key is made today, so there as well
  root in a mark can delete a record unnoticed.
- A caller in bubblewrap is refused, for its `no_new_privs`.

**With the list and the stop switch** (2026-12-22, both systems, all 28 probes of
the launcher and of seeing and stopping hold): the stop ends every process of a
mark, root children, programs deaf to SIGTERM and a root shell of `sudo su -`
too; no mark gets by that starts at that moment; it works from a sandbox, a user
namespace and a mark; another account can neither stop nor resume. The ledger
makes a sudo in a mark about 22 ms slower. The first runs found that the stop
could end its own service while a sudo of the AI was open; it now knows its own
units. Not run: a real restart while off (only the file on the disk), the
notice on a desktop.

AcornOS has not been run.

## 14. Events: an agent that starts by itself (the owner, 2026-12-22)

**Written** (2026-12-22, `tools/recagent`), in no image yet. "When this happens on the computer, start that agent program with
these instructions", with nobody there. Example: "if nginx fails, start Claude
Code, let it fix it, and message me what it did".

**Who does what (decided):**

- **recagent** keeps the rules, watches for the events and starts the agents. It
  works with nobody signed in, no agent program connected and recmcp not running.
- **recmcp** is where an AI sets rules up: a tool that adds, shows, tries and
  removes them. It hands each to recagent and keeps nothing itself. The person
  can do the same by hand with `recagent rules`.
- **Each rule says how far its agent may go:** `look` or `fix`, below. `look` is
  what a rule gets when it does not say.

The way of one event: event, rule, limits, record, message "started", agent,
record, message "ended".

### A rule

| Field | What |
| --- | --- |
| name | one per account, to show and remove it by |
| event | what wakes it, and a filter: `service_failed` for `nginx.service` |
| agent | a program recagent knows how to start without a person (Claude Code, Codex, OpenCode and so on), or any command, as a list of arguments, that reads its instructions on standard input |
| instructions | the task, in the words of the person or their AI |
| may | `look` or `fix` |
| limits | the longest run, the shortest time between two starts, the most starts in 24 hours |

- The rules are root's files under `/var/lib/recagent`, one set per account. The
  account can read its own and cannot change them. A rule also ends when its
  account is gone.
- **Adding or changing a rule needs root,** because a rule is power for later. An
  AI in a mark has it already, so nobody is asked. A program outside a mark gets
  a refusal that names the command. Removing one, and turning all off, needs no
  root: taking power away is always safe (section 5).
- A `fix` rule works only while its account is in `wheel`, checked at each start.
- The rule is written as it was asked for, and shown in full by `recagent rules show NAME`.
  A new rule is recorded and messaged, like a new mark.

### The events

First the four recmcp has: `service_failed`, `root_fell_back`,
`release_available`, `disk_nearly_full`. The code that notices them is in recmcp
(`src/events.rs`) and runs only for a connected program. It must exist once, for
both. It stays in recmcp: `recmcp events` prints them, and recagent's watcher runs
that as an account without rights and checks every field again.

An event carries names, numbers and times from fixed fields, never text from a
log. recagent gives the agent the instructions first, then the event, marked as
data.

An event that comes while its rule's agent runs starts no second one. What held
already when recagent started counts once per restart of the computer, so that a
service that fails at each start is not missed.

### `fix`

The agent runs in a mark as if the person had started it: root through `sudo`,
the same record, the same kill switch. The start does not come over the
launcher's socket, so there is no caller to check. The rule, which only root can
write, stands in its place. Everything else is the launcher's one way of starting
a mark, not a second one.

### `look`

No root: no mark, not the group `agentmark`, `NoNewPrivileges=yes`. It reads what
the person can read, finds the cause and says it.

**That alone is not enough.** The agent runs as the person, and a program of the
person can get out from under it:

- It asks the person's own systemd (`systemd-run --user`) for a program without
  these limits, and that one asks the launcher for a mark. Then it has root.
- It writes a line into `~/.bashrc`, a git hook or an agent program's settings,
  and waits for the person or a later `fix` agent to run it.

- It goes through another process of the person: `/proc/PID/root` leads to the
  real files, whatever its own view of them is.
- It writes into the person's open terminals (`/dev/pts`) or into `/dev/shm`, which
  `PrivateDevices=` leaves shared.
- It signs in to the computer itself with the person's SSH key.

**The walls** are properties of the unit root starts (`tools/recagent/src/look.rs`). The
first program inside tries them before the agent starts, and starts nothing when
one does not hold. The scenario `agent-mark` tries each way out against them;
`agent-look` is the earlier test of the idea with a stand-in:

- **Its own processes only:** `PrivatePIDs=` (systemd 257 or later). Without it the
  read-only home means nothing.
- **An empty `/run`** but for what is named, so a socket nobody thought of is not
  there; no Unix sockets (`RestrictAddressFamilies=`), and no `io_uring`, which
  makes sockets past that filter.
- **The home is read-only,** and `~/.ssh` is not there. An agent program that recagent
  knows gets a private copy of its settings and sign-in in memory (`src/agents.rs`),
  gone at the end. Any other command has to work without writing in the home. The
  test's throwaway layer over the home would spare that table, but it hands the
  program the real sign-in to renew, and a renewal that is thrown away can sign
  the person out. The copy has none to renew with.
- **Private** `/tmp`, `/dev`, `/dev/shm` and IPC, no `/dev/pts`; the rest of the system
  is read-only, the folder of the homes too (`ProtectSystem=strict` leaves it
  writable); no connections to the computer's own addresses.

**What it costs:** no system bus, so `systemctl status` does not work. The journal
does. recagent gives the agent the unit's state with the event.

**Which agent programs** (their real programs, with a stand-in for the model): Claude
Code and Codex work in `look` and in `fix`. OpenCode needs a server of its own on
this computer, which the walls close, so it gets `fix` only. A sign-in that has run
out fails the run, until the person uses the program again.

**Known ways past the walls:** a named pipe in the home folder can be written to,
although the folder is read-only; and a container or virtual machine of this
computer with an address of its own can be reached over the network. A model that
runs on this computer cannot be used.

**Tried on 2026-12-22 on EmberOS** (1.2, systemd 257, `agent-look` in a virtual
machine): every way out it tried is stopped, the person's systemd included, and
each works with `no_new_privs` alone. Not tried: the launcher itself, which
that image does not carry; LevitateOS (systemd 262); real agent programs.

It still reaches the network, which it needs for its model. So a misled `look`
agent can send away what the person can read. `look` protects the system, not the
person's secrets.

### Hole 3, answered

Anybody who can make a service fail can wake the agent, and the text it then reads
may be theirs. No list of allowed operations: the person chooses per rule.

- `look`: a misled agent changes nothing on the system, once the walls above hold.
- `fix`: a misled agent is root. The person took that risk for this rule. What
  is left is the filter (one named service, not every one), the limits, the
  record and the messages. The tool says this when it makes such a rule.

### Limits

Each start costs the person's own provider plan: the agent uses the sign-in of
their account. A service that fails all the time, or an agent whose repair fails
the service again, must not start agents without end.

- Suggested: 20 minutes for a run, 10 minutes between two starts, 3 starts in 24 hours
  for a rule. One agent per account at a time; the others wait.
- A rule that reaches its limit says so once, by message, and rests until its
  oldest start is 24 hours ago.
- A run that takes too long is ended, with everything in its mark.
- The kill switch ends these agents too, and no rule starts one until it is turned
  back.

### Telling the person

recagent itself sends "started" and "ended", with the rule, the event and how it
ended, through what `sudo recmcp messages ntfy` set up. So a misled agent cannot
leave them out. The agent adds in its own words what it found, with `tell_person`.
Without a channel the record and, for administrators, the login screen (section 5)
have it, and the tool says so when a rule is made. recagent must send without recmcp running as a
server; a command of recmcp that sends one message is enough.

### Starting an agent program with nobody there

- Each has its own way to run once without questions (such as `claude -p`), kept
  in one table in recagent. To check per program: that it asks nothing, that it
  ends, and that its sign-in works with nobody signed in (a sign-in kept in a
  desktop keyring does not).
- Its environment is made from the account, never from a session: home, name,
  shell, `PATH`. It starts in the home folder.
- An expired sign-in ends the run, and the "ended" message says it.

### Order

1. `look` walls: test on a machine what a program of the person can still reach,
   and which agent programs work inside them.
2. The rules, `recagent rules`, the watcher and the limits, with `service_failed`
   and a stand-in for the agent.
3. `fix` through the launcher's own start. Needs the kill switch and the record
   (section 12, step 4) first.
4. The messages, then recmcp's tool, then the other three events.

**Open:** events by the clock ("every night at 4"); events that other programs
bring; where the shared event code lives. (AcornOS and AcornOCI are written in section 15 below.)

### What was tested (2026-12-22)

`agent-mark` passes in a virtual machine on LevitateOS 1.2 (88 of 107 probes hold)
and EmberOS 1.2 (85), with the launcher, the stop switch and the event part. The
18 marked `hole` show that holes 4 to 11 of section 11 are real on both systems;
what is done about each stands there. On EmberOS sealing the journal does not
work, so the record does not rest on it; polkit and bubblewrap are not there to
try. Not tested yet: a real failing service through
`recmcp events` (the test imitates the events), and a real agent program that is
signed in. Both are tried on the finished systems.

## 15. AcornOS and AcornOCI (2026-12-24)

The same commands, words and behaviour as on LevitateOS and EmberOS. AcornOS has
OpenRC and doas there, so three things under it differ: how the AI gets root,
who starts and ends a mark, and how the walls of `look` are made. AcornOCI, the
container, gets the same; what a container changes about it is in its own part below.

**Status:** written, in no image yet. For AcornOCI the probes of `agent-mark` ran on
2026-12-25 in containers of the published 1.1 image, with the new programs, sudo-rs and
their settings put in. On AcornOS nothing has run yet.

### Root: sudo-rs beside doas

The doas of AcornOS is Alpine's 6.8.2, built `--without-pam`: there is no step to
put the check in.

| Way | What it takes |
| --- | --- |
| **sudo-rs (chosen)** | One package of Alpine's, 1.4 MB, with PAM. 0.2.16, the version the other two systems have, so the check, the settings of marked processes and the ledger's step are used as they are. |
| doas built with PAM | We build and keep up a set-user-ID program ourselves, and patch it: it refuses `-n` before it asks PAM, and agents use `-n`. |
| doas with a rule for the group `agentmark` | No PAM. But doas counts a process's real group too, so a set-group-ID file that an AI leaves behind gives root outside every mark, also after `recagent stop`. |

- The person's doas stays as it is. They get a `sudo` too, which asks their
  password.
- sudo's PAM file uses Alpine's `base-session-noninteractive`, as Alpine's own `su`
  does. It has no `pam_elogind`, so root stays in the mark (hole 4) with no
  exception to write.
- recagent's texts say `sudo`, as elsewhere. Only recmcp's own commands are typed
  with `doas` (`doas recmcp messages ntfy`, `doas recmcp allow …`), because recmcp
  there goes by doas.
- **recmcp in a mark goes by sudo.** Its root helper runs in a control group of its
  own, `/recmcp.PID`, so that a caller cannot cut a change off. With sudo the ledger
  sees that group start, and `recagent stop` ends it, as it ends the helper's unit on
  LevitateOS. Only an administrator gets a mark, so sudo needs no rule of recmcp's.
  Outside a mark recmcp keeps using doas, and what it tells the person to
  type stays `doas`.
- **To know:** an AI that types `doas` in a mark is asked for the password. The one
  exception is recmcp's helper when the person gave recmcp a grant: doas starts it
  without one, within the grant, and the ledger does not see it.

### Marks: recagent makes them itself

- The syslog does not name the unit on a line, so each `sudo` in a mark leaves
  `recagent: sudo of NAME in UNIT` in `/var/log/messages`.
- One OpenRC service, `recagent`, in the default runlevel. It listens on the same
  three sockets and starts the same launcher, stop switch and watcher for them.
- A mark has the same name and place, `/agent.slice/agent-<uid>-<n>.service`, in
  the cgroup tree that OpenRC mounts. So the check, `list` and `stop` find it in
  the same way.
- `run` asks for the person's password here too (2026-12-27, section 3).
- The program starts inside its control group. When it ends, or the command does,
  the rest gets SIGTERM, and ten seconds later `cgroup.kill`.
- The ledger (hole 7) compares OpenRC's services in place of units: those that
  run, the files in `/etc/init.d` and the links in `/etc/runlevels`. `recagent stop`
  stops them with `rc-service`. It counts recmcp's `/recmcp.PID` groups too, and ends
  those with `cgroup.kill`. **To know:** a change that recmcp was making can then be
  left half done.
- The notice at sign-in is the same file.
- What an agent of a rule says is in `/var/log/messages` under `recagent-NAME`.
- **To know:** systemd also locks up the launcher and the watcher themselves.
  Here they are ordinary programs of root's.

### Rules

The four events come from `recmcp events`, which has them on AcornOS already. It
runs as an account of its own without rights. `fix` is a mark. A service that
fails when somebody starts it by hand makes an event too: OpenRC does not note the
failure, so recmcp takes it from a service that leaves `starting`, is not up and does
not wait for another one. A start cancelled with Ctrl-C counts too.

### `look` without systemd

recagent builds each wall itself, as root, before it becomes the person. The first
program inside tries them, as now, and starts nothing when one does not hold. The
kernel of AcornOS has all that this needs.

| Way out (section 14) | Wall on AcornOS |
| --- | --- |
| Root through a set-user-ID program, a namespace | `no_new_privs`, no capabilities, a system call filter |
| Another process of the person, `/proc/PID/root` | a process namespace of its own |
| `~/.bashrc`, git hooks, settings | the whole file system read-only |
| Sockets in `/run`, abstract sockets, `io_uring` | an empty `/run`; the filter refuses Unix sockets and `io_uring` |
| Terminals, `/dev/shm`, `/tmp` | a small `/dev` without `/dev/pts`; the others new and empty |
| Signing in to this computer with the SSH key | no `~/.ssh`; a filter on the control group refuses what goes over `lo` |

The ways past the walls that section 14 names stay the same. `bubblewrap` could
make the file part, but not the `lo` wall, so it would be one more package for half
the work.

### AcornOCI

AcornOCI is a base image for any container (the owner, 2027-01-02), and recagent does two things in it.

**It looks after the container, by itself.** The image's entrypoint is `recagent serve --`. It starts
recagent's service and then becomes the container's command, which so has process number 1, the
signals, the terminal and the exit status it has on any base image. No option of the engine is needed.

- When `recmcp events` tells that a disk is 90% full, the first of `claude`, `codex` and `opencode` that
  root finds is started. Nobody adds a rule, is asked or gets a message. What it did is in `podman logs`.
- It runs as root of the container, in no mark, with the container's environment, where its key can be.
  The container is the wall around it. Whoever can fill the disk can wake it, and may have written what it reads.
- A container shares its disk with the computer. Nothing is started when the container's own files on that
  disk are less than 1 GiB and less than a tenth of what is used.
- At most 20 minutes a run, 10 minutes between two starts and 3 starts in 24 hours, also over restarts
  (`/var/lib/recagent/repairs`). A disk that stays full is looked at again every 10 minutes.
- `recagent stop` ends it and keeps it off; `recagent resume` turns it on.
- An image on top that sets an entrypoint of its own begins it with `/usr/bin/recagent serve --`. A container
  that starts as another account than root runs its command alone.

**It starts an agent for a person,** as on the other systems. The rest of this section is about that.

A container has no init, no sign-in and one account, `acorn`, without a password.

| | In the container |
| --- | --- |
| The service | recagent is the container's own command, or runs beside it. It listens, starts and watches as on AcornOS, and collects ended processes. |
| `run` | `podman exec -it acornoci recagent run codex`. An `exec` is root; recagent becomes `acorn` first, as recmcp does. The AI gets root of the container without a password, and the start asks for none (2026-12-27): `acorn` has none, and the command comes from outside. |
| The person's own terminal | `sudo` as `acorn` asks for a password, and there is none to give. The person is root through `exec`, as now. For this `acorn` joins `wheel`. |
| An AI that comes in through recmcp | Is in no mark and gets no root, as now. |
| `list`, `stop`, `resume` | The same. |
| The notice at sign-in | Shown by a login shell: `podman exec -it acornoci sh -l`. |
| What an agent of a rule says | In `podman logs acornoci`; there is no `/var/log/messages`. |

**The four events.** They come from the container's recmcp, which gets `events` and
the messages to the person for this. That is work in recmcp: both are in its build
for full systems only, so the disk event and the messages have to be cut loose from
the parts for services, roots and releases. No new program or package.

| Event | In the container |
| --- | --- |
| `disk_nearly_full` | Yes: the disk under the container and its volumes. It is the computer's disk, so the cause can be outside the container. |
| `service_failed` | No: nothing starts services there. |
| `release_available` | No: a container is replaced by a newer image from outside, and recupdate is not in it. |
| `root_fell_back` | No: there is one root and no start. |

`recagent rules` offers the one that can happen.

**The container is made with one option more.** Engines give a container its control
groups read-only, and a mark is one. With Podman:

```
podman run -d --systemd=always --restart unless-stopped --name acornoci \
  -v acornoci-home:/var/home/acorn ghcr.io/levitateos/acornoci recagent serve
```

`--systemd=always` makes them writable and keeps SELinux on. Podman does not take it
together with `--init`, which is not needed then. In a container made without it all
else works as now, and `recagent run` says what is missing. The other way was marks
without control groups, but then `stop` could miss a process of root's.

**`look`.** The kernel gives a container no namespaces of root's and no BPF, so two
walls differ:

- Other processes: a user namespace, and Landlock for signals (Linux 6.12 or newer on
  the computer; with an older one `look` does not start and says so). The AI can see
  the names of the container's other processes, and nothing in them.
- **To know:** the `lo` wall cannot be made there. A `look` AI can reach a network
  service that somebody runs in the same container. The image has none.

**To know:** whether programs of `acorn` may attach to each other (`ptrace_scope`) is a
setting of the computer, often 0, and a container cannot change it. The check does
not ask for it there, or `run` would give no root on such computers. So another
program of `acorn`, also one started through recmcp, could take over a marked AI and
its root. That is root of the container, not of the computer.

**To know:** rules and records are in the container. They stay over a restart, and
are gone when the container is replaced.

**Tried** (rootless Podman 6.1.4 on Rocky 10, SELinux on; Podman's system call filter
rewritten shorter, with the same refusals): a mark is made, `acorn` cannot leave it,
`cgroup.kill` ends all in it; Alpine's sudo-rs gives root there and root stays in the
mark. From inside the user namespace and Landlock, a signal, ptrace and
`/proc/PID/{environ,mem,root}` of another process of the same account are refused.
**Not tried:** Docker, which needs its own way to writable control groups.

### How it is proven

`agent-mark` gets the probes of the launcher, the stop switch, the rules and every
row of the table above on AcornOS, on an installed system. The same scenario runs
again on LevitateOS and EmberOS. The `container` scenario gets the same probes for
AcornOCI, in a real container under Podman.
