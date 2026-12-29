# Which programs need an explicit state machine

2026-12-29. Found by reading the code. Nothing was run, so no fault below was reproduced.

A program is on the list only when one situation is spread over loose values **and** two places can say different
things about it, or a person or agent sees something wrong. recab, the Recab app, reclogin and recweb's A/B page have
theirs already. The pattern is `tools/recab/docs/states.md`.

## 1. The programs that need one, in the order to do them

**1. recmcp: use recab's states for the two roots.** Size: medium. This is no new machine. recab already answers one
word for each root, and recmcp never reads them.
- Today: while a copy into B runs, B has no boot files yet. An agent that asks then hears "Root B cannot be started: a
  copy into it did not finish", with the advice to copy again. The Recab app says at that moment that B is being written.
- After a cut-off Recipe change the person can be asked to agree to starting B, and then recab refuses.
- Where: `tools/recmcp/src/tools/system.rs:1059` and `:1108`, `tools/recmcp/src/tools/change.rs:125`. recab takes the boot
  entry away at `tools/recab/src/ab.rs:534`.
- Work: move recweb's two lists of states (`tools/recweb/src/ui/states.rs`) into recmcp, on which recweb is built, and
  give every state its sentence for the agent.

**2. recmcp and recweb: how a run ended.** Size: small to medium. States: running, finished, stopped, failed, cut off.
- Today seven places work this out from exit code, signal and answer, each with its own rule.
- An agent stops a command that does not listen and is then killed. The agent hears "stopped", recweb says "Did not work".
- The computer loses power during a run. The run's own page says "cut off", but recmcp's two Overview pages do not list
  it under "Needs a look".
- Where: `tools/recmcp/src/tools.rs:3403` (the good rule, only for agents); `tools/recweb/src/ui/server_pages.rs:331`,
  `tools/recweb/src/ui/runs.rs:560` and `:837`; `tools/recmcp/web/pages/overview.js:55`,
  `tools/recmcp/web/system/overview.js:60`, `tools/recmcp/web/kit/run.js:642`.
- Work: work the word out once, put it in the answers `runs.list` and `run.read`, and let every page use it.

**3. recupdate: where the system release stands.** Size: large. It matters most to a person, but should wait for
`docs/own-programs-as-packages.md`, which is being written now and changes the same files. Its readers are the Updater,
the release card in our apps, recweb, recmcp and the notice at login. It concerns systems with one root.
- While an update installs, recweb says "An earlier update did not finish" and offers to finish it. Pressing that fails,
  because the update still runs. (`tools/recweb/src/ui/updater.rs:59`, `server_pages.rs:148`: they do not look at the lock.)
- The new files are in, but the boot entry failed. The Updater and recweb say "did not finish" and "Up to date" on one
  page. The Recipe app says only "Up to date". An agent hears "found nothing newer". The login notice says nothing.
  (`tools/gui/kit/release.cpp:354`, `tools/recmcp/src/tools/system.rs:1221`, `tools/recupdate/src/notify.rs`.)
- An update installed in a terminal needs a restart. The login notice says so. The Updater, recweb and recmcp do not.
  (`tools/recupdate/src/check.rs:98` gives the answer; nobody else reads it.)
- The update channel is refused, for example for a bad signature. The apps say so. An agent hears "found nothing newer".
- An update ends outside an open Updater window. The window keeps the old answer and offers a release that is installed,
  until "Check for updates" is pressed or the app starts again. (`tools/gui/kit/release.cpp:285`.)
- Work: two words in recupdate's answer. One for this computer: settled, installing, cut off in the files, cut off at the
  boot entry, partly installed, restart due. One for the channel: not checked, not reached, refused, nothing newer,
  newer. Then one table of sentences for all readers.

The same programs written in Blood (`blood/`) would get the same states. Blood was not audited.

## 2. Faults that only need a small fix

| Program | What goes wrong | Where |
|---|---|---|
| Recipe app, "Update all" | Rebuilding the menus and icons failed, but the page says everything is updated. A single install does say it | `tools/gui/recipe/src/pages.cpp:2343` |
| Recipe app, password closed | Closing the password window of an install or removal looks like a failure of Recipe, with "Copy for agent". "Update all" does it right | `pages.cpp:2797`; the right rule is at `:2296` |
| Recipe app, cut-off change | After a power cut during a change, the app lists the old programs and says nothing. recweb and agents do say it | `tools/gui/recipe/src/client.cpp:267` |
| Recipe, rebuilding menus cut off | Recipe knows that this is still due but does not report it | `tools/recipe/src/bin/recipe/system_route.rs:3824` |
| Recipe app, computer not readable | When the computer's own programs cannot be read, Browse offers "Install" for what may be there already. Only Installed tells it | `client.cpp:466`, `pages.cpp:837` |
| Recipe app, in the other root only | The program's page says "Nothing of it is here", and below that the program is in the other root | `pages.cpp:1493` |
| system-setup (installer) | After applying, change an answer: Done stays ticked and says to run boot-setup, though the change was not applied | `tools/tui/apps/install/system-setup/src/presentation/use-setup.ts:243` |
| boot-setup (installer) | Copying the system again by hand with `--force` wipes the users. boot-setup still counts them as set. Rare | `tools/tui/apps/install/boot-setup/src/app/runner.ts:156` |
| recsetup | Applying a finished request again keeps "finished", also when that run fails | `tools/recstrap/src/bin/recsetup/progress.rs:341` |
| recmcp connect | After deleting an agent's settings file, the list says "stays out", and the next run puts it back | `tools/recmcp/src/connect.rs:875` |
| recagent rules | A rule that cannot start, because the account is no administrator any more, is shown as "ready" | `tools/recagent/src/watch.rs:488` |
| recweb, services | A service that keeps restarting is listed as stopped and has no Stop button | `tools/recweb/src/ui/server_pages.rs:544`, `:596` |
| recweb, firewall | "Not known without administrator rights" is drawn as wrong | `server_pages.rs:1210` |
| Firewall page of the apps | After Look, a later refresh keeps "the rules match" from before | `tools/gui/kit/firewall.cpp:281` |
| recweb, administrator rights | If the helper with those rights dies, the page still says they are on. The code that should correct it is never reached. Rare | `tools/recweb/src/ui/mod.rs:271` |
| Recdirstat, the two roots | When recab cannot be read, an old comparison is shown as if it were current | `tools/gui/disk/src/window.cpp:545` |

The Recipe app comes closest to needing one, for "where does this program stand". Small fixes are enough for now.

## 3. The other programs, and why they are fine

| Program | Why |
|---|---|
| recipe (the command) | Its states are named already and worked out in one place. Only two reports lack something (above) |
| recupdate: apply, fetch, after-update | Each does one job and ends. Where to resume is one value in one file |
| recagent: marks, stop, record, launcher | One writer and one meaning each |
| recmcp: questions, permission, tasks, firewall | Named values already, or passed on as they came |
| recfirewall | Whether the rules are active is one named value; only two front ends draw it wrong (above) |
| recweb: terminal, network, sign-in | One place decides |
| recstrap, recpart, recinit, recuki, reciso, recguest, recshuttle, release-key | One job, then done |
| recboot and the start of the computer | It looks afresh each time, and the settings at start-up are one word already |
| disk-plan, base-system, boot-setup, install-docs | Each run is one named value, and disk-plan has a machine already |
| Updater's window, install page, Recdirstat's scan | Flags for one run in one window; no wrong screen found |

Dropped: installing a program does not leave Recdirstat's comparison wrongly "current"; it is then marked as old.

## 4. What was not read

- recmcp: KDE, login page, limits, rights, accounts, most web pages. recagent: exec, agents, settings, walls.
- Recipe: packages, publication, launch, worker, helpers and most of sources, Ginux and runtime. The app: most drawing code.
- recboot: most of the ESP, firmware and start-up code. recinit: cpio, modules, install. recuki: the second half.
- recweb: the recipe page, page scripts and sign-in. recupdate: trust, net and parts. recpart: planning and checks.
- recfirewall: file, sockets, rules and the firewalld helper. The installer apps: most drawing code. recqemu, ginux and `xtask`: not looked at.
