# Qt apps: stopping pkexec runs, closing during work, timeouts, absolute paths, schema tolerance

Findings covered: REC-09 (high), RDS-01 (high), RDS-07 (medium), RAB-18 (low), RAB-19 (low), REC-37 (low), REC-38 (low)

Read at desktop-apps `f525d5d` (tools/gui), recipe and recab as checked out on 2026-12-07. Paths below are relative to `tools/gui/`, `tools/recipe/` or `tools/recab/` as named.

## Problem

### One shared cause: the apps stop root commands with signals they may not send

All three apps start changes through the kit class `Run` (`kit/run.cpp`).

- `Run::start` writes any input and then closes stdin at once (`kit/run.cpp:116-122`).
- `Run::stop` sends SIGTERM (`kit/run.cpp:124-127`).
- `~Run` sends SIGKILL and waits 500 ms (`kit/run.cpp:95-106`).

The audit cites `run.cpp:48-51` and `:70-73`. Those lines are wrong at `f525d5d`, but the substance holds.

`pkexec` execs the target program after authorization, and the program then runs with all uids set to 0. A signal from the desktop user to that process fails with EPERM. Two cases still work:

- During the password dialog, pkexec keeps the user's real uid, so SIGTERM reaches it.
- When no root helper is used (stand-ins, the person's own store), SIGTERM works.

That is why the stand-ins never showed the bug. `recab/fixtures/root-helper` and `recipe/fixtures/as-root` run the command as the same user or through `sudo -n`.

The apps that are affected:

- **Recipe app (REC-09).**
  - Root runs go through `pkexec recipe …` (`recipe/src/client.cpp:416-421`).
  - The Stop buttons call `run->stop()` (`recipe/src/pages.cpp:1222-1226` and `:1734-1738`).
  - The close dialog says "If you close the window now it is stopped" (`recipe/src/window.cpp:984-1003`).
  - "Stop it and close" sends SIGTERM and then closes after 8 s whatever happened (`window.cpp:1039-1058`).
  - The result page then says "Stopped" / "You stopped it" (`pages.cpp:1494-1516`). Nothing has stopped.
  - `docs/gui-ux-gaps.md:262` (R13) has this open, marked "never verified".
- **Recdirstat (RDS-01).**
  - pkexec is the default helper (`disk/src/window.cpp:34`).
  - Compare runs `pkexec recab compare --json --machine-events` (`window.cpp:545-557`).
  - Stop is `Run::stop` (`window.cpp:559-565`).
  - The result is thrown away because `stopped_` is set (`window.cpp:567-578`).
  - The README says "Stop ends it" (`disk/README.md:120`).
- **Recab app (RAB-18).**
  - It has no `closeEvent` and no Stop button at all. `work()` just runs the command (`recab/src/window.cpp:157-171`). The release install page has no Stop either (`kit/install.cpp:14-60`).
  - Closing the window during `recab copy` or `recab update` destroys the `Run`.

### What really happens to the root command when the window goes (correction to the audit)

The audit says root "keeps writing". That is only half true. It depends on how each tool writes its output once the pipe has no reader.

- **recipe ignores write errors on its event stream.** `diagnostics::line` discards the result of `write` (`recipe/src/diagnostics.rs:53-57`), and `machine_event` goes through it (`src/core/output/logging.rs:21-25`). A root `recipe install` therefore runs to the end with nobody watching. This is the audit's case.
- **recab writes with `eprintln!`.**
  - The places: `say` (`recab/src/ab.rs:113-117`), the compare events (`compare.rs:322-327`) and the unmount warning (`other.rs:144-150`).
  - Rust ignores SIGPIPE, so `eprintln!` panics on EPIPE. recab dies at its next output line, at an arbitrary point. This is not a clean stop.
  - In `compare` the panic unwinds and `Mounted::drop` unmounts (`other.rs:144`). But no line is written during `Inventory::capture`, which can take minutes, so it first reads to the end.
  - In `copy` the death can come in the middle of the sync.
  - In `update` steps 1 and 3, recab reads a child's stdout line by line (`run()`, `update.rs:121-140`): `recupdate fetch` (`update.rs:183-191`) and `recipe --system apply-release` (`update.rs:375-380`). While the child is silent, recab is blocked in that read. If recab panics there, the child is left running.
- **The window itself can hang.**
  - After `~Run`'s 500 ms wait, the `QProcess` member is destroyed while still running. Qt 6's destructor kills it and waits again, 30 s by default, before the window is gone.
  - Recdirstat's destructor also waits without limit for the scan thread (`disk/src/window.cpp:168-175`).

So today a person who presses Stop, or closes the window, cannot know what happened. recipe finishes the change. recab stops somewhere at random. The window says "stopped" in both cases.

### pkexec passes only fds 0, 1 and 2

pkexec closes every descriptor above 2 before it execs. Any channel from the app to the root command must therefore be stdin, stdout or stderr. stdout and stderr already carry results and events. stdin is unused: `Run::setInput` has no caller (`grep setInput` finds only `kit/run.h:16`), and recipe's and recab's children get `/dev/null` as stdin (`recipe/src/process.rs:249`, `recab/src/update.rs:129`).

### recipe and recab already have a place to put a stop

- **recipe** has a latched stop flag. `cancellation.rs:4-41` sets it from SIGINT and SIGTERM. It is checked at many points:
  - fetch and network: `inputs/network.rs:178`, `helpers/acquire/retry.rs:167`
  - copy loops: `fsx.rs:320`
  - waits on child processes, which kill the child: `process.rs:313`
  - package steps: `packages.rs:322,646,691,817`
  - Ginux runs: `ginux.rs:589`, `launch/worker_io.rs:634-783`

  A stop ends with the `Cancelled` failure category (`failure.rs:22,35`) and exit code 128+signal (`src/bin/recipe.rs:69-76`). `system::apply` (`system.rs:1516`) has no stop check of its own. Once it starts writing the system tree, it runs to the end.
- **recab** has no stop handling (`grep` finds signal code only in `init_system.rs`). Its long loops are easy places for a check:
  - `Inventory::capture` (`inventory.rs:67-129`)
  - the sync operations (`sync.rs:248-458`)
  - the update steps (`update.rs:352-410`)

### REC-37: reads with no time limit

`RecipeClient::query` starts a `Run` and waits for `finished` with no timer and no way to give up (`recipe/src/client.cpp:76-101`). Every catalog read goes through it: list, installed, state, updates, info. That includes `updates --upstream`, which goes to the network (`client.cpp:491-504`).

A read that never ends leaves "Loading" forever. The problem page with "Try again" already exists (`pages.cpp:542-553`) but is never reached. Confirmed.

### REC-38: names looked up in PATH

All four root helpers run a bare name:

- Recipe app: `pkexec recipe` (`recipe/src/client.cpp:13-14, 420`).
- Recab app: `pkexec recab` (`recab/src/client.cpp:7-8, 17`).
- Recdirstat: `pkexec recab` (`disk/src/window.cpp:33-34, 550-551`).
- Updater: `pkexec recupdate` (OS-41, `kit/release.cpp:69-72`).

pkexec finds the name in the caller's PATH and then matches a polkit action by the resolved path. The actions are bound to `/usr/bin/recipe`, `/usr/bin/recab` and `/usr/bin/recupdate` (`recipe/data/org.levitateos.recipe.policy:16`, `recab/data/org.levitateos.recab.policy:21`, `updater/data/org.levitateos.updater.policy:20`). On a normal PATH the right action matches today.

If the person's PATH finds another `recipe` first, for example one in `~/.local/bin`, pkexec runs that file as root under the generic `org.freedesktop.policykit.exec` action. That action still asks for the admin password, so this is a weak attack. It is still a confusing prompt and a needless way in. Confirmed.

### RAB-19: exact schema match

Two readers accept status schema 11 only:

- the Recab app (`recab/src/status.cpp:8-13`)
- Recdirstat (`disk/src/systems.cpp:463-466`)

Recdirstat also accepts comparison schema 1 only (`systems.cpp:318-320`). recab's status schema has been bumped many times, often for added fields (`git log -G STATUS_SCHEMA_VERSION` shows at least 11 commits; `ab.rs:22`).

A mismatch between app and tool happens only when they come from different releases. The next section shows that on an updated 1.0 A/B system this is the normal case: Recdirstat is updated, recab is not. The audit's correction that the line citation was wrong does not apply at `f525d5d`: `status.cpp:8-11` is right.

### How recab and the apps reach an installed 1.0 system

Not all of the programs this design touches are updated by a release update.

- **Updated by the update.**
  - `recipe` and `recupdate` are in the system image, so in `base.tar.zst` (`distro/builder/README.md:331-333`).
  - The Recipe app and Recdirstat are in the group `rec-apps` (`recipes/rec-apps.rhai:1-10`). `apply-release` reinstalls every group the root's receipt holds from the release's recipes (`recipe/src/bin/recipe/release_route.rs:13-17`, `:397-430`).
- **Not updated.**
  - `recab` is never in the system image. recsetup's A/B boot step copies it from the live medium into the target (`distro/builder/README.md:321-326`, `distro/contract/src/schema.rs:282-284`).
  - The Recab app comes from recsetup's ab-only tree, and the Updater from the mutable-only tree (`schema.rs:286-310`, `tools/recstrap/src/bin/recsetup/plan.rs:641-692`). `rec-apps` leaves both out (`rec-apps.rhai:6-10`).
  - None of these three has a receipt entry. The base apply removes only base-owned paths, so it keeps them, and step 3 does not reinstall them. An updated 1.0 system keeps the 1.0 `recab`, the 1.0 Recab app and the 1.0 Updater forever.

Two consequences for this design:

- After an update, Recdirstat is new and recab is 1.0. A new Recdirstat that passes `--stop-on-stdin-close` to `recab compare` gets clap's unknown-argument error. The first version of this note claimed the release brings both together. That holds for recipe and the Recipe app, but not for recab.
- The Recab app's Stop and close work (RAB-18) and the Updater's (D6) never reach a 1.0 system through the update alone.

Section 8 of the design says how they get there.

### RDS-07: the scan can hang on a dead mount, with no Stop and no limit on close

- `walk()` calls `fstatat` on every entry before it compares `st_dev` (`disk/src/scan.cpp:50-56`). On a mount point, `fstatat` asks the mounted filesystem. A dead NFS, SSHFS or FUSE mount under the home folder blocks there, and blocks in the kernel.
- The interruption check runs only between entries (`scan.cpp:48`).
- The scan has no Stop. `Window::scan` only starts it (`window.cpp:280-293`).
- The destructor calls `scanner_->wait()` with no limit (`window.cpp:168-175`), so closing the window hangs too.

Confirmed.

## Constraints and prior decisions

- Recipe is the package manager and Ginux the sandbox. No PackageKit, D-Bus package daemon or app store.
- No feature calls a model or starts an agent. The failure hand-overs stay text for the person's own agent.
- AcornOS is musl and small. A new resident root daemon on both OSes costs memory, boot time and attack surface.
- Gates always have an override. A stop that cannot happen right away must say why and how long, not just grey out.
- No compatibility layers for unreleased formats. LevitateOS 1.0 and AcornOS 1.0 are published, so the fix must reach installed systems.
- recab: nothing old stays. The new stop handling replaces the SIGTERM path. It is not added beside it.
- CI is quick checks. GUI stories and VM scenarios run locally.
- The apps' Before pages already show "the command that runs". Paths shown there must be the real ones.

## Options considered

1. **Second pkexec call to send the signal** (`pkexec kill <pid>`, or a `recipe stop <pid>` subcommand). Rejected.
   - It asks for the password a second time.
   - PIDs can be reused, so it can kill the wrong process.
   - It needs a polkit action that can signal root processes, which is broad.
   - It does nothing when the window crashes or the session ends.
2. **A root system service (D-Bus or socket) that runs all changes, with a Cancel method.** Rejected for now.
   - It is a new daemon on both OSes, with its own auth and its own lifecycle.
   - It would re-design how Recipe and recab are called.
   - It does not fit "small and strict" for AcornOS.
   - It remains the path if the apps ever need to re-attach to a running change after a restart (see **D7**).
3. **Accept that Stop cannot work under pkexec. Hide it for root runs and fix the words.** This is the audit's interim fix. Rejected as the end state: an install can run for many minutes and must be stoppable. Kept as the rule for the short parts that really cannot be stopped.
4. **A `--stop-on-stdin-close` contract.** Chosen. The app keeps the root command's stdin open as a pipe, and closing it means "stop".
   - The pipe goes through pkexec untouched, because it is fd 0.
   - The kernel closes it when the app exits, crashes or is killed. So closing the window, logging out and crashes all stop the change the same way.
   - It needs no second password and no new privilege.
   - recipe already has the latch it feeds, and recab gets the same small module.
5. **Hard timeout on the disk scan.** Rejected. A large home can take minutes for honest reasons. A Stop button, a stall notice and skipping mount points fix the real cause.
6. **RAB-19 as the audit wrote it, "accept >= 11".** Rejected. Under the rule below, a higher number means that a field changed meaning, which is exactly when the window must not guess. See **D3**.

## Design

### 1. The stop contract (recipe, recab, recupdate)

A new flag on recipe's changing commands, on `recab copy`, `recab update` and `recab compare`, and on `recupdate apply` and `recupdate fetch`:

```
--stop-on-stdin-close
```

Behaviour with the flag:

1. At start, one thread blocks in `read(0)`. Bytes it reads are thrown away; they are reserved and carry no meaning today. On EOF or a read error it sets the stop latch, the same one SIGTERM sets, and records the reason `stdin closed`.
2. A failed write to the event stream or to stdout (EPIPE) also sets the latch with the reason `front end gone`. Writes never panic. recab drops `eprintln!` for one writer that ignores errors and sets the latch. recipe's `diagnostics::line` keeps ignoring errors and also sets the latch.
3. The command stops at its next safe point. It cleans up: unmounts, releases the lock, kills its own children (root to root, so SIGTERM works). Then it writes one last failure and exits.
   - recipe: the `failed` event with category `cancelled` (existing), exit code 143 (128+15, existing rule).
   - recab: a new error class `stopped`, code 23, tag `RECAB_ERR_STOPPED`. The exit code is 23. With `--machine-events` the `failed` event already carries that code (`recab/src/main.rs:170-174`); with `--json` the one-object error carries the class (`main.rs:176-179`).
   - recupdate: see "recupdate" below.
4. **A child that blocks the reader is killed directly.** recab reads its children's stdout in a blocking line loop (`update.rs:121-140`), so a check between lines never runs while the child is silent. The stop module therefore keeps the pid of the child that is running now in one shared slot. Whoever sets the latch (the stdin watcher, the signal handler, a failed write) also sends SIGTERM to that pid at once. The loop then sees the child's end, and the check after it returns `stopped`. This covers recab's step 1 (`recupdate fetch`) and step 3 (`recipe --system apply-release`), and recupdate's own `recipe apply-release` child. recipe needs nothing new here: its child waits already poll the latch and kill the child (`recipe/src/process.rs:313`).
5. **Every child gets `/dev/null` as stdin.** With the flag, the command's own stdin is a live pipe. A child that inherited it and read from it would wait forever, where today it gets EOF. Today every child already gets null stdin: recipe's (`recipe/src/process.rs:249`), recab's `run()` (`update.rs:129`), and every `Command::output()` call, which never inherits stdin. The rule is now part of the contract: each tool spawns children through one place that sets `Stdio::null()`. `Command::status()` and `spawn()` without an explicit stdin inherit it, so any such call moves to that place.
6. **Which stream carries the events.** The `stoppable` events go on the stream that already carries the command's events:
   - recipe: stderr (existing machine events).
   - `recab copy` and `recab compare`: stderr, with `--machine-events` (`recab/src/lib.rs:101`). The flag requires `--machine-events` or `--json`; clap refuses it alone, so the app can always tell a stop from a failure.
   - `recab update --json` and `recupdate apply --json`: stdout, one object per line, as their other events (`recab/src/update.rs:67-105`; the Updater reads stdout, `kit/install.cpp:19`).
7. **No-stop zones.** Some short parts must finish once begun. Inside them the latch is noted but not acted on until the zone ends. The command announces each zone:

   ```json
   {"event":"stoppable","value":false,"part":"Writing the other root's boot files","seconds":20}
   {"event":"stoppable","value":true}
   ```

   `seconds` is an honest upper estimate for the person, not a deadline. recipe gets a guard, `cancellation::hold()`, that writes these two events and defers the latch. recab gets the same in its new `stop` module.

Without the flag nothing changes for terminal users. SIGINT and SIGTERM keep working as now, and in recab they newly go to the same latch, so Ctrl-C in a terminal cleans up too.

Where each command can stop:

| Command | Stops between | No-stop zone | State left after a stop |
|---|---|---|---|
| `recipe install/update/build/download` (person's store or `--system`) | every existing `cancellation::check` point (fetch, build steps, child waits) | `system::apply` and the receipt write (`system.rs:1516-1686`) | as today on a cancelled run: fetched and built material kept, nothing installed |
| `recipe remove`, `cleanup` | per item | the removal of one package's files plus its receipt | items done so far are removed, the rest stay |
| `recab compare` | each folder in `Inventory::capture` | none | nothing changed; the read-only mount is removed by `Mounted::drop` |
| `recab copy` | read-and-check phase; each sync operation | writing the boot entry back (the last step, `ab.rs` after sync) | before the sync, nothing changed. During the sync the other root has no boot entry, so it cannot be started. `recab status` shows it not bootable, and the next `recab copy` overwrites it (the existing design, `ab.rs:119-127`) |
| `recab update` | step 1 (SIGTERM to the `recupdate fetch` child), step 2 (copy, as above), step 3 (SIGTERM to the `recipe apply-release` child, which stops outside its own no-stop zone) | steps 4 and 5 (boot files, pick next boot) | the existing `other_left` / `PartialUpdate` texts (`update.rs:340-350`), with class `stopped` |
| `recupdate apply` | step 1 (download), step 3 (SIGTERM to the `recipe apply-release` child) | step 4 (the new kernel and the default boot entry) | the update record stays (`recupdate/src/apply.rs:282-287`), and its existing text says to run `recupdate apply` again to finish |
| `recupdate fetch` | between files | none | the cache folder is checked again on the next run (`release::verify_fetched`) |

The no-stop zone around `system::apply` is the same window that `09-recipe-root-safety` makes crash-safe with a journal. This design only makes sure a stop never lands inside it. A SIGKILL from outside (see "Logout" in section 3) can still land there; the journal of topic 09 is what covers that case.

**recupdate** (needed because D6 puts the Updater in scope). recupdate has no signal handling today (`grep` finds none in `tools/recupdate/src`). It gets the same small stop module as recab: latch, SIGINT/SIGTERM handlers, stdin watcher, current-child slot, `hold()`. `apply` and `fetch` take `--stop-on-stdin-close`. SIGTERM also feeds the latch, so recab's SIGTERM to a `recupdate fetch` child ends it cleanly. A stop exits with code 23 and a `failed` line whose `error` starts with `stopped:`. This touches the same file as topic 15, so it lands in step with 15.

### 2. Kit `Run` (one change for all apps)

- **New mode `setStopByInput(true)`.** `start()` keeps the write end of stdin open. The kit never adds the flag by itself. Each app's client adds `--stop-on-stdin-close` and turns the mode on only for commands that take the flag: recipe's changing commands, `recab copy`, `recab update`, `recab compare`, `recupdate apply`. Every other run (status reads, `boot-other`, `reboot`) is started as today.
- **The Recab app's copy run** becomes `recab copy --machine-events --stop-on-stdin-close` (today plain `recab copy`, `recab/src/client.cpp:42-45`), so the page sees the events, the no-stop zones and the `stopped` code.
- **`stop()`.** Sends SIGTERM, which still works during the password dialog and for runs without a helper. Then it closes the write channel. The run's state becomes `Stopping`. Stopping both ways is safe, because both feed the same latch.
- **New state reported to pages.**
  - `Running`, then `Stopping`, then finished with one of `Done`, `Stopped` or `Failed`.
  - `Stopped` means the exit carried category `cancelled` (recipe) or code 23 (recab, recupdate).
  - `stoppable` follows the last `stoppable` event; the default is true.
- **Destruction while running.** `~Run` closes stdin. It sends SIGKILL only when the process is the app's own (no helper). It waits at most 2 s. It owns the `QProcess` by pointer, and if the process still runs after the wait it does not call Qt's blocking destructor; the OS reclaims it at exit. The root command sees the closed pipe and stops at its next safe point. A window therefore never hangs on close.

### 3. What the apps show and do

**Stop button** (Recipe run and change pages; Recdirstat compare; new in the Recab app's copy page and release install page):

- When pressed: the button turns into "Stopping…". The note says "It stops after the current step. What is already fetched is kept." Use the right words for each command.
- In a no-stop zone, the button is disabled. The note says "<part> cannot be stopped once begun. It takes up to <seconds> s." When the zone ends, the button comes back, or a stop already asked for takes effect.
- The page says "Stopped" only after the process has exited with the stopped class. If the run finished anyway, it shows the real result: "It had finished before it could stop".

**Closing the window while a change runs** (Recipe app, existing dialog reworded; Recab app and Recdirstat, new `closeEvent`):

- Buttons: **"Stop it, then close"** and **"Keep the window open"** (default).
- After "Stop it, then close", the window shows "Stopping…" and closes when the process has ended. The 8 s forced close (`recipe/src/window.cpp:1051-1056`) is removed.
- In a no-stop zone, the dialog explains why and offers "Close when it is done" instead of "Stop it, then close".
- Wording, Recipe app example:

  > Installing Firefox is still running.
  >
  > If you stop it, it ends after the current step. What is already fetched and built is kept, and nothing is installed. You can start it again from Firefox's page.
  >
  > If this window closes anyway, for example when you log out, the install stops the same way.

- Logout and crashes need no special case in the app. Session end kills the app, the kernel closes the pipe, and the command stops at its next safe point.
- **Logout depends on one setting.** pkexec leaves the root command in the person's session scope. With `KillUserProcesses=yes`, logind (or elogind) sends the scope SIGTERM and then SIGKILL, and the SIGKILL can land inside a no-stop zone. Nothing in the repository sets this today (`grep KillUserProcesses` finds nothing); the OSes rely on their packages' defaults. So the OS pins it: `distro/builder/os-recipes/installed-system.rhai` writes `etc/systemd/logind.conf.d/50-levitate.conf` (systemd) or `etc/elogind/logind.conf.d/50-levitate.conf` (OpenRC) with `KillUserProcesses=no`, next to the `sleep.conf.d` file it already writes (`installed-system.rhai:356-360`). Both live in the base's `/etc`, so they reach 1.0 systems with the update. A person who sets it to `yes` anyway is covered by topic 09's journal, not by this design.

**Recdirstat compare.** After Stop, the systems tab shows "Comparison stopped. Nothing was changed." and keeps the previous kept comparison, if any (`window.cpp:577-578` behaviour stays).

### 4. Read timeouts (REC-37)

`RecipeClient::query` gets a timer for each query:

| Read | Limit |
|---|---|
| local reads: `list`, `installed`, `state`, `info`, `updates` without `--upstream` | 60 s |
| `updates --upstream` (network) | 300 s |
| reads that go through pkexec (Recab app status as root) | no limit while pkexec waits for the password; 60 s after the command starts |

The Recab app can tell the last case apart because recab writes its first byte. The simpler rule is "no timer on helper reads". See **D4**.

When the limit is reached:

1. Stop the run. It is the person's own process, so SIGTERM, then SIGKILL after 5 s.
2. Report this problem, which the existing pages show with "Try again" (`pages.cpp:542-553`):

   > `recipe list --json` gave no answer in 60 seconds. It may be waiting for another Recipe run to finish, or for a slow disk or network. Try again, or run the same command in a terminal to see where it waits.

**Locks do not make a normal read hit the limit.** The read commands take no store lock that a change holds. recipe's locks are the package-profile lock, taken only by install and remove and given up after 30 s with "package profile is busy" (`recipe/src/packages.rs:201,260,299-327`), and the destination locks, taken only by runs (`host.rs:97`, `launch/mod.rs:192`, `retained.rs:983`). So a read during a long install answers at once, and a lock wait that does happen fails by itself well inside 60 s. The implementation confirms that `updates` and `state` never evaluate a recipe through those paths. If one does, that read gets its own short "busy" answer, as the profile lock already gives, rather than leaning on the timer.

A new query for the same thing (Try again, F5) stops the one still running. The limit is overridable for stories with `RECIPE_GUI_QUERY_SECONDS`. This is the GUI process, not a root binary, so RAB-16's concern does not apply.

Recdirstat's `recab status` read and `lsblk` read get the same 60 s limit and Try again (`disk/src/systems.cpp:519` already has the button).

### 5. Absolute paths for root helpers (REC-38, and OS-41 if taken here)

- CMake defines one path per tool at build time:
  - `LEVITATE_RECIPE_BIN`, default `${CMAKE_INSTALL_FULL_BINDIR}/recipe`
  - `LEVITATE_RECAB_BIN`
  - `LEVITATE_RECUPDATE_BIN`

  The same variables fill the `exec.path` of the polkit policy files through `configure_file`.
- **The program is found once at start, in a fixed list of system folders, never in the person's PATH:** the compile-time path first, then `/usr/bin/<name>`, then `/usr/local/bin/<name>`. The first executable file wins. On LevitateOS and AcornOS that is always the compile-time path, which matches the policy. The list matters for the standalone Recipe window on other distributions: `web-install.sh` puts `recipe` in `/usr` or `/usr/local` depending on the package type (`recipe/scripts/web-install.sh:698-702`), and the window's package may have been built with the other prefix. A fixed compile-time path alone would make `pkexec` fail there, where the bare name works today.
- If the found path is not the one in the policy, pkexec still runs it under the generic exec action, which asks for the admin password. That is no worse than today and needs no PATH.
- The env overrides (`RECIPE_GUI_RECIPE`, `RECAB_GUI_RECAB`, `DISK_GUI_RECAB`, `RECUPDATE_BIN`) stay for stand-ins. When a root helper is in use and an override is not absolute, the app resolves it once at start with `QStandardPaths::findExecutable` and uses the absolute result.
- The Before pages' "command that runs" row shows the absolute path.
- What the absolute path changes: the program the policy names is the program that runs. On a normal PATH the same polkit action already matches today, because pkexec matches by the resolved path. The change only closes the case where the person's PATH finds another file first.

### 6. Schema rule (RAB-19)

- **The rule**, written into `tools/recab/REQUIREMENTS.md` and recipe's format doc §8: `schema_version` goes up only when a field is removed, renamed, or changes meaning. Added fields never bump it. Readers ignore fields they do not know.
- Under this rule, schema 11 stays 11 through additive changes, so an older Recdirstat keeps working against a newer recab.
- **Readers keep the exact match.** The Recab app, Recdirstat's status and comparison readers, and the Recipe app already read named fields only. They also keep their required-field checks, for example `status.cpp:14-19`.
- **The refusal text gives facts and the way forward:**

  > recab answers in form 12; this window reads form 11. The two come from different releases. Install the latest release so they match (Recab → Update). If this system was installed from a 1.0 medium, also run `sudo recipe --system install ab-tools` once, as section 8 says. To read the state now, run `recab status` in a terminal.

- The audit's ">= 11" is not used, for the reason given in option 6.

### 7. Disk scan (RDS-07)

- **Skip mount points without touching them.**
  - Before the walk, read `/proc/self/mountinfo` (override: `DISK_GUI_MOUNTINFO` for stories).
  - Unescape the octal escapes and keep every mount point strictly below each scanned root.
  - In `walk()`, check the full child path against this set before `fstatat`. A match is not stat'ed and not entered. It is listed as "Not counted: <path> is another filesystem".
  - The existing `st_dev` check stays for mounts made after the scan started.
  - Bind mounts of the same device are now skipped as well.
- **Stop.** The scan progress shows a "Stop looking" button, which calls `requestInterruption()`.
  - The interruption check moves to the top of each directory and before each entry.
  - A stopped scan shows the partial tree with the note "Stopped early: sizes count only what was read". The mess finder still runs on that tree, and its findings are marked as partial.
- **Stall notice.** The scanner publishes the path it is in, as an atomic pointer to a copied string. If it has not moved for 30 s, the progress line says "No progress for 30 s in <path>. It may be a slow or unreachable disk." and the Stop button stays.
- **Bounded close.** `~Window` asks for interruption and waits at most 2 s. If the thread is still blocked, for example in the kernel on a dead mount, the window hides, the scanner is detached (no parent, never deleted), and the app ends with `QCoreApplication::exit`. The scan only reads, so leaving it is safe.

### 8. recab, the Recab app and the Updater become Recipe packages

The problem section shows that three programs never change after install. That blocks this design (and others, see the README's cross-cutting point) on every 1.0 system. The fix uses the mechanism that already updates `rec-apps`:

- **Two new group recipes in `recipes/`.**
  - `ab-tools`: `recab`, its `recab-started` service files, and the Recab app's four files (today `AB_DESKTOP_APP_FILES`).
  - `updater-app`: the Updater's four files (today `MUTABLE_DESKTOP_APP_FILES`).
  - Both take their programs from the pinned prebuilt trees, as `rec-apps` does. `recab` gets a prebuilt next to the desktop apps.
- **The installer installs them with a receipt.** recsetup's A/B boot step runs `recipe --system install ab-tools` into the target, and the mutable boot step `updater-app`, the same way `rec-apps` is installed. The copy from `/usr/lib/recsetup/ab-only` and `mutable-only` goes, and with it the two file lists in `distro/contract` and the trees on the medium (recab: nothing old stays). The live medium keeps its own `recab` for the install itself.
- **Updates then keep them current.** `apply-release` reinstalls every group in the receipt (`release_route.rs:397-430`), so `ab-tools` and `updater-app` arrive with each release, together with `rec-apps`, recipe and recupdate. From then on the apps and the tools always come from one release.
- **1.0 systems need one manual step**, because their receipt has no entry for these groups and the update cannot add one:
  - A/B: after the update and the restart into the new root, run `sudo recipe --system install ab-tools`. This is an ordinary A/B system change: it writes the other root and says how to start it. After that restart, every later update carries the group.
  - Mutable: after the update, run `sudo recipe --system install updater-app`.
  - The release notes say so. The Recipe app shows the same text as a notice on an A/B system whose receipt lacks `ab-tools`, and on a mutable system whose receipt lacks `updater-app`. It takes this from `recipe --system installed --json`, which it already runs (`recipe/src/client.cpp:371`). The notice is a fact with the command, and can be dismissed.
  - Until the step is done, the 1.0 `recab` and apps keep their 1.0 behaviour. A reinstall from a new medium also gives the new behaviour.
  - To check during implementation: that the `ab-tools` install takes over the unowned 1.0 files at `/usr/bin/recab` and the Recab app paths without refusing.
- **Recdirstat against a 1.0 recab.** Recdirstat always passes `--stop-on-stdin-close` to `recab compare`. No version switch and no second form are added (see **D9**). A 1.0 recab refuses the flag at once, before it mounts anything. Recdirstat's compare failure page shows recab's text, which names the flag, and adds one line when it does: "recab on this system is older than this window. Run `sudo recipe --system install ab-tools` once, then compare again." The rest of Recdirstat works.

This section is the answer this topic needs. The owner may settle it once for all topics (README, "Cross-cutting"); see **D8**.

## Changes by component

**recipe** (`tools/recipe`)

- `src/cancellation.rs`:
  - stdin watcher thread
  - `reason()` next to `signal()`
  - `hold()` guard that writes the `stoppable` events and defers the latch
- `src/diagnostics.rs:53-57`: a failed write sets the latch, reason `front end gone`.
- `src/cli*` / `options.rs`: the `--stop-on-stdin-close` flag on the changing commands; it starts the watcher.
- `src/system.rs` callers (`bin/recipe/system_route.rs:625,681,1662`, `release_route.rs:210`): `system::apply` and the receipt write run under `hold()`.
- The failure message for a stop by the front end: "stopped: the window that started it asked it to stop" instead of "interrupted by signal 15".
- `man recipe`: the flag and the `stoppable` event. Format doc §8.7: the event.

**recab** (`tools/recab`)

- New `src/stop.rs`:
  - latch, SIGINT/SIGTERM handlers, stdin watcher
  - `hold()` with the `stoppable` events
  - `check()`
  - an error-tolerant `tell()` writer
- `say` (`ab.rs:113-117`), `tell` (`compare.rs:322-327`) and the `Mounted::drop` warning use the new writer.
- Checks in `Inventory::capture` (per folder) and the sync loops (`sync.rs`).
- `update.rs`: `run()` puts each child's pid in the stop module's current-child slot, so a stop sends it SIGTERM at once (steps 1 and 3). Steps 4-5 under `hold()`.
- One spawn helper that sets `Stdio::null()` as stdin; `target_root::run`, `installation.rs`, `other.rs` and `update.rs` go through it.
- `error.rs`: class `stopped`, code 23.
- `main.rs`: the flag on copy, update and compare; it requires `--machine-events` or `--json`.
- `status`: nothing new. The schema rule keeps it at 11.
- REQUIREMENTS.md: the stop contract and the schema rule.

**recupdate** (`tools/recupdate`)

- New `src/stop.rs`, the same small module as recab's: latch, SIGINT/SIGTERM handlers, stdin watcher, current-child slot, `hold()`, `check()`.
- `apply.rs`: checks between steps; `run_child` fills the current-child slot; step 4 under `hold()`; the `stopped:` failure line and code 23.
- `fetch.rs`: a check between files.
- `main.rs`: the flag on `apply` and `fetch`.

**recipes and installer** (section 8)

- New `recipes/ab-tools.rhai` and `recipes/updater-app.rhai`; a `recab` prebuilt next to the desktop apps.
- `tools/recstrap/src/bin/recsetup/plan.rs:641-692`: install the groups through Recipe instead of copying the trees.
- `distro/contract/src/schema.rs:282-310`: `recab` leaves `INSTALL_TOOLS` for the target (the live medium keeps it); the two file lists go.
- `distro/builder`: the ab-only and mutable-only trees on the medium go.
- `distro/builder/os-recipes/installed-system.rhai`: the `KillUserProcesses=no` drop-in for logind and elogind.

**kit** (`tools/gui/kit`)

- `run.h/.cpp`:
  - stop-by-input mode
  - `Stopping` / `Stopped` states and `stoppable` tracking
  - bounded destruction; `QProcess` held by pointer
- `install.h/.cpp`: Stop button and stoppable note.
- `help.cpp`: the help text on stopping.
- New `kit/closeguard.{h,cpp}`: the shared close-while-running dialog, so three apps do not grow three copies.

**Recipe app**

- `client.cpp`: absolute program path, the flag on every `change()`, the query timer.
- `window.cpp:984-1058`: the close dialog through closeguard; the 8 s timer goes.
- `pages.cpp:1222-1226, 1494-1530, 1734-1738, 1780`: Stop states and "Stopped" only on the stopped class.
- `CMakeLists.txt`: the path variable and the generated policy.

**Recab app**

- `client.cpp`: absolute path; `copy` becomes `copy --machine-events --stop-on-stdin-close`; the flag on update.
- `window.cpp`: `closeEvent` through closeguard; a Stop button on the output page for copy.
- `status.cpp:8-13`: the refusal text.
- `CMakeLists.txt`: the path variable and the generated policy.

**Recdirstat**

- `window.cpp:30-34, 168-175, 280-293, 545-578`: absolute path, the flag on compare, `closeEvent`, the scan Stop, the bounded close.
- `scan.{h,cpp}`: mountinfo skip set, interruption points, current-path publication.
- `systems.cpp:318-320, 463-466`: refusal texts; read timers; the one-line hint when a compare failure names `--stop-on-stdin-close`.
- `README.md:120`: the true sentence.

**Updater** (if **D6** = yes): same absolute path (OS-41); `apply --json --stop-on-stdin-close` with the stop-by-input mode; the same Stop and close handling, through the kit.

**Recipe app**, section 8: the notice when `ab-tools` or `updater-app` is missing from the system receipt.

**Stand-ins** (`*/fixtures`)

- The stand-in `recipe`, `recab` and `recupdate` scripts watch stdin when they get `--stop-on-stdin-close`, and emit the right stop result.
- They can be told to emit a `stoppable:false` zone.
- New helper `fixtures/unsignalable`, used by all three apps. It runs the command so that the app cannot signal it: `sh` with TERM, INT and HUP ignored, and the command started in the background with stdin passed on explicitly (`"$@" <&0 & wait`). Here SIGTERM and SIGKILL from the app hit only the `sh`, which is the same position the app is in with pkexec.

**Docs**

- `docs/gui-ux-gaps.md` R13 and R32: status after the work.
- `disk/README.md`, `recab/README.md` (gui): Stop and close behaviour.

## Installed 1.0 systems

What reaches an installed 1.0 system, and how:

| Part | Ships in | Reaches a 1.0 system |
|---|---|---|
| recipe: flag, watcher, `hold()` | base | by the update (`recab update` on A/B, `recupdate apply` on mutable) |
| recupdate: stop module | base | by the update |
| Recipe app, Recdirstat | `rec-apps` | by the update (group in the receipt) |
| `KillUserProcesses=no` drop-ins | base `/etc` | by the update |
| recab: stop module, `stopped` class | `ab-tools` (section 8) | after the one manual step `sudo recipe --system install ab-tools`; then by every update |
| Recab app | `ab-tools` | same as recab |
| Updater | `updater-app` | after `sudo recipe --system install updater-app`; then by every update |

The 1.0 apps are the ones that run the first update, and they still have the old behaviour. The release notes for the release carrying this work say:

> While the update runs, keep the Recab app (or Updater) window open until it says it is done. In 1.0, closing it does not stop the update cleanly.
>
> After the update, run once: `sudo recipe --system install ab-tools` (A/B systems) or `sudo recipe --system install updater-app` (other systems). This brings recab and its window, or the Updater, up to date. Later updates keep them current by themselves.

Mixed versions, and what each does:

- New recipe, new Recipe app: they arrive together. On A/B both come with the new root; on mutable the same apply replaces both.
- New recupdate, 1.0 Updater: the 1.0 Updater runs `recupdate apply --json` without the flag. That keeps working as today.
- New Recdirstat, 1.0 recab: `recab compare` refuses the flag before it changes anything, and Recdirstat names the manual step (section 8). The other tabs work.
- New recab (`ab-tools` installed), 1.0 recipe: cannot happen. `ab-tools` is installed by a recipe that already knows it, from the same release.
- A person who installs `rec-apps` alone from a newer recipes tree, ahead of base, gets the clap error on the first change. The error names the unknown flag, and the fix is to update the system. This case is listed, not guarded; no version switch is added.

No reinstall is needed. No on-disk state changes format.

## Verification

All of this runs locally, not in CI, once all of the work is written. CI keeps its quick checks: `cargo check`, clippy, and the GUI compile if the GUI-CI topic adds it. No unit tests are added. The checks below are CLI runs of the real binaries, VM scenario steps and GUI stories.

**Fail-before.** Each check below is first run against the binaries and apps from before the change, and must fail there in the way the finding describes: under `unsignalable`, the stand-in is still running after Stop; `recab copy` with stdout closed panics; the scan window does not close within 3 s on a hanging folder. A check that passes before the change proves nothing and is rewritten.

**recipe CLI runs (non-root, the existing e2e runner in `tools/recipe/tests`)**

- `stop_on_stdin_close_during_build`: install a local fixture recipe whose build sleeps. Close the test's write end of stdin during the build. Expect:
  - exit 143 within 10 s
  - a `failed` event with category `cancelled`
  - no receipt
  - the fetched source kept
- `front_end_gone`: same setup, but close stdout and stderr readers instead. Expect the same result, and no panic in the log.
- `stoppable_zone_defers`: a `--package-root` install. The runner waits for the `stoppable:false` event, then closes stdin. Expect the apply to complete, the receipt to be written, a `stoppable:true` event, and then the run to end as stopped. No hook is built into recipe for this. (Covers that a stop never lands inside apply.)
- `children_get_null_stdin`: a fixture recipe whose build step runs `cat` with no input. With the flag, the build ends at once, as it does today without it.

**recab VM steps (extend `testing/install-tests/src/scenarios/other_root.rs`; new step group `stop_contract`)**

- `recab compare --json --machine-events --stop-on-stdin-close` with stdin from a FIFO. Close the FIFO after the first `step` event. Expect:
  - exit with class `stopped` within 30 s
  - no `/run/recab/compare` in `/proc/self/mountinfo`
  - the lock free (a second `recab compare` starts)
- `recab copy --stop-on-stdin-close`, stopped mid-sync. Expect class `stopped`, the other root without an entry, and `recab status` showing `other_bootable: false`. Then a plain `recab copy` succeeds, and `other_bootable` is true again.
- The same `copy` with stdout closed instead of stdin. Expect no panic text and class `stopped`.
- `recab update --json --stop-on-stdin-close` against the scenario's local release, stopped while step 1's `recupdate fetch` is silent, and again during step 3's apply. Expect class `stopped` within 30 s each time, and no `recupdate` or `recipe` process left (`pgrep -x`, checked once after the exit).
- `ab_tools_on_1_0`: the existing 1.0-to-latest update path of topic 03's scenario, then `recipe --system install ab-tools` and the restart. Expect `/usr/bin/recab` to be the new one (`recab compare --help` lists the flag) and the receipt to hold `ab-tools`. A second update keeps it.

**recupdate VM step (the mutable update scenario of topic 15)**

- `recupdate apply --json --stop-on-stdin-close`, stopped during step 3. Expect code 23, the update record still there, and a plain `recupdate apply` that then finishes.

**GUI stories** (`--shots`, offscreen, with the `unsignalable` helper as `*_ROOT_HELPER`)

- Recipe app:
  - `stop-root-run`: Stop during install, then "Stopping…", then "Stopped". The stand-in process is gone within 10 s.
  - `close-root-run`: close, then "Stop it, then close". The window stays until the process has exited, then closes. No 8 s close.
  - `no-stop-zone`: the stand-in emits `stoppable:false`. Stop is disabled and the note shows. The close dialog offers "Close when it is done".
  - `query-timeout`: the stand-in `list` hangs and `RECIPE_GUI_QUERY_SECONDS=2`. The problem page shows the text, and "Try again" works once the hang is off.
  - `absolute-helper-path`: the helper-log records an absolute recipe path.
- Recab app:
  - `close-during-copy`: the new close dialog, then the stand-in stops.
  - `stop-update`: Stop on the install page during step 1; disabled during the stand-in's step-4 zone.
  - `schema-mismatch`: the stand-in answers schema 12, and the page shows the new text.
- Recdirstat:
  - `stop-compare-root`: under `unsignalable`, Stop ends the stand-in and the page says "Comparison stopped".
  - `close-during-compare`
  - `scan-stop`: a big sample tree; Stop shows a partial tree with the note.
  - `scan-skips-mounts`: `DISK_GUI_MOUNTINFO` lists a folder of the sample tree. The folder is not stat'ed (the stand-in folder is made unreadable to prove it) and is listed as not counted.
  - `close-while-scanning`: the window closes within 3 s.

**Manual check on a booted desktop VM** (libvirt session domain, both OSes), with real pkexec and a real polkit agent:

1. Start a long install in the Recipe app. Press Stop. Check that `ps` shows no root `recipe` within the stop time.
2. Repeat with the window closed instead.
3. Repeat with a logout.
4. Log out while the install is in its no-stop zone (the apply). Check that the apply finished, the receipt is written, and no root `recipe` is left. Check that `loginctl show -p KillUserProcesses` says `no` (systemd and elogind both ship `loginctl`).
5. Recdirstat compare: Stop, then check that `/run/recab/compare` is not mounted.
6. The Updater: Stop during the download, then "Install" again finishes.

This is the one step no stand-in can prove. It is listed as such, and is not replaced by a stand-in.

## Owner decisions

- **D1 — How the app asks to stop.** A public, documented flag `--stop-on-stdin-close`, or the same behaviour implied whenever `--machine-events` / `--json` is given?
  *Recommended:* the explicit flag. Scripts that pipe `--json` and close stdin early would otherwise be stopped by surprise.
- **D2 — Stop buttons in the Recab app.** Should `recab copy` and `recab update` get a Stop button, or only the close warning that RAB-18 asks for?
  *Recommended:* add Stop. The machinery is the same, and a 20-minute copy with no way out is the same problem as REC-09.
- **D3 — Schema rule.** Bump only on breaking change, with exact-match readers and a better refusal text, or the audit's "accept >= 11"?
  *Recommended:* bump only on breaking change with exact match.
- **D4 — Read limits.** 60 s for local reads, 300 s for `updates --upstream`, and no timer while pkexec waits for the password. Are these values right?
  *Recommended:* yes. Use the simple rule "no timer on helper reads" unless the owner wants the first-byte refinement.
- **D5 — Closing during a no-stop part.** The window waits ("Close when it is done"), or it closes at once and leaves the part to finish on its own?
  *Recommended:* the window waits. A logout still works and is safe because the zone is short and finishes anyway, as long as `KillUserProcesses` is `no` (D10).
- **D6 — Updater in scope.** Should the Updater's absolute path (OS-41) and its Stop and close handling be done here, since it uses the same kit `Run` and install page? Yes means recupdate gets the stop module too (section 1, "recupdate").
  *Recommended:* yes. If no, the Updater keeps its close warning with no Stop, and its client never turns on the stop-by-input mode.
- **D7 — Re-attach after a restart.** A change survives only until its next safe point once the window is gone; no app can watch a running change again. Accept this, or plan a root service (option 2) later?
  *Recommended:* accept it for 1.x. Revisit only if long system changes become common.
- **D8 — How recab, the Recab app and the Updater reach installed systems.** Make them the Recipe groups `ab-tools` and `updater-app`, installed with a receipt and kept current by every update, with one manual `recipe --system install` on 1.0 systems (section 8)? The other way is to put recab into the base for both OSes; that gives mutable systems a recab they must not use, and `recupdate notify-user` decides A/B by whether `/usr/bin/recab` exists (`recupdate/src/notify.rs:55`). This choice also settles the README's cross-cutting point for topics 01, 12, 14, 17, 23 and 24.
  *Recommended:* the two groups, decided once for all topics.
- **D9 — Recdirstat against a 1.0 recab.** Always pass the flag and, when recab refuses it, name the manual step; or read a capability field from `recab status` and run compare without Stop on an old recab?
  *Recommended:* always pass the flag. A capability check is a second form, which the standing rule rules out; compare only reads, and the refusal comes before anything is mounted.
- **D10 — Pin `KillUserProcesses=no` on both OSes.** It makes logout during a change stop at a safe point instead of a SIGKILL. It also means a person's own background programs outlive a logout, which is the usual desktop behaviour today.
  *Recommended:* yes.

## Dependencies and size

- **Needs:**
  - `09-recipe-root-safety`: its journal for `system::apply` and the no-stop zone here cover the same window. Land the `hold()` guard so the two fit.
  - `14-ab-rollback-robustness`:
    - RAB-08, the shared lock: a stopped `recab copy` must release the lock that Recipe will also take.
    - RAB-16, env overrides only in test builds: keeps the stand-in overrides out of root binaries. The GUI overrides used here are not affected.
    - RAB-17, update classes: `stopped` joins `PartialUpdate` there.
  - `15-mutable-updates-and-updater`: recupdate's `apply.rs` and the Updater change there too. The stop module lands in step with it.
  - `03-security-update-process`: its 1.0-to-latest update scenario is where `ab_tools_on_1_0` runs. Its "bridge procedure" takes `recab` from `base.tar.zst`, where recab is not; section 8 is the way recab gets there instead.
- **Unblocks:** the GUI real-engine and CI topic (REC-10, RDS-02, RDS-03). Its first real pkexec runs need a Stop that works before anyone can test "Stop" honestly.
- **Related, not needed:** `02-release-key-and-channel-trust` and `03-security-update-process` for how the release reaches 1.0 systems; nothing new is asked of them.
- **Size: L, near XL with section 8.** Small Rust work in recipe, recab and recupdate (one module each, plus checks and flags). Moderate kit and app work in four apps. Two group recipes, a recab prebuilt, and the recsetup change. New stand-ins and about 15 stories. VM steps for recab, recupdate and the 1.0 path, and a manual desktop pass on both OSes.

## Review response

One reviewer, verdict "accept with changes". Every point was checked against the code.

- **(major) Updater in scope under D6, but recupdate has no stop contract.** Accepted. recupdate has no signal handling (`tools/recupdate/src`, `apply.rs:190-310`). Section 1 now gives recupdate the same stop module, with `apply` and `fetch` taking the flag, step 4 under `hold()`, and a stop leaving the update record. The kit never adds the flag by itself; each client opts in per command. D6 says what "no" means.
- **(major) Compile-time path breaks the standalone Recipe window.** Accepted. `web-install.sh:698-702` picks `/usr` or `/usr/local`. Section 5 now finds the program once at start in a fixed list (compile-time path, `/usr/bin`, `/usr/local/bin`), never in PATH. The policy is still generated from the compile-time path.
- **(minor) Recab app runs plain `recab copy`; no class or events.** Accepted. Confirmed at `gui/recab/src/client.cpp:42-45` and `recab/src/main.rs:174-179`. The app now runs `recab copy --machine-events --stop-on-stdin-close`; the flag requires a machine mode; section 1 names the stream for each command (stderr for recipe, copy, compare; stdout for `recab update --json` and `recupdate apply --json`). A stop is told apart by code 23, which the `failed` event and the exit code both carry.
- **(minor) recab cannot check a latch while blocked reading a child.** Accepted. Confirmed at `update.rs:121-140`. The stop module keeps the current child's pid, and whatever sets the latch sends it SIGTERM at once. This covers `recupdate fetch` (step 1), `recipe apply-release` (step 3) and recupdate's own apply child.
- **(minor) pkexec already matches the action through PATH.** Accepted. Section 5 reworded: the absolute path only makes sure the policed program is the one that runs. The wrong `recab.policy` line was also corrected (`:21`, not `:39`).
- **(minor) Logout safety depends on `KillUserProcesses`.** Accepted. Nothing in the repository sets it. Section 3 now pins `KillUserProcesses=no` with a logind/elogind drop-in written by `installed-system.rhai`, which reaches 1.0 through the base's `/etc`; topic 09's journal covers a SIGKILL anyway. The manual check adds a logout inside the no-stop zone. New decision D10.
- **(minor) 60 s read limit may fire on a store lock.** Accepted as a check, no design change needed. The reads take no change's lock: the profile lock is only in install and remove and gives up after 30 s (`recipe/src/packages.rs:201,260,299-327`); destination locks are only taken by runs. Section 4 says so and keeps a "busy" answer as the rule if implementation finds a read that waits.
- **(minor) Children now inherit an open stdin.** Accepted. Section 1 makes `/dev/null` stdin for every child part of the contract, through one spawn helper per tool, with a CLI check (`children_get_null_stdin`) instead of a unit test.
- **(brief fact) recab ships outside `base.tar.zst`.** Accepted; this also corrects the first version, which said recab is in base and that `rec-apps` and recab arrive together. recab, the Recab app and the Updater never change after install (`distro/builder/README.md:321-326`, `release_route.rs:397-430`). New section 8 makes them the Recipe groups `ab-tools` and `updater-app`, with one manual step on 1.0 systems, release-note text and a Recipe app notice. Recdirstat names the step when a 1.0 recab refuses the flag. New decisions D8 and D9.
- **(brief fact) No unit tests.** Accepted. Verification now uses CLI runs of the real binaries, VM scenario steps, GUI stories and fail-before runs. The stub hook in `stoppable_zone_defers` is gone; the runner closes stdin when it sees the `stoppable:false` event.
