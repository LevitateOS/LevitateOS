# AI accounts: each person's AI has its own account

Status: design, 2026-12-21. Nothing built. The owner decided what has friction
and what has none (section 9); the open questions are in section 10.

## 1. What it is for

These systems are built to be run, maintained and administered by the person's
own AI (`AGENTS.md`, `docs/product-handoff.md` §1a). Today the AI runs as the
person, and everything that needs root stops at a password: `sudo` asks it, or
recmcp needs a grant that the person gives with `sudo recmcp allow …`.

That password is the friction these systems exist to remove. The person should
not have to approve what their AI does as root, one command at a time or one
grant at a time. When the AI gets something wrong, recab brings the system back;
a question in the chat was never the safety.

Two things are wanted together (the owner, 2026-12-21):

1. The AI can do everything that needs `sudo` today, and nobody is asked.
2. One person's AI can never reach another person.

They pull against each other: whoever has root can reach every person. This
design settles it with one rule, in section 2.

## 2. The rule

**An AI account has exactly its person's power, without the password. Never
more.**

- Each person has an AI account beside their own: `vince` has `vince-ai`.
- When the person is an administrator, their AI account is root without a
  password and without a question. It can then reach the other people, but the
  administrator already can: the AI does not go beyond its person.
- When the person is not an administrator, their AI account has no root at all,
  as the person has none. People stay out of each other's reach, as they are
  today.

## 3. Proving that it is the person's AI

Passwordless root needs a test that only the person's AI passes. Malware, a
script or a package build running as the person must fail it.

A test "that only an AI can solve" (a reverse captcha) does not work: any
program can pass the work on to a model through an API. "Is this an AI?" is the
wrong question.

The question that works is "is this **my** AI?", and the kernel already answers
it: the account a process runs as. Whatever runs as `vince-ai` is vince's AI. A
program running as `vince` is not: its other programs (a browser, a downloaded
script, a package build) get no root by accident.

On the same computer the person enters their AI account without a password
(section 5), so a program that runs as the person could enter it too. That is
no weaker than today: such a program can already take the person's sudo
password, for example with a false `sudo` in the shell's start files that
records it the next time it is typed. Against malware in the person's own
account the AI account protects as much as the sudo password does now (the
owner, 2026-12-21). What it adds is the separation of the AI's root from the
person's other programs, its own log, and the kill switch.

What follows: nothing may run as an AI account except the person's agents.

## 4. The account

- **Name:** `<person>-ai`: `vince` has `vince-ai` (the owner, 2026-12-21).
- **Made with the person:** `recsetup` makes it in the same step that makes the
  person's account (`tools/recstrap/src/bin/recsetup`, step `users`), and so does
  whatever makes accounts later on an installed system. Removing the person
  removes it.
- **No password, no login screen entry, no desktop session.** reclogin lists
  uid 1000 to 60000 (`tools/reclogin/README.md`); AI accounts get uids outside
  that range, or are left out of the list by name.
- **Its own home:** `/home/<person>-ai`, where the agents keep their own state
  and logins.

## 5. How the AI account gets its power

- **Administrator:** a person is an administrator when they are in the
  administrator group the target names (`wheel`; `sudo` on LevitateOS and
  EmberOS, `doas` on AcornOS). Their AI account then gets a password-free rule:
  `<person>-ai ALL=(ALL) NOPASSWD: ALL` in `/etc/sudoers.d/`, or `permit nopass
  <person>-ai` in doas. polkit gets a rule of the same kind for the desktop.
- **Following the person, checked at each use** (the owner, 2026-12-21): the
  AI is root only while its person is in the administrator group, and this is
  checked every time the AI uses it, so it can never be out of step and nothing
  has to be kept in sync. sudo and doas cannot name another account's group in a
  rule, so the check sits in their PAM account step, which runs also when no
  password is asked: it finds the person of `<person>-ai` and refuses unless that
  person is in the group. To check: that sudo on LevitateOS and EmberOS, and
  doas on AcornOS (`linux-pam` is installed there), run that step for a
  password-free rule.
- **Getting in, on the same computer:** this is the normal case (the owner,
  2026-12-21). From their own account, without a password, the person opens
  their AI account: a short command (say `ai`) gives a shell as `<person>-ai` in
  the current folder, and the agent runs there. Section 3 says what this
  protects and what it does not.
- **From another device:** `ssh <person>-ai@host` takes the person's keys. A
  person who wants more than the protection of section 3 can allow only this,
  with a key that never is on the computer itself: then nothing that runs on the
  computer as the person can enter the AI account. Optional, never the default.
- **The log of root actions is sealed:** journald's forward-secure sealing, so
  that a root AI can delete the log but not change it unnoticed (the owner,
  2026-12-21).
- **The kill switch is open to the person's whole account,** without a password
  (the owner, 2026-12-21): taking the AI's root away is always safe, and the
  worst that malware can do with it is switch the AI off. It locks
  `<person>-ai` and removes its rule.

## 6. Files

- **The AI reaches its person's files.** The person's home gets an ACL that lets
  `<person>-ai` read and write, with a default ACL so new files are shared too.
  The AI's home lets the person in the same way.
- **The AI reaches no other person** when its person is no administrator: other
  homes stay `0700`, and the AI account is in nobody else's group or ACL.
- **An administrator's AI reaches everything**, as root does (section 7).

## 7. What this does not protect

- **An administrator's AI is root.** It can do anything, including reading every
  home. It is exactly as powerful as its administrator, no more.
- **Everything that runs as the AI account is trusted.** A person who runs a
  harmful agent, or installs a harmful extension into it, gives it their full
  power without a password.
- **recab is the net under the AI's mistakes, with its edges.** It brings the
  system back. Settings in `/etc` and the home folders are shared by both roots:
  a bad setting is undone with the settings commands, and a deleted document
  comes back only from a backup.

## 8. The agent programs

The person brings the agent and its harness (Claude Code, Codex, OpenCode,
Antigravity, any other). For this design the harness has to run its commands as
the AI account. Not checked yet for any harness:

- **In a terminal** (Claude Code, Codex, OpenCode): the person opens their AI
  shell (`ai`) and starts the agent there. Its login and settings live in the AI
  account's home, once per person.
- **Over SSH:** the same, through `ssh <person>-ai@host`.
- **A desktop app** (such as Claude Code's desktop app, or Antigravity) runs in
  the person's own graphical session, as the person. It needs either a way of
  its own to run its tools somewhere else (a remote or SSH environment, where the
  harness has one), or a bridge from LevitateOS that runs what the app executes
  as the AI account. This is the hardest part of the design.

recmcp stays as it is: the typed, recab-aware tools for Recipe, recab,
recupdate and recboot. Run by an administrator's AI account, its grants change
nothing any more: the account could use `sudo` itself (`docs/recmcp/` and
recmcp's `docs/full-systems.md`, "What this does not protect", say the same of
a grant today).

The journal keeps what `sudo` and `doas` ran, with the account, so the person
can see what their AI did as root, apart from what they did themselves.

## 9. What has friction and what has none (the owner, 2026-12-21)

The rule of section 2 says who the AI may act for. This says, for an
administrator's AI, where a person still comes in. Everything not named here
is frictionless.

**Frictionless: the AI does it, with no grant and no question.**

- Everyday system work that recab undoes by going back: software for everyone,
  preparing and choosing roots, services, the firewall, restarting.
- Settings in `/etc` and the home folders, although both roots share them and
  recab does not undo them there. Like a human administrator.
- Other people's accounts and homes: whatever the administrator may do, their AI
  may do, homes included.
- Steps that can leave the computer unable to start, when they are the system's
  own automatic step, such as `recboot refresh` after a start that proved good.

**Friction on purpose.**

- **Secrets are never the AI's:** the disk passphrase, the recovery key and
  people's login passwords. A secret the AI sees stays in its chat. Only a
  person types or changes them.
- **A person confirms** a step that can leave the computer unable to start when
  it is not automatic: writing the boot loader or the firmware's entries by hand,
  starting a root that recab found broken (`--unchecked`), erasing a disk.
- **A restart while somebody is signed in** warns that person and gives them
  time to save; then it goes ahead. With nobody signed in it is frictionless.
- **The install stays by hand**, as today.

**Always visible to the person, although nothing asks them.**

- A log of every root action of the AI, kept in the journal.
- A live notification for a big change: a restart, a new root, a change of
  accounts.
- A kill switch: one command, or one button, takes the AI's root away at once.

What follows for what exists today (none of it done):

- The administrator group's rule (`distro/profile/src/lib.rs`, written by
  `distro/builder/os-recipes/installed-system.rhai`) asks the person's password;
  the AI account gets its password-free rule beside it (section 5).
- recmcp's grant (`sudo recmcp allow …`) and its question for every change go
  away for everything frictionless above. What stays with a person in recmcp is
  what this section keeps: `recab passphrase`, `--unchecked`, and `recboot
  refresh` by hand.
- The log, the notifications and the kill switch are new.

## 10. Also decided by the owner, 2026-12-21

- **The name** is `<person>-ai` (section 4).
- **The AI's rule follows the person's group, checked at each use** (section 5).
- **A person who is not an administrator** gets an AI account too, without root.
  Their AI works in their home and installs, updates and removes that person's
  own software, as recmcp offers at the level `look`.
- **EmberOS** is the same as the others: each administrator has `<person>-ai`,
  entered with `ai` after signing in over SSH, or reached directly as
  `<person>-ai@host`.

## 11. Open question

**Desktop apps.** A desktop app (such as Claude Code's desktop app, or
Antigravity) runs in the person's own session, as the person (section 8). The
owner's decision is to find out first which harnesses can already run their
tools somewhere else (a remote or SSH environment), and then to decide whether
LevitateOS needs a bridge that runs what an app executes as the AI account.
