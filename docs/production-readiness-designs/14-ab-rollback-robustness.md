# A/B rollback robustness

Findings covered: RAB-02 (high), RAB-05 (medium), RAB-06 (medium), RAB-07 (medium), RAB-08 (medium), RAB-17 (low)

Code read at: recab `128d5b7`, Recipe `774d93c`, recinit and the GUI in the same superproject checkout (2026-12-07). Nothing was built or run.

## Problem

recab's promise (CLI text `tools/recab/src/update.rs:92-94`, GUI `tools/gui/recab/src/window.cpp:286` and `:312`) is: "if the updated root does not start, the computer starts the previous root again". Today that holds only for user-space emergencies, timeouts and kernel panics. Six gaps:

### RAB-02: a trial root that fails in the initramfs waits forever

- The installed initramfs reboots on failure only when the command line has `rd.emergency=reboot` (`tools/recinit/templates/init_installed.template:28-36`, `:56`; the word is `FAIL_REBOOT_OPTION`, `tools/recinit/src/live.rs:49-52`, `:164-166`). Otherwise `fail()` runs `exec busybox sh`.
- recab's entries carry only `root=PARTUUID=… ro rootwait panic=10` plus `recab.immutable` (`tools/recab/src/entry.rs:17`, `:127-150`). Nothing on the repo's entries sets `rd.emergency=reboot` (only `live.rs:51` names it).
- `recab update` installs exactly the files that can fail here: a new kernel and initramfs for the other root (`update.rs:382-387`, `boot.rs:263-285`).
- The VM scenario has to cut the power itself (`testing/install-tests/src/scenarios/other_root.rs:11-15`). REQ-6 states the hang as the contract (`tools/recab/REQUIREMENTS.md:55-56`).
- What already works: the one-time pick is consumed by systemd-boot as it boots (`boot.rs:6-9`), so any reboot after a failed trial starts the default. A kernel panic reboots after 10 s (`panic=10`). A missing or broken `/init` ends in a kernel panic, so it reboots too. Only the initramfs's own `fail()` path waits, and a kernel that hangs without panicking.

### RAB-05: copy and update overwrite the fallback root while the booted root is unproven

- `copy` and `update` always write the other root (`ab.rs:128-245`, `update.rs:352-405`). Neither looks at the boot default.
- When the booted root is not the default (a trial boot whose `recab started` has not finished, a manual menu pick, a failed `set_default`), the other root is the default: the only root known to start. `copy_locked` removes its entry first (`ab.rs:205`), then rewrites it.
- Correction to the audit: recab does not change the boot default variable here. It destroys the root the default names. While the entry is missing, systemd-boot finds no default entry and boots the first entry it has, which is the unproven root. After the copy, the default names a copy of the unproven root. Either way the fallback is gone.

### RAB-06: a "degraded" root becomes the default

- systemd's `degraded` maps to `Startup::Failed` (`tools/recab/src/init_system.rs:268`); on OpenRC any failed or crashed service does the same (`init_system.rs:313-370`).
- `started` treats `Running` and `Failed` alike and makes the booted root the default (`ab.rs:307-313`). A release that breaks NetworkManager, the display manager or D-Bus becomes the permanent default, while the GUI says the previous root starts if it "does not start".
- When the failed-unit list cannot be read, `listed()` prints a warning and returns an empty list (`init_system.rs:377-382`), so an unreadable list looks healthy.

### RAB-07: boot-other checks only ESP files

- `pick_other` refuses only when the other root's entry or a file it loads is missing on the ESP (`ab.rs:263-277`). Update step 5 uses the same function (`update.rs:391`).
- It does not look at the other root itself. The initramfs skips mounting the other root when `e2fsck -p` fails or takes over 60 s, or the mount fails (`init_installed.template:211-226`, `tools/recinit/src/installed.rs:9`), and boots on. Status reports `other_mount: null` (`ab.rs:52-63`) but `other_bootable: true` (`ab.rs:96`).
- A Recipe system change that stopped half-way leaves the other root half-written with its entry in place: Recipe never touches the ESP.
- A root without a working init (the scenario's own break, `other_root.rs:11-15`) is picked without a word.

### RAB-08: recab and Recipe use different locks

- recab holds `flock(/run/lock/recab.lock)` for copy, update, boot-other, started and compare (`tools/recab/src/target.rs:84`, `:166-185`). It blocks silently.
- Recipe's system route writes the other root (`tools/recipe/src/bin/recipe/system_route.rs:1-14`, `:111-125`) under its own `change.lock` in the producer directory (`system_route.rs:1045-1069`). It never takes recab's lock.
- So `recab copy` can wipe and refill the other root while `recipe --system install` writes into it. Each sees a consistent world only by luck.
- A naive fix deadlocks: `recab update` holds `recab.lock` and runs `recipe --system apply-release` as a child (`update.rs:375-380`). If that child took `recab.lock` with a new `open()`, it would wait on its own parent.

### RAB-17: update's copy failures are unclassified; two outputs have no schema

- In `copy_locked`, only the final boot-file write is classified `PartialUpdate` (`ab.rs:233-238`). Errors from `make_filesystem`, `mount`, `remount_writable`, `apply` and `verify` (`ab.rs:211-230`) happen after the entry was removed (`:205`) but leave with no class: exit 1, `class: null`. `update` calls `copy_locked(...)?` bare (`update.rs:369`), so the same holds inside update. Steps 3 and 4 do use `other_left` (`update.rs:338-349`, `:380`, `:387`).
- `recab update --json` prints `step`, `progress`, `done` and `failed` lines built with `serde_json::json!` (`update.rs:67-106`). `boot-other --json` prints an ad-hoc object (`tools/recab/src/main.rs:222-233`). Neither is in the contract (`tools/recab/src/contract.rs:15-22`), so `tools/recab/docs/` has no schema for them.

## Constraints and prior decisions

- recab owns the ESP; Recipe never writes it. Recipe finds the other root only through `recab status --json` (`system_route.rs:128-170`).
- REQ-6's rule stays the heart: the boot default is the root that last finished starting; a trial is a one-time pick.
- recab: nothing old stays. The REQ-6 sentence about waiting at the initramfs shell is removed, not kept beside the new rule.
- Gates always have an override, and refusal text gives facts and the way forward.
- No AI calls anywhere. No new format version switches; status gets one schema bump.
- AcornOS (OpenRC, musl) and LevitateOS (systemd) share recab and recinit's installed initramfs; every rule here must work on both.
- 1.0 systems exist. They update with the 1.0 `recab update`, which runs the booted root's own `recipe` and writes the new root's entry with 1.0 code.
- **recab is not in `base.tar.zst` today.** It is a live-medium tool (`ToolLayer::Overlay`, `distro/builder/src/pipeline/live_tools.rs:35-47`). `recsetup --boot ab` copies it and its `recab-started` service into the target (`tools/recstrap/src/bin/recsetup/plan.rs:22`, `:657`). Recipe and recupdate are in the rootfs, so in the base (`live_tools.rs:48-49`). An update writes the new base into the other root and keeps the recab binary it found there (`README.md:395` of this folder). So a 1.0 system keeps its 1.0 recab after any number of updates, and every recab change in this design reaches nobody already installed until recab ships in the base. Section 0 makes that change.
- Topic `01-per-machine-state` adds `/var/lib/recab/other.json`, `recab other-written` and status schema 12, and hands RAB-05 and RAB-08 to this topic (`01-per-machine-state.md:141`, `:218`). This design builds on that file and command.
- CI stays quick checks; the proof is local VM scenarios in `testing/install-tests`.

## Options considered

**RAB-02**
- *systemd-boot boot counting* (`<id>+3.conf`, renamed by the loader on each try, blessed after success). Rejected: entry names would change on every boot, and recab's whole ESP model is fixed names (`entry.rs:33-60`, `boot.rs:87-103`). systemd-boot still boots an explicit default even when it is marked bad. On OpenRC, recab would have to do the blessing itself. It also does not help with hangs. The one-time pick already gives "try once".
- *`rd.emergency=reboot` on every entry.* Rejected: the default root's initramfs would reboot in a loop on a real disk problem (fsck exit > 3), where a shell is the only way to repair.
- *initramfs reads `LoaderEntrySelected` against `LoaderEntryDefault` from efivarfs and decides itself.* Rejected: it needs efivarfs and UTF-16 parsing in busybox sh, and it breaks on firmware without writable variables. An entry option is simpler and visible.
- **Chosen:** the option on every recab entry that is not the default, reconciled by `recab started`.

**RAB-05**
- *`--force` on copy and update.* Rejected in favour of one explicit command (`recab keep`) that ends the trial. That covers every case where a person wants to write the other root anyway, and it works the same for copy, update and Recipe.

**RAB-06**
- *A fixed must-pass unit list per distro.* Rejected as the main rule: it has to be kept in step with both images, and misses anything not on it. The chosen rule compares with the last good start of the default root ("new failures").
- *Reboot on a new failure, like an emergency.* Rejected as the default (see **D2**): startup has finished, a person may be logged in, and a reboot loop of manual retries follows. Holding the default back gives the same rollback at the next start without killing a session.

**RAB-07**
- *A full `e2fsck -n -f`.* Rejected: minutes on a full root. `e2fsck -n` without `-f` reads the clean flag and the error state in a second; the initramfs already did the full preen at boot.
- *Refuse on any hand change (01's fingerprint differs).* Rejected: hand changes in the other root are a person's choice; boot-other notes them only.

**RAB-08**
- *Recipe skips the lock when an environment variable says the parent holds it.* Rejected: unverifiable. The chosen form passes the locked descriptor itself and checks it.
- *recab calls Recipe through a socket or daemon.* Rejected: far too large.

## Design

### 0. recab ships in the base (delivery for everything below)

**Rule:** from 1.1 on, recab, its `recab-started` service and its runtime policy are part of the system tree of both OSes, so they are in `base.tar.zst` and in every installed root (**D9**).

- Builder: `recab` moves from `ToolLayer::Overlay` to `ToolLayer::Rootfs` in `LIVE_TOOLS` (`live_tools.rs:47`). The package tree already holds the service and its enable link (`tools/recab/src/package.rs:1-6`, `:30-45`), so nothing new is packaged. The live medium still has it, because the live rootfs is built from the same tree.
- recsetup stops copying the live binary into the target (`plan.rs:22`, `:657`): the target already has it from the base. Nothing old stays.
- Mutable installs now carry recab too. `recab-started` must do nothing there: the systemd unit gets `ConditionPathExists=/usr/lib/recab/immutable`, and the OpenRC script exits 0 at once when that marker is missing. Every other recab command on a mutable root already refuses with its own text.
- Update path: `recab update` (1.0 code) runs `recipe --system apply-release` (1.0 code), which writes the 1.1 base, now with `/usr/bin/recab` 1.1, into the other root. The first 1.1 boot runs 1.1 `recab started`. From then on the booted root's recab is always the release's own.
- Without this section, the recab parts below reach only fresh 1.1 installs. A 1.0 system would then need a reinstall, or a manual copy of `/usr/bin/recab` from the 1.1 medium into both roots. The release notes would have to say so.

### 1. Trial entries reboot on initramfs failure (RAB-02)

**Rule:** an A/B entry carries `rd.emergency=reboot` only while the *other* slot is the bootable boot default (`default_slot() == Some(other)`, `boot.rs:87-103`). The default root's entry never carries it. When there is no bootable A/B default (`default_slot()` is `None`: the default names another system's entry, or the default slot's boot files are missing), both A/B entries stay plain. systemd-boot then falls back to some entry, and that entry must keep its shell on failure, or the machine reboots in a loop with no way to repair.

- `entry.rs`: a constant `TRIAL_OPTION = recinit::live::FAIL_REBOOT_OPTION`. `Entry::new` takes `trial: bool` and appends it after `recab.immutable`. `extra_options` drops `rd.emergency=…` from copied options (add `"rd.emergency="` to `OWN_OPTIONS`, `entry.rs:24-31`), so a copied entry never inherits the source's state. A new `Entry::with_trial(bool)` rewrites only the `options` line(s), keeping other lines as written.
- Writers: `copy_slot` and `install_boot_files` (`boot.rs:241-285`) write the other root's entry with `trial: true`. Section 2's rule means copy and update only run while the booted root is the default, so this matches the rule at write time. The A/B `recab init` writes both entries (`tools/recab/src/installation.rs:242-253`) and makes A the default: A gets `trial: false`, B gets `trial: true`. The mutable `recab init` (`init.rs`) and the mutable entry (`slot: None`) never get it.
- `recab started`, when it makes the booted root the default (`ab.rs:307-313`), does this in order. Each step is a durable write (`target_root::write_durable`):
  1. rewrite the booted root's entry without the option;
  2. `set_default(booted)`;
  3. rewrite the other root's entry, if present, with the option.

  A crash between 1 and 2 leaves the old default unchanged and the booted entry plain: the next boot starts the old default normally. A crash between 2 and 3 leaves the other entry plain: this matters only for a manual pick of the other root, and the next `started` repairs it.
- **Reconcile every boot:** `started`, whatever the verdict, takes the lock and makes the entries match the rule: when `default_slot()` is `Some(d)`, entry `d` plain and the other entry with the option; when it is `None`, both plain. It writes only when an entry differs. This is also how 1.0 systems get the option, once section 0 has put the new recab in their root (section "Installed 1.0 systems").
- Result: a trial boot that fails anywhere in the initramfs (root not found within the deadline, fsck failure, kernel/initramfs release mismatch, no slot marker, init missing) prints its error, syncs and reboots. The one-time pick was consumed, so the default starts. A manual menu pick of the non-default root behaves the same, as REQ-6 says.
- Text: `fail()` without the option keeps the shell. The initramfs cannot tell whether it is the default (an entry written by 1.0 recab has no option, yet it is a trial), so the added text does not depend on state: "If this root was just updated or picked once, switch the computer off and on: the boot default starts. To start the other root, restart and pick it in the boot menu. To repair this root, start the other root and run `recab copy`." The rendered template is the new root's initramfs, which `recab update` takes from `boot.tar.zst`, so this text reaches even the first update from 1.0.
- **Not covered, stated:** a kernel that hangs without panicking, before the initramfs runs, still needs a power cycle. Only a hardware watchdog armed by firmware or the kernel covers that (**D6**, deferred).

### 2. One rule for writing the other root: the booted root must be the default (RAB-05)

**Rule:** while the booted root is not the boot default and the other root can be started (`other_bootable`), nothing writes the other root. This covers `recab copy`, `recab update`, `recab other-written --begin` (so every Recipe system change, section 4) and `recab boot-other`. boot-other is allowed: it only picks.

- The check is one function, `Running::require_proven()`, called under the lock before anything is read or written. When the other root is not bootable (a copy never finished, no entry), there is nothing to lose, and the rule does not apply.
- Refusal: exit 21, class `refused`. Text by state:
  - startup still running: "Root B started at this boot and has not finished starting yet, so it is not the boot default. Root A is the boot default: the root that starts if B fails. Copying now would overwrite it. Wait until startup finishes (`recab health` waits for it), or run `recab keep` to make root B the default now."
  - held back (section 3): "Root B finished starting, but these services failed that started on root A: NetworkManager.service. Root B was not made the boot default, so the next start goes back to root A. Copying now would overwrite root A. To keep root B anyway, run `recab keep`, then copy again."
  - other reasons (the default names another system, or `set_default` failed earlier): the same facts and `recab keep`.
- **Override: `recab keep`** (new command, needs root, takes the lock). It makes the booted root the default with the same three steps as `started` (section 1) and clears the held-back state. It writes the baseline (section 3) only when startup has finished, because only then is the failure list known. While startup still runs, it writes `"kept": true` into `/run/recab/started.json`, and `started` writes the baseline when startup ends, without judging new failures. It prints "Root B is now the boot default. Root A is the previous system; `recab copy` or `recab update` will overwrite it." JSON: `{schema_version, booted, made_default}`. It refuses only on a mutable install. One override serves copy, update and Recipe; no per-command `--force`.

### 3. A new failure holds the default back (RAB-06)

**Rule:** a root that finished starting becomes the default only when nothing failed that did not also fail at the last good start of the current default root.

- **Baseline file** `/var/lib/recab/last-good.json` (shared `/var`, written by recab only, under its lock, by rename):

  ```json
  { "schema_version": 1, "slot": "A", "boot_id": "…", "init": "systemd",
    "failed": ["bluetooth.service"], "at": "2026-12-20T10:00:00Z" }
  ```

  Written by `started` each time the booted root finishes starting and is (or becomes) the default, and by `recab keep`.
- `started` with `Running` or `Failed`, when the booted root is not the default:
  - The baseline is used only when its `slot` is the current default slot and its `init` matches. No usable baseline (first boot after this lands, `/var` lost) means today's rule: make it the default and write the baseline.
  - `new_failures = failed(this start) − baseline.failed`, by exact unit or service name.
  - Empty: make it the default (section 1 steps), write the baseline.
  - Not empty: do **not** make it the default. Do not reboot. Write `/run/recab/started.json` with `{"verdict": "held_back", "new_failures": […], "baseline_slot": "A"}` and print to the journal/kmsg: "recab: root B finished starting, but NetworkManager.service failed, which started on root A. Root B stays running until the next start, which goes back to root A. To keep root B, run `recab keep`."
- When the failed list cannot be read, `listed()` returns an error marker instead of an empty list. `started` treats that as a new failure named `(failed services could not be listed: <reason>)`. That is a gate, and `recab keep` overrides it (**D10**).
- AcornOS risk, stated: `openrc_failed` errors on any stderr from `rc-status --crashed`, and counts every boot-runlevel service that is neither started nor inactive (`init_system.rs:399-427`). So a release that adds a service needing hardware a machine lacks is held back on that machine. That is the rule working as written: the service did not fail on the old root. The held-back text names the service, and REQUIREMENTS and the release notes say: "A service that needs hardware this computer does not have can hold an update back. Run `recab keep` if the rest works." The VM scenarios check on both OSes that a stock update has an empty `new_failures` and a readable list (Verification), so the gate does not fire on every machine.
- When the booted root already is the default, a `Failed` start changes nothing, as today, but refreshes the baseline. Its own failures are the norm it is judged against later.
- `Emergency` and `TimedOut` keep today's behaviour (restart into the default when not the default).
- `/run/recab/started.json` is written for every verdict (`starting` at service start, then `default`, `made_default`, `held_back`, `restarting`, `inconclusive`). `recab status` reads it, so it can say "still starting" or "held back".
- Promise text changes everywhere to say what is true: "If it does not finish starting, the computer starts root A again on its own. If it finishes starting with a service failing that worked on root A, it stays running but is not kept: the next start goes back to root A, unless you choose to keep it."

### 4. One lock, passed down by descriptor (RAB-08)

**Rule:** every writer of the other root, recab or Recipe, holds `/run/lock/recab.lock`. A process that holds it passes it to the children that must also hold it. The lock order is always `recab.lock` before Recipe's `change.lock`.

- **Passing:** the holder's own descriptor keeps `FD_CLOEXEC` (Rust's default). Only the one child that must hold the lock gets it: in that child's `pre_exec`, `dup2` the descriptor to a fixed number (`dup2` leaves the copy without `FD_CLOEXEC`), and set `RECAB_LOCK_FD=<that number>`. The child (`Target::lock()` in recab, a new `recab_lock()` in Recipe):
  1. reads `RECAB_LOCK_FD`, `fstat`s that descriptor and `/run/lock/recab.lock`, and compares device and inode;
  2. when equal, `flock(fd, LOCK_EX|LOCK_NB)`. It succeeds because the child shares the parent's open file description, which already holds the lock;
  3. sets `FD_CLOEXEC` on it again at once, so builders, Ginux-launched programs and daemons that Recipe starts never inherit it. It passes it on only to its own `recab` calls, the same way;
  4. never calls `flock(LOCK_UN)` on it, since that would also release the parent's lock. Closing it at exit is harmless: the parent still holds the description;
  5. when the variable is missing or the inode differs, it ignores the variable and locks normally.
- **Waiting with words:** `lock()` first tries `LOCK_NB`. When the lock is busy it prints the holder's line, then blocks. The holder writes `pid command started-at` into the lock file after locking, for example "recab: waiting for `recipe --system install htop` (pid 4121, since 10:02:11) to finish".
- **Recipe's system route** on an A/B system (`immutable()`, `system_route.rs:73`). On a one-root system and with `--root DIR`, nothing changes. Two paths:
  - *Writing commands* (`install`, `update`, `remove`, and `apply-release`, `system_route.rs:928-937`, `:984-989`): take `recab_lock()` (inherited or waiting, with "Waiting for recab (copy or update) to finish…"), then `change_lock(wait)`. Always this order.
  - *Reports* (`installed`, `state`): today they take `change_lock` without waiting, after `roots()`, and run `settle()`, which writes wiped packages back into the other root (`system_route.rs:981-1025`, `:201-240`). A report never waits, so: try `recab_lock()` without waiting, then `change_lock` without waiting, in that order. If either is busy, or `recab other-written --begin` refuses (section 2's rule during a trial or hold-back), skip `settle()` and print the existing note, extended for the refusal: "The running root is not the boot default yet, so this reports the roots as they are now, without first writing again what a copy wiped from the other root." The report itself still prints. The lock order stays `recab.lock` before `change.lock` on every path, so no report can deadlock with `recab update`.
- **Recipe marks its writes** through 01's command, extended here:
  - `recab other-written --begin --by "<command>"` runs before the first write into the other root. It applies the RAB-05 rule (refuses while unproven, with recab's text, which Recipe prints as-is) and records `"writing": {"by": …, "since": …}` in `/var/lib/recab/other.json`.
  - `recab other-written` runs after a successful write. It clears `writing` and records the fingerprint (01).
  - Recipe passes its lock to both calls through `RECAB_LOCK_FD`. A Recipe run that dies leaves `writing` set; section 5 reads it.
- **recab update:** step 3 runs Recipe with `RECAB_LOCK_FD`, so Recipe's lock succeeds at once and its `other-written` calls nest correctly.
- Deadlock check: a separate `recipe` waits on `recab.lock` while update runs. Update's child Recipe has the lock by descriptor and takes `change.lock`, which is free because the waiting Recipe has not taken it yet (lock order). No cycle.

### 5. The other root's health (RAB-07)

`Running::other_health()` returns a list of problems (facts). The other root is healthy when the list is empty. Checks, cheapest first:

1. **Mounted.** `other_mount` is set (`ab.rs:52-63`). When it is not, run `e2fsck -n <device>` (no `-f`, killed after `OTHER_FSCK_SECS`, read-only, needs root, only under the lock so no `recab copy` runs `mkfs` on the same device):
   - exit 0: healthy, with a note ("not mounted; its filesystem is marked clean");
   - killed by the timeout: a problem with its own text: "e2fsck -n did not finish within N s, so the state of root B's filesystem is unknown. `recab copy` creates it anew.";
   - otherwise a problem: "root B's filesystem has errors (e2fsck -n exit 4), so this boot did not mount it. `recab copy` creates it anew."
2. **Its own marker** `usr/lib/recab/immutable` names the other slot and this machine's `/var` PARTUUID (same three-field grammar the initramfs reads, `init_installed.template:149-153`).
3. **Its init resolves** inside the root (the same test as `init_installed.template:233-235`, done with `RESOLVE_IN_ROOT`).
4. **No unfinished write**: `other.json` has no `writing`. Problem text: "a system change into root B (`recipe --system install htop`, started 10:02) did not finish. Run the same command again, or `recab copy`."
5. A hand change (01's fingerprint differs) is a note, not a problem.

Uses:

- `recab boot-other` refuses (exit 21) when the list is not empty, printing each problem and the way forward, ending with "`recab boot-other --unchecked` picks it anyway." `--unchecked` skips checks 1-4. A missing entry or boot file still refuses: there is nothing to start.
- Update step 5 runs the same checks. After a good copy and apply they pass by construction. When they do not, the update ends `PartialUpdate` with the problems.
- Where the checks run: only `boot-other`, update step 5 and `recab started` (once per boot) run them, each under the lock. Each writes the result to `/run/recab/other-health.json` with the boot ID. `copy`, `update` and Recipe's `other-written` delete that file when they start writing the other root.
- `recab status` never runs `e2fsck`. Recipe calls status on every system command and the GUI on every refresh, and status takes no lock. It reads the cached file and gains `other_healthy: bool | null` (`null` when there is no result for this boot, or a write has started since), `other_problems: [string]`, `other_notes: [string]`.

### 6. Partial copies classified, and the missing schemas (RAB-17)

- `copy_locked`: everything after `remove_entry(to)` (`ab.rs:205-238`) runs in one closure. Any error from it becomes `PartialUpdate` (exit 22) with the cause kept: "root B is half-written and has no boot entry, so it cannot be started; nothing on the booted root, its entry or the boot default changed; run `recab copy` again: <cause>". Errors before line 205 keep their class: nothing was changed but the device's read-only flag and a read-only mount.
- `update` step 2 passes these through unchanged. Its own `remove_entry` keeps `other_left`.
- New contract types in recab, each in `contract.rs` and generated into `tools/recab/docs/` by `cargo xtask gen`:
  - `UpdateLine`, a tagged enum: `step {n, of, text}`, `progress {source, …}` (passed through from recupdate or Recipe; open object, `source` added by recab), `done {restart_needed, version, serial, root, previous}`, `failed {error, class, code}`. `update.rs` serializes these types instead of `json!`.
  - `BootOther {schema_version, next_boot_once, notes}`.
  - `Kept` (section 2).
  - `Started` gains `held_back: bool`, `new_failures: [string]`, `entries_reconciled: bool`.
  - `Status` (schema 12, shared with 01) gains `booted_is_default`, `startup` (`starting | default | made_default | held_back | restarting | inconclusive | unknown`, from `/run/recab/started.json`), `new_failures`, `other_healthy`, `other_problems`, `other_notes`.

## Changes by component

| File / module | Change |
|---|---|
| `tools/recab/src/entry.rs` | `TRIAL_OPTION`; `Entry::new(…, trial)`; `Entry::with_trial`; `rd.emergency=` in `OWN_OPTIONS`. |
| `tools/recab/src/boot.rs` | `write_slot` takes `trial`; `copy_slot` and `install_boot_files` pass `true`; `reconcile_trial(default)` rewrites entries that differ. |
| `tools/recab/src/installation.rs` | A/B `recab init` writes A with `trial: false` and B with `trial: true` (`:242-253`). |
| `distro/builder/src/pipeline/live_tools.rs` | `recab` moves to `ToolLayer::Rootfs`, so it is in the base (section 0). |
| `tools/recstrap/src/bin/recsetup/plan.rs` | stop copying the live recab into the target (`:22`, `:657`). |
| `tools/recab/src/services/` | `recab-started` does nothing without `/usr/lib/recab/immutable` (systemd condition, OpenRC early exit). |
| `tools/recab/src/ab.rs` | `require_proven()` in `copy_locked`; `other_health()` with its per-boot cache in `/run/recab/other-health.json`; health check in `pick_other` with `unchecked`; `started` gets the baseline comparison, three-step default change, reconcile (no option on any entry when there is no bootable default), the once-per-boot health check and `/run/recab/started.json`; new `keep()` (baseline only after startup ends); post-removal errors classified; status fields. |
| `tools/recab/src/init_system.rs` | `listed()` returns an "unknown" marker instead of an empty list; `Health` keeps it. |
| `tools/recab/src/update.rs` | `require_proven()` before step 1 (no download when it would refuse); typed `UpdateLine`; Recipe child gets `RECAB_LOCK_FD`; step 5 health check. |
| `tools/recab/src/target.rs` | `lock()`: inherited descriptor (checked inode, `FD_CLOEXEC` set again, never `LOCK_UN`), passing to a child by `dup2` in `pre_exec`, `LOCK_NB` first, holder line, waiting text. |
| `tools/recab/src/main.rs` | `keep`; `boot-other --unchecked`; `other-written --begin --by` (on 01's command); typed boot-other JSON; status text lines for held back and health. |
| `tools/recab/src/contract.rs`, `tools/recab/docs/*.schema.json` | `update`, `boot-other`, `keep` schemas; `status` 12; `started` fields. |
| `tools/recinit/templates/init_installed.template` | `fail()` text for the default root only (the mechanism is unchanged). |
| `tools/recipe/src/bin/recipe/system_route.rs` | `recab_lock()` before `change_lock` on A/B for writing commands, `apply-release` included; reports try both locks without waiting and skip `settle()` when either is busy or recab refuses; `recab other-written --begin` before, `recab other-written` after each write into the other root, both with `RECAB_LOCK_FD`; print recab's refusal unchanged. |
| `tools/gui/recab` (`status.cpp`, `window.cpp`) | read schema 12; reword the promise (`window.cpp:286`, `:312`); show "still starting" and "held back: these failed" with a **Keep this root** button (runs `recab keep` through the helper, after a question); show other-root problems and offer copy; boot-other button greys out with the reasons and offers "pick anyway". |
| `tools/recab/REQUIREMENTS.md`, `README.md` | REQ-6 rewritten (trial option, new failures hold back, `keep`); remove the "waits at its emergency shell" sentence; new REQ for the shared lock and the write rule; commands table (`keep`, `--unchecked`). |
| `testing/install-tests/src/scenarios/` | `other_root.rs` step 3 changed; new scenarios below. |

## Installed 1.0 systems

The fix reaches them with the ordinary update to the first release that carries it, **provided section 0 lands in that release**. No reinstall then.

- **What the 1.0 → 1.1 update runs.** The 1.0 `recab update`, the 1.0 `recipe --system apply-release` and the 1.0 `copy_locked`. None of the new code runs during that update. What it delivers into the new root: the 1.1 base (with recab 1.1, section 0, and Recipe 1.1) and the 1.1 kernel and initramfs from `boot.tar.zst`.
- **RAB-02 on the first hop is still unprotected.** The 1.0 recab writes the 1.1 root's entry without the trial option. If the 1.1 initramfs fails, it stops at a shell. The new `fail()` text (from the 1.1 initramfs, state-independent) says to switch off and on. The release notes say the same: "If the first start of 1.1 stops at an emergency shell, switch the computer off and on: 1.0 starts again." From the first 1.1 boot that finishes, `recab started` (1.1) reconciles the entries, and every later update is protected.
- **RAB-06 on the first hop:** the 1.0 root never wrote `last-good.json`, so the first 1.1 trial has no baseline and is judged by today's rule. 1.1 writes the baseline at that start. The rule applies from the next update on.
- **RAB-05, RAB-07, RAB-08, RAB-17** are code in the booted root's recab and Recipe. They apply once 1.1 is booted. Both now come from the same base, so Recipe's `recab other-written --begin` and the descriptor passing never meet a 1.0 recab on a booted 1.1 root.
- **If section 0 does not land (D9 = no):** none of the recab parts (sections 1-3, 5, 6, recab's half of 4) ever reach a 1.0 install through updates; only Recipe's half of section 4 does, and it would call a recab without `other-written`. Then Recipe must not ship its half either, and the release notes must say that 1.0 A/B systems need a reinstall from the 1.1 medium to get rollback fixes.
- **GUI:** the 1.1 GUI reads schema 12 and ships with the 1.1 desktop apps. With section 0 it meets recab 1.1 in the same root. Finding RAB-19 (GUI schema tolerance) covers a GUI that meets an older recab.
- **AcornOS 1.0** follows the same path through its own `recab update`.

## Verification

No unit tests (the repository bans them outside ginux). CI runs only its quick checks: compile, and `cargo xtask gen` leaves no diff in `tools/recab/docs/` (the new schemas). The proof is local VM scenarios (libvirt session domains, both OSes), each with a fail-before step: run on today's code, the step's assertion fails.

- **`other-root` (changed):** step 3 uses `boot-other --unchecked` (the plain call must now refuse with "its init does not resolve"). It then waits for the machine to reboot **by itself** and asserts that B starts, with no power cut. Fail-before: today the machine waits at the shell and the step times out. This proves RAB-02 and RAB-07 in one run.
- **`ab-bad-boot-files` (new):** replace the other root's initramfs on the ESP with one built for another kernel release; `boot-other`; assert the self-reboot into the default. After `recab started` and a role swap, assert that the default entry has no `rd.emergency=reboot` and the other entry has it. Then point `LoaderEntryDefault` and `loader.conf` at a missing entry, run `recab started`, and assert neither A/B entry carries the option.
- **Fresh install check (in the existing install scenarios):** after `recab init`, entry A has no option and entry B has it; `/usr/bin/recab` comes from the base (its receipt owner is the base, not recsetup).
- **`ab-held-back` (new):** in the other root, add a unit (systemd) or a service in the default runlevel (OpenRC) that always fails; `boot-other`; reboot. Assert `status.startup == held_back`, `new_failures` names it and `boot_default` is unchanged. `recab copy`, `recab update` and `recipe --system install <small recipe>` refuse with exit 21; `recipe --system installed` still prints its report with the "not the boot default yet" note. Reboot: A starts. Repeat the trial and run `recab keep` before startup ends: B becomes the default, `last-good.json` is written only after startup ends, and `recab copy` works.
- **Clean listing on stock images (inside every A/B scenario):** after each trial of an unchanged image, assert `new_failures` is empty and the failed list was readable. This catches an OpenRC or systemd image whose listing would hold every update back.
- **`ab-unhealthy-other` (new):** (a) corrupt the other root's superblock from the booted root; reboot; assert `other_mount: null`, `other_healthy: false` after `started`, boot-other refuses, `--unchecked` picks. Assert `recab status` ran no `e2fsck` (it returns at once with the cached value). (b) kill `recipe --system install` after `--begin` (or call `recab other-written --begin` alone); assert boot-other refuses naming the command; rerun the install; boot-other works.
- **`ab-lock` (new, short):** start `recipe --system install <slow recipe>` in the background, start `recab copy`; assert copy prints the waiting line naming Recipe and starts only after Recipe ends; `recab compare` then finds the other root equal to the booted root plus the package. Then run `recab update` with a recipe whose build starts a background process that outlives it; assert that after update ends, `recab copy` takes the lock at once (no leaked descriptor).
- **Update scenario (owned by the release topic):** one more step. Fill the other root's filesystem so step 2 fails mid-apply; assert exit 22, `class: partial_update` in the `failed` line, no entry for the other root, and that the `done`/`failed` lines validate against `update.schema.json`. One run starts from a 1.0 install, to prove section 0: after the update, the new root's `/usr/bin/recab` is the 1.1 binary.

## Owner decisions

- **D1. Trial option on non-default entries, or systemd-boot boot counting?** Recommended: the option. It reuses the existing initramfs hook, keeps fixed entry names, and works the same on OpenRC.
- **D2. What happens on a new failure: hold the default back and stay running, or reboot into the default at once?** Recommended: hold back and stay running. The next start rolls back by itself, and no logged-in session is killed. The cost: a headless machine whose new failure is its network stays unreachable until someone restarts it.
- **D3. One override, `recab keep`, instead of `--force` on copy, update and Recipe.** Recommended: yes, with that name. It is the one decision a person is actually making: "this root is good enough".
- **D4. boot-other's override name `--unchecked`, and hand changes are a note, not a refusal.** Recommended: yes to both.
- **D5. Recipe system changes obey the same rule as copy (no writes into the fallback root while the booted root is unproven).** Recommended: yes. Recipe writes the same root copy would.
- **D6. Kernel hangs without a panic, before the initramfs: defer a hardware watchdog.** Recommended: defer. Document it in REQ-6 as the one case that needs a power cycle.
- **D7. One status schema bump (12) shared with 01-per-machine-state.** Recommended: yes. Build the two topics' status fields together, or the later one takes 13 in the same release.
- **D8. Fold RAB-11 in?** With RAB-05 in place, a loop needs a missing default entry. A one-line change makes `started` restart only when `default_slot() == Some(other)` and the other root is bootable. Recommended: fold it in; it is the same function, and it uses the same condition as section 1's trial-option rule, so restart and option can never disagree.
- **D9. recab ships in `base.tar.zst` for both OSes and both install modes from 1.1 (section 0).** Recommended: yes. Without it no recab fix reaches a 1.0 install through updates; this is the same question the README's cross-cutting point asks for topics 01, 12, 17, 23 and 24, so decide it once. On mutable installs the binary is present but `recab-started` does nothing and the other commands refuse, as they do today. The alternative is a reinstall note for every 1.0 A/B user.
- **D10. An unreadable failed-services list holds the default back (with `recab keep` as the override), instead of counting as healthy.** Recommended: yes, since an unreadable list proves nothing. The cost: on AcornOS any stderr from `rc-status --crashed` holds a trial back; the clean-listing check in every A/B scenario guards the stock images.

## Dependencies and rough size

- **Needs:** `01-per-machine-state` §7 for `/var/lib/recab/other.json` and `recab other-written`. If this topic lands first, it creates the file with only `writing`, and 01 adds its fields. Both must agree on the status schema 12 fields (D7).
- **Shares with:** the release and update-path topics (the update scenario; RAB-09 refusal at the same point in `update()` as `require_proven()`); GUI schema tolerance (RAB-19); the cross-cutting "recab in base" decision (D9) with 01, 12, 17, 23 and 24. This topic does not start RAB-15: it adds no host tests.
- **Unblocks:** the honest rollback promise in the GUI and on the website; unattended and remote use of A/B; the "survives a week" stage of `docs/release-readiness.md`.
- **Size: L.** recab: entries, started, keep, health, lock, errors, schemas. Recipe: lock and marks. GUI: texts, Keep button, health display. REQUIREMENTS. Builder and recsetup: recab into the base. One changed and four new VM scenarios on two OSes, plus steps in the install and update scenarios.

## Review response

One review, nine points.

- Recipe's report path (`installed`, `state`) runs `settle()` and can reverse the lock order or be refused: **accepted.** Section 4 now has two paths. Writing commands, `apply-release` included, take `recab.lock` then `change.lock`, waiting. Reports try both without waiting, in the same order, and skip `settle()` with a note when either is busy or recab refuses (`system_route.rs:981-1025`, `:201-240`).
- The new `fail()` text says "This is the boot default" on the 1.0 → 1.1 trial, which is false: **accepted.** The text no longer depends on state (section 1).
- The Verification section planned host unit tests: **accepted.** They are gone, and so is the claim that this starts RAB-15. Each check is now a VM scenario step with a fail-before assertion; CI keeps only compile and the `cargo xtask gen` no-diff check.
- Reconcile has no rule when `default_slot()` is `None`, risking the option on both entries and a reboot loop: **accepted.** An entry carries the option only while the other slot is the bootable default; with no bootable default both stay plain (section 1, D8). A scenario step checks it.
- The passed lock descriptor can leak to every process Recipe spawns: **accepted.** The holder passes it only by `dup2` in the child's `pre_exec`; the receiver sets `FD_CLOEXEC` again at once, passes it only to its own `recab` calls and never unlocks it (section 4). `ab-lock` checks that no descendant keeps the lock.
- `recab status` would run `e2fsck` on every call, without the lock, and calls a timeout "errors": **accepted.** Only `boot-other`, update step 5 and `started` run the checks, under the lock, and cache them per boot; status reads the cache. A timeout has its own text (section 5).
- The A/B entries are written by `installation.rs:242-253`, which writes both, not `init.rs`: **accepted.** A is written plain and B with the option at install time; the table names `installation.rs`.
- The "unreadable list is a new failure" gate and new hardware-dependent services may hold back every AcornOS trial: **accepted.** The risk is stated in section 3 with user-facing text pointing at `recab keep`, every A/B scenario checks that stock images list cleanly, and the gate itself is now **D10**.
- `recab keep` during startup writes a baseline with an unknown failure list: **accepted.** keep writes the baseline only after startup ends; otherwise `started` writes it then (section 2).
- Brief fact, recab ships outside `base.tar.zst`: **accepted.** The constraint is stated with evidence (`live_tools.rs:35-47`, `plan.rs:22`, `:657`), section 0 moves recab into the base, and "Installed 1.0 systems" says what happens without it (**D9**).
- Brief fact, no unit tests: **accepted** (see the Verification point above).
