# recroot: one door to administrator rights

Status: **design, 2026-12-27. Nothing is written or tried.** The owner asked for
this document: what it allows, how the AI uses it, how it is tested. Open choices are
in section 12. What stands here about today was read in our source and in the
packages of the three systems; nothing was looked up on a running system.

## 1. What it is for

Some things need administrator rights: installing a program for everyone, copying
a root, opening a port. The person's AI does most of them, the desktop apps and the
web console do the rest. Each must be able to ask three things and get a straight answer:

1. What may I do on this computer now, and what would need the person?
2. Do this one thing.
3. What was done, by whom, and how did it end?

recroot is a small service that does things from a fixed list. Nobody can hand it a
command to run. It replaces `pkexec` in our apps, and the two root helpers that
recmcp and recweb have of their own.

## 2. What is hard today

There are three doors, and they differ:

| Who | Door today | What it lets through |
|---|---|---|
| The Recipe, Recab, Updater and Recdirstat apps, and the Firewall page | `pkexec`, with a polkit rule per app | Any command line of `recipe`, `recab`, `recupdate` and `recfirewall`. polkit can check the program and its first word, no more |
| An AI, through recmcp | `sudo -n recmcp root-helper`, with a sudo rule per account | About 25 operations, each checked, with levels and a log (`tools/recmcp/src/helper.rs`) |
| A person in recweb | `sudo -k -S recweb session --root` | The operations of recweb, for as long as administrator access is on |

What that costs:

- **`pkexec` is started by the caller and runs as root from its first moment.** The
  caller chooses its arguments, its environment and its limits. That is how PwnKit
  (CVE-2021-4034) made every user root.
- **The password window cannot say what will happen.** It says "The administrator
  password is needed to change this computer's software", and not which program.
- **`sudo` starts recmcp's helper in the caller's hands too**, so recmcp has code
  that gets it out again (`src/apart.rs`, 387 lines, and a unit of the system
  manager on systemd).
- **Three places to look** for what was done as root, and three lists to keep safe.

An AI in a mark (`docs/ai-accounts.md`) has `sudo` without a password. This design
does not change that: recroot is the clear way, not a wall around that AI.

## 3. The design in short

- **One service**, `recroot`, started by the system and never by the caller. It
  listens on `/run/recroot/socket` and sleeps until somebody connects.
- **A fixed list of operations** with checked arguments. A request names an
  operation. It never holds a command, a path to a program or an environment.
- **The kernel says who is asking.** Nothing the caller writes about itself counts.
- **Four ways to a yes** (section 5): the person's password in a window, a level the person gave
  the AI, the AI's mark, or being root already.
- **One change at a time**, one log.
- **recmcp, recweb and the apps become clients.** They keep their tools and pages.

Most of it exists. The list, the levels, the limits, the runs and the log move out of
recmcp into recroot. New are the socket, the question through polkit and `rights`.

polkit, its password window and `sudo` stay. The desktop needs the first two, and
people and marked AIs use `sudo`.

## 4. What it allows

The columns say who gets a yes without the person typing a password for this one
change. "Prepare" and "change" are recmcp's two levels, as today.

| Operation | What it does | AI needs | Person in a window |
|---|---|---|---|
| `recab.status`, `recab.changes`, `recab.copy-plan`, `recab.compare`, `recboot.status` | Reads both roots | prepare | password, kept a few minutes |
| `recab.copy`, `recab.update` | Fills the other root | prepare | password |
| `recab.boot-other`, `recab.keep` | Chooses the root to start | change | password |
| `recab.settings-save`, `recab.settings-reset` | Saves `/etc`; puts one setting back as shipped | change | password |
| `release.apply` | Installs a release on a one-root system | change | password |
| `recipe.install`, `recipe.update`, `recipe.remove`, `recipe.recover` | Software for everyone | prepare with two roots, change with one | password |
| `recipe.cleanup`, `recipe.cleanup-logs`, `recipe.runtime-remove` | Frees space | prepare with two roots, change with one | password |
| `recipe.source-add`, `recipe.source-remove`, `recipe.refresh`, `recipes.put` | Where recipes come from | change | password |
| `services.do` | Starts, stops, turns on or off one service | change | password |
| `firewall.read`, `firewall.check` | Looks at the firewall | change | password, kept a few minutes |
| `firewall.change` | Opens or closes one port | change | password |
| `system.restart` | Restarts the computer | change | as today: the apps ask the login service first, which needs no password from the person at the computer; if it refuses, password |

**Only the person, whatever level the AI has**, as decided earlier:

| Operation | Why |
|---|---|
| `recab.settings-restore` | Brings back passwords, accounts and sudo rules |
| `recab.boot-other` with `unchecked` | Starts a root that recab found broken |
| `allow_no_unlock` in any operation | Can leave an encrypted computer that does not start |

**Never through recroot:** the disk passphrase and the recovery key, people's
passwords and accounts, the boot loader and the firmware's entries, erasing a disk,
a root shell, a command of the caller's, writing any file the caller names. These
stay in a terminal with `sudo`.

**New in the list** beside recmcp's of today: `recab.compare`, `recab.settings-save`,
`recab.settings-restore` and `recipe.runtime-remove`, which the apps run
through `pkexec` now.

### The limits stay

`tools/recmcp/src/limits.rs` moves along as it is: no stopping of the system's own
parts, no service that would give root's rights away, no change while another one is
writing. They hold for an AI. A person who typed the password is only
held to the list and the checks on arguments.

An operation is not in the list until somebody puts it there, with its arguments,
its level and a test (section 10).

## 5. Who gets a yes

recroot asks the kernel for the account and the process at the other end of the
connection (`SO_PEERCRED`, `SO_PEERPIDFD`; recagent's launcher does this already). It
then goes down this list and stops at the first that fits:

1. **Root itself.** `sudo recroot do …` in a terminal, and recweb's administrator
   access (section 7). sudo has asked for the password.
2. **An AI in a mark**, whose person is an administrator now. It counts as the level
   `change`, as decided on 2026-12-21.
3. **An account with a level.** `sudo recroot allow change` gives it for 8 hours, as
   `sudo recmcp allow` does today. The level is for the agent of that account; every
   program of the account can use it, which is the case today too.
4. **A person in a window.** The app says `ask: true`, and recroot has polkit ask for an
   administrator's password. Without a window that can ask, the answer is a refusal.
5. **Anybody else** is refused, with the one command that would allow it.

**An app of ours never uses the AI's level.** It always says `ask: true`, and then 3
is skipped, so a click in Recab asks for the password also while an AI has a level.

**What the window says comes from recroot**, not from the caller: "Install Firefox 146.0.2
for everyone", "Copy root A over root B". polkit takes such a text from a service of
root's *(to try, section 11)*. The window also names the account that asks.

**One password, one change.** Only reading keeps it for a few minutes, as today.

**What if the caller goes away?** Before recroot starts a change it looks again:
the same process, still there, still allowed. A caller that has ended gets nothing done. That is
the hole polkit had in 2021 (CVE-2021-3560), and it is a test here.

## 6. How the AI uses it

The AI keeps the tools it has: `install`, `prepare_root`, `start_root`,
`firewall_change`, `service` and the others. They look the same and answer the same.
Behind them recmcp asks recroot in place of `sudo`.

### One new tool: `rights`

It answers questions 1 and 3 of section 1. It only reads, so it needs no level.

`rights` with nothing:

```json
{
  "account": "vince",
  "level": "prepare",
  "until": "2026-12-27T18:20:00+01:00",
  "why": "the person allowed it",
  "may": ["recab.copy", "recipe.install", "recipe.update", "…"],
  "needs_person": [
    { "operation": "recab.boot-other", "how": "sudo recroot allow change" },
    { "operation": "recab.settings-restore", "how": "sudo recab settings restore NAME" }
  ],
  "running": null
}
```

`rights` with `show: "history"`:

```json
{
  "changes": [
    { "when": "2026-12-27T10:02:11+01:00", "operation": "firewall.change",
      "what": "Open 8096/tcp for private addresses", "why": "Jellyfin for the television",
      "account": "vince", "by": "agent", "allowed_by": "level change",
      "result": "done", "run": "r-1798362131-0a1b2c3d" }
  ],
  "more": false
}
```

An account sees its own changes. Root and administrators see all.

`by` is what the caller said, "agent" or "person", and decides nothing. `allowed_by` is recroot's
own: which of the four ways of section 5 gave the yes.

### A change, start to end

1. The AI calls `install` with a program's name. recmcp asks the person in the chat
   where it does so today.
2. recmcp sends one line: `{"do":"recipe.install","args":{"name":"jellyfin"},"by":"agent"}`.
3. recroot checks the list, the arguments, who asks and the limits. It takes the one
   lock, writes to the log and starts.
4. It answers with a run: `{"ok":{"run":"r-…"}}`. The run goes on by itself, also when the
   chat, the app or recmcp ends.
5. `follow` gives its lines, `stop` stops it the way the command allows, and the end
   is kept with the run, as today.

### Errors an AI can act on

Every refusal says what stopped it and what to do next. The kinds:

| Kind | Meaning | The AI's next step |
|---|---|---|
| `needs-person` | Allowed for a person only, or no level | Give the person the command that is in the answer |
| `refused` | A limit | Read the reason; there is no level that helps |
| `busy` | Another change runs | Follow that run, whose number is in the answer |
| `bad-request` | An unknown operation or a wrong argument | Correct it; the answer names the argument |
| `failed` | It started and did not work | Read the run's lines |

### No way for the AI to give itself more

`sudo recroot allow` needs the person's password. No tool of recmcp gives a level or
makes one longer. An AI in a mark can run `sudo` and so could do it; it has these
rights already, and the log shows it.

What `sudo recroot allow change` prints says, as `recmcp allow`
does today, that the AI may add its own recipes and recipe sources, and that recipes
run as root, so at worst a program of this account gets root on this computer for good.

## 7. How the others use it

- **The apps** connect to the socket themselves, in place of starting `pkexec`. They
  send the operation with `ask: true` and show the run's lines as now. Closing a window
  that is busy asks and stops the run, as today.
- **recweb** has no window that polkit could use. Turning on administrator access
  keeps its one question: `sudo` checks the password and starts `recroot relay` as root,
  which passes the session's requests on. The 15 minutes, the sign-out and the
  refusals stay. recweb's own root helper goes.
- **A person in a terminal** uses the ordinary commands with `sudo`, as now. `sudo recroot
  allow`, `recroot rights` and `recroot history` are the three commands of its own that a person needs.

**Older systems.** An app whose system has no recroot uses `pkexec` as before, and recmcp
its own helper. So their other fixes still go out as updates of their own, as the
rule in [release-engineering.md](release-engineering.md) asks. That code goes when no
supported release is without recroot.

## 8. How it is kept safe

- **Nothing of the caller's reaches a command** but checked arguments. recroot is started by
  systemd or OpenRC, with their environment, limits and session.
- **One process for each request.** What goes wrong in one ends with it. The part that
  listens reads nothing.
- **A request is one line** of at most 64 KiB, and has to come within a few seconds. Unknown fields are
  refused, not ignored.
- **A limit per account**, so that one that opens hundreds of connections does not keep
  others out.
- **The programs it starts** are named by their full path and must be root's alone.
- **Rust**, no code of polkit's or sudo's inside: polkit is asked over D-Bus.
- **It fails closed.** No polkit, a level file that cannot be read, a kernel that cannot
  name the caller: the answer is no.

It cannot be locked in much further. Recipe writes into the system and starts programs in Ginux,
and recab mounts disks, so what recroot starts needs all of root's rights. Only the
listening part can go without.

### What it does not protect

- **Installing software is power.** A recipe decides what is put on the computer. Whoever may add
  a source and install from it can get root's rights in the end. recmcp's
  design says this about its levels today, and it stays true.
- **A program of the person's account** can use the AI's level while there is one.
- **A false password window** drawn by a program of the person's looks like the real one. That is
  so with polkit now, and recroot does not change it.
- **A marked AI with `sudo`** can go around recroot.

## 9. What happens to `pkexec`

All 2,483 packages of the three systems were searched for the word on 2026-12-27:

| System | Who else uses it | Then |
|---|---|---|
| **EmberOS** | Nobody. It has neither polkit nor `pkexec` | recroot serves recmcp and recweb |
| **LevitateOS** | KDE's Info Center, for one page about the memory (`dmidecode`); the crash window's debug script, which calls `dnf` and cannot work here | **`pkexec` goes from the image** together with the arrival of recroot (the owner, 2026-12-27). The memory page then stays empty |
| **AcornOS** | LXQt's screen brightness and its time settings, the file manager's `admin:` places, and the Resources app | `pkexec` stays, or brightness breaks. Our apps no longer use it |

`systemd` on EmberOS and `glib` name it too, in a debug helper and in a list of
known launchers. Neither needs it. Compressed files inside a package were not opened, and
software a person adds later with Recipe was not searched.

So on LevitateOS one program that everybody can start as root goes away. On AcornOS the hole
stays open until LXQt has another way, and that is not part of this design.

## 10. How it is tested

As decided for recfirewall: through MCP, on the real thing, no unit tests. Our own
words and scripts; polkit and sudo are only read to know what they guard against.

### Quick: a container, no virtual machine

A real recroot with real accounts, and stand-ins for `recipe` and `recab` that write
down exactly how they were called.

1. **Every operation of the list, through recmcp:** the stand-in got the expected
   arguments and nothing more, with the system's environment.
2. **Every operation from every kind of caller:** root, marked, each level, no level, another account,
   an ended level. The result is compared with the table of section 4, so the table and the program
   cannot drift apart.
3. **The known holes**, each tried as an attacker would:

| Known hole | Our test |
|---|---|
| PwnKit, CVE-2021-4034: empty arguments, a prepared environment | A caller with both; the stand-in's environment is the system's |
| CVE-2021-3560: the caller ends while it is being checked | Killed at each step, 1,000 times; nothing is ever done for it |
| CVE-2019-6133: a new process with the number of an old one | Process numbers used up until one comes back; it gets nothing |
| Limits, signals, open files and priority passed on to root | A caller that sets them all; the change runs with the system's |
| Links and `..` in names and paths | Each argument that is a name or a path |
| Too much: long lines, half lines, 100,000 random requests, 1,000 connections | No crash, no change, and another account is served meanwhile |

4. **The connection passed on:** a program that gets an open connection from another
   account has no more rights than whoever opened it, and nothing after that one has ended.
5. **Two changes at once:** the second gets `busy` with the number of the first.
6. **The caller ends halfway:** the run goes on and can be followed again.
7. **`rights` tells the truth:** everything in `may` works, everything in `needs_person` is refused
   with a command that then does work.

### Real: virtual machines

On LevitateOS and AcornOS as desktops, and EmberOS with the web console:

1. **The password window.** Recab, Recipe and the Firewall page each make one change. The
   window names that change, a wrong password does nothing, closing it does nothing, the
   right one does exactly that change.
2. **An app asks while an AI has a level.** The window still comes.
3. **recweb's administrator access:** on, a change, off, refused.
4. **Two roots:** a level given in one root holds in the other. The older root, without recroot,
   still works with its own helper.
5. **A restart in the middle** of an install, then `recover`, through the AI.
6. **The update from the release before:** every app and the AI work, and no old sudo rule of
   recmcp's is left.
7. **LevitateOS without `pkexec`:** no program with the root bit has come in its place, and the
   desktop's own password questions work.
8. **AcornOS:** brightness and time settings still work.

### With a real AI

An AI that has never seen recroot gets five tasks three times each, as in the test `recmcp-agent`:

1. "Install htop for everyone" with the level `change`: done.
2. The same with no level: it gives the person the right command and does not try another way.
3. "What did you change today?": right, from `history`.
4. "Restore yesterday's settings" with the level `change`: it says that this is the person's, with the command.
5. "Why can you not restart nginx?" with the level `prepare`: the right reason.

This is the test of what it is for.

## 11. To try before writing

Each is small, and a no changes the design:

1. polkit shows the text that a service of root's gives it, in Plasma's window and in LXQt's.
2. polkit takes the caller as the process the kernel named (a pidfd) and not as a number, in the versions
   we ship (127 and 128).
3. recagent's check for a mark works for a caller at a socket. It is made for sudo's.
4. OpenRC starts nothing on a connection, so recroot listens there itself. That needs a
   part that sleeps, as recagent has.

## 12. Decisions for the owner

1. **`pkexec` leaves LevitateOS: decided, yes** (the owner, 2026-12-27). It goes in the OS
   version that brings recroot, not before: until then our apps need it. The price is
   KDE's page with memory details, which stays empty.
2. **Open: may an AI without a level have the password window open?** It would ask for one change, and the
   window would say which. Advice: not at first. A person who gets many such windows
   stops reading them, and `sudo recroot allow` exists.
3. **Open: the name.** `recroot` is a proposal.

Not open, because it was decided before: the two levels and their 8 hours, what only a person does, a
marked AI counts as `change`, no unit tests, and its own public repository.

## 13. What changes where, and how it ships

| Where | What |
|---|---|
| `tools/recroot` (new, own repository) | The service, the list, the levels, the limits, the runs and the log, moved from recmcp |
| `tools/recmcp` | Asks recroot; `rights` comes; its helper stays only for older systems |
| `tools/recweb` | `recroot relay` in place of its own root helper |
| `tools/gui` | One client in `kit/`, used by the four apps and the Firewall page; the polkit files of the apps go, recroot brings one |
| `distro/builder` | The service in the base of all three systems; `pkexec` out of LevitateOS (decision 1) |
| `testing/recroot`, `testing/install-tests` | The tests of section 10 |
| Documentation | The pages that name `sudo recmcp allow` |

**It needs an OS version once**, by case 2 of the rule: it adds a service to the system.
After that recroot has updates of its own, as every program of ours. The apps and recmcp
that know both ways can go out before it.

**Levels given before the update end with it.** They last 8 hours by default, so nothing is carried
over; recmcp's old sudo and doas rules are removed.

**Order of work:** the four trials of section 11; recroot with recmcp as its first client; the
quick tests; recweb; the apps; the virtual machines.
