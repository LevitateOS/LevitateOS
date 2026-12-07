# recab contract docs and stand-in overrides in the root binary

Findings covered: RAB-12 (low), RAB-16 (low)

## Problem

### RAB-12: the contract leaves out `recab update`, and the README's status is wrong

- `tools/recab/REQUIREMENTS.md:9-10` says "This document is the whole contract. Nothing outside it is part of recab." Its command table (`:58-70`) lists `status`, `copy`, `boot-other`, `started`, `compare`, `health`, `init`, `verify-installation` and `install-unit`. `update` is not there, and no REQ describes it. The header still says version 1.0.0, last updated 2026-11-15 (`:3-5`).
- `recab update` was added the same evening (`3ddf336`, 2026-11-15 20:00) and is in the CLI (`src/main.rs:22`, `:44-49`, `:217-220`) and the code (`src/update.rs`, 405 lines). Its only description is the README "Updates" section (`README.md:39-66`), the module comment (`update.rs:1-24`) and one paragraph of `docs/release-engineering.md:257-273`.
- More is missing from the "whole contract":
  - the global `--machine-events` flag (`main.rs:29-31`, `lib.rs:101-112`, `docs/event.schema.json`);
  - `compare --roots RUNNING OTHER` (`main.rs:68-73`);
  - REQ §2's JSON sentence (`REQUIREMENTS.md:72-74`) says every command prints "its result as JSON and a failure as one JSON error on stderr". `update --json` prints a stream of JSON lines on stdout instead, with its own `failed` line (`update.rs:62-106`);
  - §3 says "recab's only file is `/var/lib/recab/installation.json`" (`:90-91`). `update` also writes `/run/recab/boot-files/` (`update.rs:45`, `:281-292`) and reads `/var/cache/recupdate/<serial>/` (`:43`, `:202-209`).
- `README.md:65-66` says: "Not done: `recab update` has never been run, against stand-ins or a real release." That was true when it was written, but it is stale now. `docs/release-readiness.md:22` records that the LevitateOS 1.0 to 1.1 update passed by hand on 2026-11-17/18 through a local signed channel, with `recab update` on A/B. Topic 03 found that this was a manual run (`03-security-update-process.md:25`). No scenario repeats it. The two `.artifacts/verify-levitate-release-1.1*.log` files are build logs and hold no `recab update` output. It never ran on AcornOS (OS-13). So the true status is "ran once by hand on LevitateOS; not repeatable; never on AcornOS". It is neither "never run" nor "tested".
- **Correction to the audit:** the finding is right, but the gap is wider than `update`. Two more items are missing (`--machine-events`, `compare --roots`), and two sentences are false for `update` (the JSON sentence and "only file").

### RAB-16: the root binary takes the programs it runs from the environment

- `update.rs:109-114`: `program(variable, name)` returns `$variable` when it is set and not empty, else the bare name. It is used for step 1, `program("RECAB_RECUPDATE_BIN", "recupdate")` (`:184`), and for step 3, `program("RECAB_RECIPE_BIN", "recipe")` (`:376`). `update` runs only as root (`:353`). The module comment calls these "stand-ins" (`:22-24`), and the README documents them (`README.md:61-63`).
- `update.rs:202-204` also reads `RECUPDATE_CACHE_DIR`, to find the folder recupdate wrote into. recupdate honours the same variable (`tools/recupdate/src/fetch.rs:14`).
- These are the only environment reads in recab (`grep -rn 'env::var\|var_os' src/` finds `update.rs:111` and `:202`). Every other program recab runs is a bare name looked up on `PATH`: `blkid`, `mount`, `umount`, `mkfs.ext4` (`other.rs:23-133`), `cp`, `mount` (`installation.rs:120`, `:210`), `systemctl`, `rc-status`, `reboot` (`init_system.rs:21-22`, `:453-457`).
- Nothing uses the two overrides. No file in `testing/`, `xtask/`, `distro/` or `gui/` sets `RECAB_RECUPDATE_BIN` or `RECAB_RECIPE_BIN`. The GUI tests replace the whole `recab` with a stand-in (topic 22). The one real run used the real programs.
- What this risks in practice: this is not a privilege escalation. Only whoever already sets root's environment can set these variables. sudo resets the environment by default, and pkexec clears it. The real risk is a stale export, the same class of mistake as the stale `GINUX_ROOT` that silently changed builds. A shell exported `RECAB_RECIPE_BIN=~/stand-in` during development. Later `sudo -E recab update`, or a root shell with that export, runs the stand-in as root on a real system. Step 2 has then already overwritten the other root, and recab reports success or a confusing failure. Nothing in the output says a different program ran.
- A related defect, found while reading. `recipe` is first looked for at step 3 (`update.rs:376-380`), after step 2 has overwritten the other root (`:368-373`). When `recipe` is missing or not executable, the update fails after the other root was wiped, not before. REQ-5 asks that everything be read and checked before anything is written.

## Constraints and prior decisions

- recab: "Add nothing on top of that contract" (`tools/recab/CLAUDE.md`). Nothing old stays. The fix removes the overrides and does not deprecate them.
- No backwards-compatibility layers. LevitateOS 1.0 and AcornOS 1.0 are installed, and their 1.0 `recab` runs the first update, so that binary keeps the overrides until the update lands.
- Text gives facts and the way forward.
- **recab is not in the base.** recsetup copies the live medium's `/usr/bin/recab` into an A/B target at install time (`tools/recstrap/src/bin/recsetup/plan.rs:22`, `:626-638`). The builder puts recab on the live overlay only (`distro/builder/src/pipeline/live_tools.rs:35-47`, `ToolLayer::Overlay`). So `base.tar.zst` has no `usr/bin/recab`, and `recipe apply-release` leaves the installed one alone. Every root keeps the 1.0 recab after any number of updates. See "Installed 1.0 systems".
- CI runs quick checks only. Scenarios run locally.
- Other designs depend on the environment passing through recab to its children:
  - Topic 02 documents `sudo env RECUPDATE_CHANNEL_URL=… recab update` as the way an old 1.0 machine reaches 1.1 (`02-release-key-and-channel-trust.md:331-332`).
  - Topic 03's `update` scenario drives recupdate through a local signed channel.

  So recab must keep passing its environment to `recupdate` and `recipe` unchanged. RAB-16 is about recab's own overrides, not about recupdate's.
- Several topics add text to `tools/recab/REQUIREMENTS.md`:
  - 01: REQ-7 settings, `--reinstall`, `--fresh`
  - 12: firmware entry, loader refresh
  - 13: encrypted roots
  - 14: rollback, `update.schema.json`, RAB-05 and RAB-09 refusals
  - 17: space check, trim
  - 22: stop contract, schema rule

  This topic writes the base text for `update` that they amend.

## Options considered

1. **Keep the overrides, but build them only under a cargo feature `stand-ins`.** This was the audit's fix. recab already has a `contracts` feature (`lib.rs:103`), and the image builder builds with default features (`distro/builder/src/recipe/tools.rs:21`, `:181`). Rejected: it makes a second recab binary that nothing builds or tests, for a hook nothing uses. `PATH` already does the same job for every other program recab runs.
2. **Keep the overrides, honour them only when the euid is not 0, or warn when they are set.** Rejected. `update` refuses to run as non-root, so the first idea makes the overrides dead code. A warning keeps the hook and adds text, and recab is meant to stay small.
3. **Run `recupdate` and `recipe` by fixed absolute paths (`/usr/bin/…`).** This removes even `PATH` from the question. Rejected for now because:
   - host tests (RAB-15) and topic 03's bridge procedure need to put other copies of these programs first;
   - it would differ from how recab runs every other program.

   Listed as **D3**.
4. **Clear the environment for the children.** Rejected. It breaks topic 02's recovery command and topic 03's scenario.
5. **Recommended: remove both overrides.** recab finds `recupdate` and `recipe` on `PATH` like every other program it runs. It resolves both before it starts any program and names the resolved paths in its output. After this, recab reads two variables: `PATH`, to find the programs it runs, and `RECUPDATE_CACHE_DIR`, to find what recupdate fetched. Neither can swap a program.
6. **Also drop the `RECUPDATE_CACHE_DIR` read and take the folder from recupdate's `done` line.** Rejected after review. recab passes its environment to recupdate unchanged, so both read the same value and always agree on the folder (`update.rs:202-208`, `recupdate/src/fetch.rs:13-15`). A stale export moves the cache, not a program. Removing it would change two tools and add a mixed-version refusal for no safety gain.

For RAB-12, the alternatives were "point REQUIREMENTS at release-engineering.md §10 for update" and "move update out of recab". Both were rejected. The first leaves the "whole contract" claim false. The second contradicts the approved release-engineering design (`docs/release-engineering.md:257`).

## Design

### 1. recab runs no program named by its own variables (RAB-16)

- Remove `program()` (`update.rs:109-114`). Remove `RECAB_RECUPDATE_BIN` and `RECAB_RECIPE_BIN` everywhere: code, module comment, README. A variable that is still set is ignored, with no warning.
- **Resolve first.** In `update()`, right after `require_root`, the lock and the firmware check (`update.rs:353-362`), recab looks up `recupdate` and `recipe` on `PATH` and keeps the absolute paths. This is the first thing after those three. Any pre-step that topic 01 (`recupdate check`, nothing-newer stop) or topic 14 adds comes after it, so no child process starts before both are found.
  - The lookup is `find_on_path(name)`, a copy of recupdate's `util::which` (`tools/recupdate/src/util.rs:73-84`): walk the `PATH` entries and take the first regular file with an execute bit. recab and recupdate (D4) then resolve programs the same way. It is the one place in recab that reads `PATH`.
  - The children are started by those absolute paths.
  - When one is missing, recab calls `refuse()` (class `state_or_detection`, exit 21, `tools/recab/src/error.rs:52-53`, `:84-86`) before any program is started. The message: "recab update needs 'recipe' on PATH (searched: /usr/sbin:/usr/bin:…). It is part of the base system; nothing was changed. Run it from a root shell whose PATH includes /usr/bin."
  - Today the same missing program fails after step 2 has overwritten the other root (`update.rs:368-380`).
- **Name what runs.**
  - Text mode: step 1's line and step 3's line say which program runs, e.g. `Step 3 of 5: Applying the release to the other root (/usr/bin/recipe)`.
  - JSON mode: the `step` objects keep their shape, but their `text` carries the same suffix. No field is added, so the topic 14 schema needs no change.
  - A stale `PATH` with a stand-in first is then visible in every run.
- **Release folder stays as it is.** recab keeps reading `RECUPDATE_CACHE_DIR` (`update.rs:202-204`) to find the folder recupdate wrote. It is the same variable recupdate reads (`recupdate/src/fetch.rs:13-15`), and recab passes it through, so the two always agree. It names data, not a program. The module comment says so in one line.
- **Children keep the environment.** recab passes its environment to `recupdate` and `recipe` unchanged, so recupdate's own overrides keep working (topics 02 and 03). REQUIREMENTS says this in one sentence.
- **Tests that want stand-ins** put a folder first on `PATH`:

  ```
  sudo env PATH=/tmp/stand-ins:/usr/sbin:/usr/bin recab update
  ```

  `sudo env PATH=… cmd` works even under sudo's `secure_path`, because `env` sets `PATH` before it runs `cmd`. Topic 03's bridge procedure, which runs a newer `recab` and `recupdate` taken from `base.tar.zst` (recab is only there after D5), uses the same form with the unpacked `usr/bin` first. This design adds that line to its text (see Dependencies).

### 2. The contract describes what recab does (RAB-12)

`tools/recab/REQUIREMENTS.md` changes as follows. Each change replaces the old text; nothing is kept beside it.

- **Header:** version 1.1.0, today's date.
- **New requirement**, numbered at landing (REQ-7 if it lands before topic 01, whose REQ-7 then becomes REQ-8): "An update is a copy plus a release, started once."
  - `recab update` runs as root, on A/B only. It installs the newest release into the other root and picks the other root for the next boot only. Mutable installs use `recupdate apply`.
  - Nothing in it touches the booted root, its boot entry or the boot default. REQ-6 decides what happens after the reboot.
  - Before any program is started, it checks that the firmware's boot variables are writable and finds `recupdate` and `recipe` on `PATH`.
  - Before the other root or the ESP is written, it checks:
    - recupdate fetched and verified the release (signature and manifest);
    - recab checked `boot.tar.zst` against the manifest's SHA-256, and it holds exactly `vmlinuz` and `initramfs.img`.

    These checks write only the release cache (`/var/cache/recupdate/<serial>/`) and `/run/recab/boot-files/`. A failure here leaves the other root, its entry and the boot default as they were.
  - Steps:
    1. fetch;
    2. REQ-5's copy, then the other root's entry is removed again;
    3. `recipe --system apply-release <folder>`;
    4. the other root's kernel, initramfs and entry, with the booted entry's kernel options;
    5. the one-time pick.
  - From step 2 until step 4 the other root has no boot entry, so it cannot be started. A failure there ends with class `partial_update` (exit 22). Running `recab update` or `recab copy` again overwrites it.
  - The whole run holds the recab lock.
  - recab reads two environment variables: `PATH`, to find `recupdate` and `recipe`, and `RECUPDATE_CACHE_DIR`, the folder recupdate fetches into. It runs both programs by the paths it found and passes them its environment unchanged. No variable names a program for recab.
- **§2 command table:**
  - add `recab update [--json]` (pointing at the new REQ);
  - add `compare [--roots RUNNING OTHER]`;
  - add the global `--machine-events` flag: start, finish and failure lines on stderr, `docs/event.schema.json`.
- **§2 JSON sentence:** "With `--json` every command prints its result as one JSON object, except `update`, which prints the JSON lines of `docs/release-engineering.md` §10 on stdout, ending in `done` or `failed`. A failure is also one JSON error on stderr." Once topic 14 lands, it names `docs/update.schema.json` instead of §10.
- **§3 Layout:** "recab's only file is `/var/lib/recab/installation.json`." Then a new sentence: "`update` also uses `/run/recab/boot-files/` (the unpacked kernel and initramfs, removed when the run ends) and reads the release folder recupdate fetched into (`/var/cache/recupdate/<serial>/`, or under `$RECUPDATE_CACHE_DIR`)."

`tools/recab/README.md`:

- "Updates" (`:39-66`) becomes usage only and points at the REQ for the rules.
- The override sentence (`:61-63`) is removed.
- The status line (`:65-66`) becomes the true status: "Run once by hand on LevitateOS (1.0 to 1.1, local signed channel, 2026-11-17); no scenario repeats it yet; never run on AcornOS. Topic 03's `update` scenario makes it repeatable." When that scenario passes on both OSes, the line is removed. A passing scenario is the status, not a sentence.
- The "What is where" table gains `/run/recab/boot-files/`.

**Keep it from drifting again:**

- One line in `tools/recab/CLAUDE.md` under "Add nothing on top of that contract": "A new command, flag, file, or program recab runs changes REQUIREMENTS.md in the same commit." (**D2**)
- A quick check in `cargo xtask check` (**D1**), done as text checks that need no build:
  - every subcommand and global flag that `src/main.rs` declares appears in REQUIREMENTS §2. The check reads the `enum Command` variant names and `#[arg(long…)]` fields of `Cli`, turned into kebab-case.
  - `tools/recab/src` has no `std::env::var`, `var_os` or `vars` call except the two allowlisted ones: `var_os("PATH")` in `find_on_path` and `var_os("RECUPDATE_CACHE_DIR")` in `fetch`. The allowlist names file, function and variable.
  - On failure it names the missing command or the file and line, and says: "Add it to tools/recab/REQUIREMENTS.md §2, or to the allowlist in xtask/src/tasks/check.rs with the reason."
  - It is a doc-only CI gate. The allowlist is its override. It is checked once by hand when it lands (add a variant, see it fail, remove it); no fixture or test file is kept.

## Changes by component

| File | Change |
|---|---|
| `tools/recab/src/update.rs` | Remove `program()` and the module comment lines `:22-24`. New `find_on_path(name) -> Option<PathBuf>` (copy of recupdate's `util::which`), called for both programs right after the lock and firmware check, with the `refuse()` above. `fetch()` and step 3 take the resolved paths. `RECUPDATE_CACHE_DIR` read stays; the module comment says why. Step 1 and step 3 text gets the program path. |
| `tools/recupdate/src/apply.rs` | D4: remove `RECUPDATE_RECIPE_BIN` (`:290`); resolve `recipe` with `util::which` before anything is written. |
| `docs/release-engineering.md` §10 | `recab update` and `recupdate apply` take no program overrides. |
| `distro/builder/src/pipeline/live_tools.rs` | D5: `recab` moves from `ToolLayer::Overlay` to `ToolLayer::Rootfs` (`:47`), so it is in the base and in `base.tar.zst`. Doc comment `:35-40` updated. |
| `tools/recstrap/src/bin/recsetup/plan.rs` | D5: remove the step "Put the live medium's recab into the A/B system" (`:626-638`) and `LIVE_RECAB` (`:22`). The target already has recab from the base. `recab install-unit` and the ab-only tree stay. |
| `tools/recab/REQUIREMENTS.md` | As in Design §2. |
| `tools/recab/README.md` | As in Design §2. |
| `tools/recab/CLAUDE.md` | One rule line (**D2**). |
| `xtask/src/tasks/check.rs` | The recab contract check (**D1**). |
| `docs/production-readiness-designs/03-security-update-process.md` (at implementation, not now) | The bridge procedure uses `sudo env PATH=<unpacked>/usr/bin:/usr/sbin:/usr/bin recab update`. |

No change to the GUI. `testing/` gains two steps in the existing `other-root` scenario (see Verification). Nothing sets the removed variables.

## Installed 1.0 systems

- **The docs** (REQUIREMENTS, README, release-engineering) live in the source repository and are fixed for readers when they are pushed. Installed systems do not carry them.
- **The binary does not reach them today.** recab is copied from the live medium at install time and is not in `base.tar.zst` (Constraints). Step 3, `recipe --system apply-release`, writes only what the base carries. A file no package owns and the base does not carry is left alone. So after `recab update` the new root still holds the 1.0 recab, with the overrides. The earlier text of this note said the update delivers it. That was wrong.
- **How it will get there (D5).** recab joins the base: the builder builds it into the system tree, as it already does for `recupdate` and `recipe` (`live_tools.rs:47`, Overlay to Rootfs). Then:
  - The first release that carries it reaches 1.0 A/B systems by the normal `recab update`. The 1.0 Recipe already handles this case. When the base starts carrying a path that no package owns, outside `etc/`, the release's file replaces it (`tools/recipe/src/system.rs:809-820`; the comment names "the installer's recab"). That rule landed in `7723639` on 2026-11-15, before 1.0 was published.
  - The first update still runs the 1.0 recab, so the overrides still apply to that one run. From the reboot into the new root on, `/usr/bin/recab` is the new one and owned by the base, and later updates replace it like any base file.
  - Mutable installs also get `/usr/bin/recab`. There every A/B command refuses: "'/var/lib/recab/installation.json' is missing: this is not an A/B installation" (`tools/recab/src/installation.rs:52-57`). The recab app stays A/B-only (recsetup's ab-only tree).
  - This is the cross-cutting decision in `README.md` ("recab is not in the base"). It decides delivery for 12, 14, 17, 01 and 23 as well, and is to be decided once.
- **Without D5**, nothing delivers a new recab to an installed A/B system. The only route is a reinstall from a new ISO, keeping `/home`. The release notes of the release that changes recab must say so. This topic's runtime change would then reach new installs only.
- **Until the new recab runs**, 1.0 systems keep the overrides. Mitigation users can see:
  - sudo resets the environment and pkexec clears it, so only `sudo -E` or a root shell with the export passes them;
  - the release notes say: "If you exported `RECAB_RECIPE_BIN` or `RECAB_RECUPDATE_BIN`, unset them before `recab update`." The audience is only people who did that by hand, so the line is short.
- **Topic 03's bridge procedure** takes a newer `recab` from the fetched `base.tar.zst`. That only works once D5 has landed; before that, the archive holds no recab. With D5 it uses the form `sudo env PATH=<unpacked>/usr/bin:/usr/sbin:/usr/bin recab update`.
- **No reinstall** is needed for either finding once D5 lands.

## Verification

No unit tests. Quick checks in CI, and steps in an existing local scenario.

- **Quick checks (CI, `cargo xtask check`):**
  - the new recab contract check (D1);
  - recab and recupdate `check` and `clippy`, as today.
- **`other-root` scenario, two added steps** (`testing/install-tests/src/scenarios/other_root.rs`, A/B install of the new build, so the guest runs the new recab; no channel is needed because both steps stop before any program runs):
  - `update-missing-program`: after the first boot of root A, the guest's root shell makes a folder that holds only a link to `/usr/bin/recupdate` and runs `env RECAB_RECIPE_BIN=/bin/true RECUPDATE_CHANNEL_URL=http://127.0.0.1:9/ PATH=<that folder> /usr/bin/recab update`. The channel URL points nowhere, so no code version can download anything. It must exit 21 with the "needs 'recipe' on PATH" text and print no step line. `recab --json status` and the other root's entry must be the same as before the run. The `RECAB_RECIPE_BIN` value also shows the variable is ignored: the old code would have taken it and gone on.
  - Fail-before: today's recab starts recupdate first (it prints "Step 1 of 5") and fails at the fetch with recupdate's message, without ever looking for `recipe`. The "no step line" and message checks fail on the old binary and pass on the new one.
  - `update-names-programs` is not added. The resolved path in the step 1 and step 3 lines shows up in topic 03's `update` scenario once that scenario runs a recab that has it (after D5, the second update). No extra update is planned for it, because topic 01 stops an update when nothing is newer.
- **Doc review:** by hand, once: `recab --help` against REQUIREMENTS §2, and every sentence of REQUIREMENTS against the code it names. After that the CI check keeps §2 in line.

## Owner decisions

- **D1. Add the recab contract check to `cargo xtask check`?** It is a doc-only CI gate. It checks that every command and flag is in REQUIREMENTS, and that recab reads no environment variable beyond the two allowlisted ones. Its override is the allowlist. Weigh it against the rule against process-only blockers: D2 alone may be enough. Recommended: **yes**. It runs in seconds, and agents already broke the "whole contract" claim once without noticing.
- **D2. Add the one rule line to `tools/recab/CLAUDE.md`?** Recommended: **yes**. Agents wrote `update` without touching the contract, and the line is where they look.
- **D3. Run `recupdate` and `recipe` by fixed paths instead of `PATH`?** Recommended: **no**. `PATH` is how recab runs every other program, root's `PATH` is already trusted for `mount` and `mkfs.ext4`, and tests and the bridge procedure need to put other copies first. The resolved path printed in each run covers the stale-`PATH` case.
- **D4. Apply the same rule to recupdate's `RECUPDATE_RECIPE_BIN`** (`tools/recupdate/src/apply.rs:290`)? It is the same kind of hook in a root binary (`apply` runs as root), and the audit did not list it. Recommended: **yes, in the same change**: remove it and resolve `recipe` with `util::which` before anything is written. recupdate is in the base, so this reaches mutable 1.0 systems with the next release. recupdate's data overrides (`RECUPDATE_CHANNEL_URL`, `RECUPDATE_KEYS_DIR`, `RECUPDATE_CACHE_DIR`, …) stay. Topic 02 uses them as a production recovery path, and changing them belongs to topic 02.
- **D5. Put recab in the base of both OSes?** This is the cross-cutting "recab is not in the base" decision, decided once for all topics. Recommended: **yes**. Move recab to the rootfs tools and drop recsetup's copy step. The 1.0 Recipe already replaces the installer's unowned recab when a base carries one (`tools/recipe/src/system.rs:809-820`), so the first such release reaches 1.0 A/B systems with no manual step. The cost is a ~2 MB binary on mutable installs that refuses every command there. Without it, a new recab reaches installed A/B systems only by reinstall.

## Dependencies and size

- **Unblocks:** 01 (per-machine state), 12 (UEFI boot chain), 13 (disk encryption), 14 (A/B rollback) and 17 (disk sizing). Each of these amends the update REQ this topic writes. Landing this first gives them one place to change.
- **Needs:** nothing for the docs and the code change. For the new binary to reach installed A/B systems: D5.
- **Shares with:**
  - 03 (security update process): its bridge text uses `PATH` and needs D5 to find a recab in `base.tar.zst`; its `update` scenario shows the resolved paths once the new recab runs.
  - 01 (per-machine state): its `recupdate check` pre-step comes after program resolution.
  - 14 (A/B rollback): once `update.schema.json` exists, the JSON sentence names it instead of §10. The step `text` suffix adds no field.
  - 02 (release key and channel trust): recupdate's data overrides stay untouched (D4).
  - 22 (GUI privileged process control): its GUI-side overrides are not root binaries and are unaffected.
- **Size: S.** About 50 lines of Rust across recab, recupdate and xtask; a two-line builder and recsetup change for D5; three doc files; one step in the `other-root` scenario.

## Review response

- Major: "reads no environment variable" contradicts the PATH-walking helper and the D1 check. **Accepted.** The rule now says recab reads `PATH` (to find programs) and `RECUPDATE_CACHE_DIR` (data); `find_on_path` copies recupdate's `util::which` (`tools/recupdate/src/util.rs:73-84`); D1 allowlists both reads by file, function and variable.
- Major: `update-ignores-overrides` needs a second update that topic 01's nothing-newer stop prevents, and duplicates D1. **Accepted.** Dropped. The ignored-variable proof moved into `update-missing-program`, which refuses before any program runs, needs no channel and runs in the existing `other-root` scenario on a fresh install of the new build.
- Minor: there is no `refused` class; exit 21 is `state_or_detection`. **Accepted.** Now "`refuse()` (class `state_or_detection`, exit 21)", citing `error.rs:52-53`, `:84-86`.
- Minor: the fixture run of the checker is a unit test; D1 is a doc-only gate. **Accepted.** Fixture run removed; the check is tried once by hand when it lands. D1 now calls it a doc-only CI gate with the allowlist as override and says D2 alone may be enough.
- Minor: dropping `RECUPDATE_CACHE_DIR` and adding `folder` to recupdate's `done` line has no safety gain. **Accepted.** The read stays (`update.rs:202-204`); recupdate's `fetch.rs` is not changed; the mixed-version refusal is gone. Recorded as rejected option 6.
- Minor: ordering with topic 01's pre-step, and "before anything is written" is false (step 1 writes the cache and `/run/recab/boot-files`, `update.rs:281-293`). **Accepted.** Resolution is the first thing after lock and firmware check, ahead of any 01/14 pre-step. The REQ now says "before any program is started" and "before the other root or the ESP is written", and names the two places the checks do write.
- Brief fact: recab ships outside `base.tar.zst`. **Accepted.** The old "Installed 1.0 systems" claim was false (`live_tools.rs:35-47`, `recsetup/plan.rs:626-638`). Added D5 (recab into the base; the 1.0 Recipe's `system.rs:809-820` rule carries it to 1.0 A/B systems) and said plainly that without D5 only a reinstall delivers the new recab.
- Brief fact: no unit tests. **Accepted.** Verification is now CI quick checks plus one fail-before step in the `other-root` scenario.

