# EmberOS 1.2 serial 3 — mutable update path audit (auditor 03)

- **Scope:** `tools/recupdate` apply/fetch/fetch-parts/boot/after-update, Recipe
  `apply-release` on the running root, mutable install/update scenarios, the
  installed-system recipe, gate cells, and the public update/limit docs.
  Atomicity, resume, rollback/recovery, power loss, read-only/immutable
  assumptions, absence of recab, boot options/defaults, service restarts,
  part fetch/verification, disk space, cache cleanup, old bases.
- **Date:** 2026-12-21
- **Checkout:** `/home/vince/Projects/lev-wt/final` @ `4daac15f`; release built
  from `c0f734b9` (recupdate submodule pin `49026272` identical in both).
- **Gate evidence used:** release report
  `20261221T092554Z-c0f734b9508b` (passed), published report
  `20261221T123018Z-6a57d389524d` (passed); manifest
  `.artifacts/releases-cache/emberos-3/release.json` (base 544,824,796 B,
  boot 37,947,179 B, recipes 56,236 B, one server part 35,559,941 B).

The happy path it does test is real: `mutable-update` and `update` (ember,
both modes, from serials 1 and 2) pass in the release gate. Everything below
is about what happens when the update is interrupted, fails to boot, runs out
of space, or is applied to a disk/layout the scenarios never exercise.

---

## EMBER-UPD-1 — New kernel becomes the permanent default with no trial boot, no boot-success check, and no way back into the boot step

- **Severity:** High · **Confidence:** confirmed-by-code (boot-failure
  consequence needs-runtime/hardware)
- **Evidence:**
  - `tools/recupdate/src/boot.rs:461-484` `make_default` writes `loader.conf`
    then sets firmware `LoaderEntryDefault` to the new entry *before* the new
    kernel has ever booted. Contrast A/B: `tools/recab/src/boot.rs:7,361,378-431`
    uses a `LoaderEntryOneShot` trial, a trial kernel option, and only makes a
    root the default after it starts (`ab-held-back` gate scenario).
  - The entry written at `boot.rs:432-437` has no `boot-counter`/`boot-success`
    lines, and `recupdate`/`recboot` contain no boot-counting logic at all
    (grep: no `boot-counter`/`BootCounter` in `tools/recupdate`, `tools/recab`,
    `tools/recboot`). The copied options keep the installer's `panic=10`, so a
    panicking new kernel loops back to the same broken default.
  - `tools/recupdate/src/apply.rs:421-444`: on success the intent record is
    removed and `done` is reported *before any reboot verifies the new
    kernel*. Nothing records "boot of this serial still unproven."
  - `apply.rs:341-352`: a later `recupdate apply` decides "up to date" purely
    by comparing channel serial to the installed serial (release record).
    If the new kernel fails and the operator manually picks the previous
    entry, `apply`/`check` will thereafter report up-to-date forever; the
    boot step is never re-offered and the default is never re-checked.
  - Same root cause in the resume path: `boot.rs:376-382` returns success
    immediately when the booted entry already names the new serial's
    directory, without ensuring that entry is the default. Manually booting
    the new entry from the menu mid-resume therefore clears the intent while
    `LoaderEntryDefault` still points at the old entry.
  - No scenario ever boots the previous entry: `mutable_update.rs:264-277`
    and `update.rs:769-782` only assert the old entry is *listed* on the ESP.
    Grep for fallback/previous-entry booting in `testing/install-tests/src/scenarios/`: none.
- **Impact:** A kernel/initramfs that fails on real hardware (the gate is
  VM-only, a disclosed limit) leaves the machine reboot-looping into a broken
  default; rescue requires interrupting systemd-boot by hand. If rescued via
  the previous entry, the system silently stays on the old kernel under a
  release record that claims the new serial, with `check` reporting nothing
  to do. "Previous kernel stays as second entry" is present on disk but is
  not a tested or automatic fallback — and it boots the *new* userland, so it
  is not a rollback of a bad base either (`docs/release-engineering.md:218-220`
  discloses "no second root to fall back to"; the no-trial/default-switch
  mechanics above are not disclosed anywhere in `limits.json`).
- **Fix:** Trial-boot the new entry (`LoaderEntryOneShot` + boot counting or a
  one-shot success marker confirmed by `recupdate after-update` on first
  successful boot, mirroring recab's trial rule); only then promote it to
  `LoaderEntryDefault`. Make `check`/`apply` compare the booted entry and
  the firmware default against the installed serial and re-offer the boot
  step when they diverge. Add a gate scenario that boots the previous entry
  after a mutable update and one with a deliberately unbootable new kernel.

## EMBER-UPD-2 — Power loss during the actual mutable apply is untested, and recovery depends on the half-updated system still booting and on an operator noticing

- **Severity:** High · **Confidence:** confirmed-by-code (gap);
  bootability of a mid-commit root needs-runtime
- **Evidence:**
  - Gate mutable cells are happy-path only: `testing/gate.toml:84-86`
    (`mutable-update`, `update` mutable/ember, `interrupted-change`).
    `mutable_update.rs` runs one clean apply and one no-op apply;
    `update.rs` never kills an apply.
  - `interrupted-change` (gate-passed) cuts power during
    `recipe --system install jq` only — its own header,
    `testing/install-tests/src/scenarios/interrupted_change.rs:1-11`. It never
    cuts an `apply-release` (base + groups + effects) or the boot step.
    The SIGKILL interruption scenarios cover only A/B (`other_root_guard.rs`
    kills `recab copy/update`).
  - The only mutable-apply resume test fabricates the intent record by hand
    (`update_bridge.rs:815-850` writes `applying.json` with `"step":"boot"`),
    and `update-bridge` is **not a gate cell at all** (no line in
    `testing/gate.toml`; cf. the excluded-scenario comment at
    `gate.toml:110-113`).
  - Nothing recovers the root at boot: `recupdate after-update` runs
    `recipe --system check-libraries`, which is explicitly read-only
    ("Reads only: no lock, no recab", `tools/recipe/src/bin/recipe/system_route.rs:2307-2311`;
    `tools/recupdate/src/after_update.rs:118-121`). Recipe's journal
    recovery (`recover_first`) runs only inside the next system-changing
    command (`tools/recipe/src/bin/recipe/release_route.rs:410`).
  - Discoverability on Ember: `interrupted` is reported only by
    `recupdate check --json` (`tools/recupdate/src/check.rs:114-121`) and the
    desktop notification (`tools/recupdate/dist/recupdate-notify.desktop:5`),
    but Ember is headless (`desktop = "none"`, `distro/variants/ember/distro.toml:38`).
    An SSH-only operator gets no login banner; the half-applied root simply
    keeps running.
- **Impact:** Power loss mid-commit (journal phase `committing`) leaves a
  mixed old/new root — each file whole, but systemd/glibc/configs from
  different releases — booting on the old kernel (the boot step has not run),
  with the journal pending indefinitely until someone runs a Recipe change.
  If the mixture cannot reach a login, the documented remedy is booting the
  ISO and running `recipe --system --root /mnt recover`
  (`tools/recipe/src/bin/recipe/cli.rs:463-466`) — a path tested for a single
  `jq` install, never for a base replacement. The README failure table
  (`tools/recupdate/README.md:204-216`, "run `recupdate apply` again") assumes
  the system still boots to run it.
- **Fix:** Gate scenario that SIGSTOPs and destroys the VM during
  `recupdate apply` step 3 (mid base commit, mid groups) and step 4,
  reboots, and asserts recovery entry points actually work; run the
  journal recovery (or at least refuse the boot-time library check and say
  so loudly) from `recupdate after-update`; surface `interrupted` at SSH
  login / in the login banner on headless systems; add `update-bridge` to
  the gate or fold its resume cases into `mutable-update`.

## EMBER-UPD-3 — No disk-space preflight for a multi-gigabyte in-place update; the fetched cache is retained after success and segments are never pruned

- **Severity:** Medium · **Confidence:** confirmed-by-code
- **Evidence:**
  - No free-space check exists in `tools/recupdate/src/{apply,fetch,boot}.rs`
    (grep `statvfs|free` — only `recboot::esp::free_bytes`, unused by
    recupdate). `apply`'s preflight (`apply.rs:230-231`, `boot.rs:211-254`)
    checks only ESP mount-rw, efivarfs writability, and the booted entry.
  - Peak usage is stacked: fetch downloads 582,828,211 B of archives into
    `/var/cache/recupdate/<serial>/` on the root filesystem (emberos-3
    manifest sizes above), then Recipe unpacks the *entire* base tree into
    staging inside the root (`release_route.rs:289-294`,
    `tools/recipe/src/release.rs:406-415` `.recipe-apply-release`), then the
    journal stages changed files beside their finals. The journal's own
    space check (`tools/recipe/src/system/journal.rs:807-816`, needs +
    5 % reserve) runs only inside `system::apply` — *after* the staging
    unpack — and does not count the staging peak. There is no
    `--no-space-check` pass-through in `recupdate apply` either.
  - The ESP write has no room check, unlike recab's
    `require_free` with cluster accounting (`tools/recab/src/boot.rs:597-607`)
    and the loader refresh (`tools/recboot/src/loader.rs:413-421`). A full
    ESP fails mid-copy of kernel/initramfs (cleanup at `boot.rs:444-451`
    helps only if the process survives to run it).
  - After a successful apply nothing deletes the fetched serial folder:
    cleanup of other serials happens only inside the *next* fetch
    (`fetch.rs:123-134`), and `apply.rs:421-428` only removes the intent
    record. On a mutable install `/home` is `/var/home` on the same root
    (`distro/builder/os-recipes/installed-system.rhai:390-401`) and the
    minimum mutable root is 8 GiB (`tools/recpart/src/policy.rs:164`).
  - The shared segment store `<cache>/segments/<sha>.tar.zst`
    (`fetch.rs:179-213`) is never pruned: the cleanup loop removes only
    all-digit directory names.
- **Impact:** On a small or nearly-full mutable root (user data shares the
  root), the update fails with ENOSPC during staging/commit — i.e. after
  downloads, possibly mid-base — and the space the failed update itself
  occupies (cache + staging) is part of what must be freed to retry. The
  retained 583 MB cache then silently eats the headroom for the *next*
  update's download, whose cleanup of the old serial happens only after the
  new archives verify (`fetch.rs:117-134`).
- **Fix:** Preflight in `apply` before fetch: root free ≥ archives +
  estimated staging/journal peak (or at least archives + base staging), ESP
  free ≥ kernel+initramfs (+ tailored copy), with the same actionable error
  style as `journal.rs:810` / recab `require_free`. Delete the applied
  serial's folder once the release is complete and the intent is cleared
  (keep it only while partly installed/offline second step needs it), and
  prune `segments/`/`parts/` by serial like the numeric folders.

## EMBER-UPD-4 — The running system is replaced live with no service restart, no restart-pending state, and a known setuid-broken window that the Ember limits omit

- **Severity:** Medium · **Confidence:** confirmed-by-code
- **Evidence:**
  - `apply` runs Recipe against `/` and then clears the intent
    (`apply.rs:393-444`); there is no `systemctl` restart/reload, no
    inhibitor, and no "restart pending" record. `check` afterwards compares
    only serials (`apply.rs:341-352`), so between apply and reboot the
    system reports up-to-date while still running the old kernel and old
    daemons against new on-disk binaries/config (`release_route.rs:753-755`
    itself notes running programs keep old files until restart).
  - Daemons that exec helpers per request (sshd sessions, D-Bus activation,
    sudo, cron/systemd-run) will exec *new* binaries/libraries under *old*
    parents during that window; nothing quiesces or restarts stateless
    services, and the post-boot `after-update` check only warns
    (`after_update.rs:19-20`, "it never undoes the update").
  - 1.0-origin window: the 1.0 Recipe loses set-user-ID/set-group-ID bits,
    repaired by the new initramfs at restart (`docs/release-engineering.md:195-198`;
    `limits.json` `sudo-gap`: "between the first update from 1.0 and the
    restart, `sudo` does not work… Keep a root shell open"). That limit's
    `os` list is `["levitateos","acornos"]` — **emberos is missing**, although
    the mechanism is a property of the 1.0 Recipe, not the OS, and the
    update scenario's own comments describe the same loss generically
    (`update.rs:36-38`) and verify the bits only after reboot
    (`finish_update.rs:31-40,52`).
- **Impact:** An operator who runs `recupdate apply` over SSH from 1.0 can
  lose `sudo` (their only privilege path besides the root console) until
  restart, on Ember too, with no warning from `apply` itself. More
  generally, deferring the restart is invisible: no state distinguishes
  "new release applied, old kernel/processes still running" from "fully on
  the new release," so mixed-version operation can persist indefinitely.
- **Fix:** Record a restart-pending state that `check` reports
  (`available`-style field or `interrupted`-adjacent), warn before step 3
  when the running Recipe is a known setuid-losing one (and add `emberos`
  to the `sudo-gap` limit or prove the window does not exist on Ember 1.0),
  and consider restarting stateless services (or at least `systemctl
  daemon-reload` awareness) instead of relying solely on a reboot the
  operator may not perform.

## EMBER-UPD-5 — `fetch-parts` cold path cannot resume, contrary to the documented resume behaviour

- **Severity:** Medium · **Confidence:** confirmed-by-code
- **Evidence:** `tools/recupdate/README.md:131-136` says parts are downloaded
  to `<name>.tar.zst.part`, "resumed after an interruption," verified, then
  unpacked. The code streams HTTP→tar→stage directly when neither a cached
  archive nor a `.part` exists (`tools/recupdate/src/parts.rs:403-425`, via
  `crate::net::open_stream`, which sends no `Range`); only the
  pre-existing-file path uses the resumable `get_archive`
  (`parts.rs:382-402`). A dropped connection therefore discards the stage
  (`StageGuard`, `parts.rs:128-135,339`) and the next run restarts the part
  from byte 0 — every time.
- **Impact:** On the installer's flaky networks, a part larger than the
  connection's lifetime can never complete, with no error hint that resume
  was even attempted. Ember's single server part is 35.6 MB, so the practical
  exposure for Ember serial 3 is modest; LevitateOS desktop categories are
  larger. The published `cold-fetch` gate cell passes on a reliable network
  and does not exercise interruption.
- **Fix:** Persist the stream to the `.part` file and resume with `Range`
  (as `net::download` already does for release archives), or correct the
  README and surface "restarting this part from the beginning" in progress.

## EMBER-UPD-6 — Encrypted mutable updates are untested, and the LUKS/initramfs refusal is only discovered after the base has been replaced

- **Severity:** Medium · **Confidence:** confirmed-by-code
- **Evidence:**
  - The unlock check lives in the boot step (`boot.rs:394-402`), which runs
    at `apply.rs:410-419` — *after* Recipe has applied the new base to `/`.
    A release whose initramfs cannot unlock the root therefore fails with
    the new userland already in place on the old kernel entry, and every
    retry without `--allow-initramfs-without-unlock` fails identically.
  - `root_encrypted()?` is evaluated before the flag is consulted
    (`boot.rs:394`: `if root_encrypted()? && !allow_...`), so the
    "unsupported root=" bail (`boot.rs:558-562`) cannot be bypassed with
    the flag either.
  - No scenario covers it: the `encrypted` mutable gate cell
    (`gate.toml:70`) installs and boots, but `encrypted.rs` never runs
    `recupdate apply` (grep: no apply/update in that file), and
    `--allow-initramfs-without-unlock` appears in no scenario
    (grep `testing/` — zero hits). The mutable-update tailoring code itself
    (`boot.rs:407-428`) is a separate path from the install-time recinit
    tailoring the encrypted scenario does exercise.
- **Impact:** The one failure mode that bricks a mutable encrypted install
  (new initramfs cannot unlock) is neither preflighted before the point of
  no return nor covered by any gate cell; if it fires, the operator is left
  running a new base under the old initramfs until they find the override
  flag named only in the error text.
- **Fix:** Move the encrypted-root + initramfs unlock verification into
  `prepare()` (checked before fetch/intent, like the ESP checks), evaluate
  the allow-flag before `root_encrypted()?`, and add an
  encrypted-mutable-update gate cell (including a tailored-initramfs/keymap
  case).

## EMBER-UPD-7 — Concurrent `fetch`/`fetch-parts` are not locked against `apply` or each other

- **Severity:** Low · **Confidence:** confirmed-by-code
- **Evidence:** Only `apply` takes a lock (`apply.rs:176-193`,
  `/run/lock/recupdate-apply.lock`). `fetch` (`fetch.rs:40-104`) and
  `fetch-parts` (`parts.rs:137-309`) take none, yet share the same cache
  files: two writers append to one `.part` and each deletes it on hash
  mismatch (`fetch.rs:243-260`, `net.rs:190-202`), and `fetch-parts` stages
  into a predictable per-part directory it removes unconditionally at start
  (`parts.rs:335-339`). Recipe's own change lock orders Recipe writers, but
  the download layer has no equivalent. A second exposure in the same
  family: `apply` spawns Recipe as a plain child (`apply.rs:452-496`) with
  no signal forwarding — killing recupdate (GUI cancel, `kill`, OOM) leaves
  the Recipe child orphaned and holding the change lock; the next apply's
  Recipe merely waits (`system_route.rs:2508-2545`).
- **Impact:** Root-only and deliberate-concurrency in practice (a second
  terminal, a GUI action racing a manual command), so impact is a failed,
  retryable download/apply rather than corruption — all values are
  hash-verified before use. Still, "another apply is running" protection
  gives a false sense that the cache is single-writer.
- **Fix:** Take the same flock (or a shared cache lock) in `fetch` and
  `fetch-parts`; put the Recipe child in its own process group and forward
  termination signals to it.

## EMBER-UPD-8 — Boot-step failure swallowing: stale `LoaderEntryOneShot` and failed initramfs tailoring pass silently

- **Severity:** Low · **Confidence:** confirmed-by-code
- **Evidence:**
  - `boot.rs:478-482`: clearing a leftover `LoaderEntryOneShot` failure is a
    stderr warning, and a failed read is treated as "no one-shot"
    (`.ok().flatten()`). `apply` still clears the intent and reports
    success, so the next boot can take the stale one-shot entry instead of
    the new default.
  - `boot.rs:411-427`: any tailoring result other than `Ok(true)` — including
    `Err` — silently falls back to copying the generic initramfs, with no
    warning. On an encrypted/keyboard-variant host that tailoring is what
    carries the host keymap/microcode; the LUKS check at `boot.rs:394-402`
    ran on the *untailored* file.
  - `boot.rs:470-476`: if restoring `loader.conf` after a failed EFI-default
    write also fails, the error is discarded (`let _ =`), so the reported
    "previous entry stays the default" may not match `loader.conf` (the
    firmware variable still wins, which is the only reason this is Low).
- **Impact:** Each is a narrow, recoverable wrong-boot or wrong-initramfs
  outcome, but all three contradict the apply's "done" report: the operator
  is told the new kernel is the default when a leftover firmware variable
  or a silently generic initramfs says otherwise.
- **Fix:** Treat OneShot-clear failure as a boot-step failure (keep the
  intent, step `boot`), log tailoring errors, and surface a failed
  `loader.conf` restore in the returned error.

## EMBER-UPD-9 — Resumed applies verify the release offline only, skipping the online revocation freshness a fresh fetch requires

- **Severity:** Low · **Confidence:** confirmed-by-code
- **Evidence:** Fresh paths load the channel with `Need::Required`
  (`apply.rs:275,328`; `fetch.rs:56`). The resume path loads the cached
  release with `Need::Offline` (`tools/recupdate/src/release.rs:520-548`),
  i.e. only the shipped floor list plus the remembered list — the README
  states this plainly (`tools/recupdate/README.md:98-99`), and
  `update_bridge.rs:815-850` tests exactly this offline resume (outside the
  gate, see EMBER-UPD-2). A release fetched before its signer was revoked,
  then interrupted, therefore resumes and applies without ever consulting
  the published revocation list, while the same release fetched fresh would
  be refused.
- **Impact:** Limited for Ember 1.2 specifically (no root key is published
  for this release line — the disclosed `no-revocation` limit — so the
  online list cannot be enforced anyway), but the asymmetry is built into
  the shared code for every OS and will matter if a root key is ever
  shipped: interruption becomes a revocation bypass for an already-fetched
  malicious release, with only the list's date printed.
- **Fix:** On resume, try the online list (`Need::BestEffort`) and only fall
  back to disk lists when offline, matching `fetch-parts` network behaviour;
  record which list date was used in the intent completion report.

## EMBER-UPD-10 — Dormant segment downloads: `fetch` always downloads the monolith and then unused segments; shared segment cache never cleaned

- **Severity:** Low · **Confidence:** confirmed-by-code / confirmed-by-artifact
- **Evidence:** `fetch.rs:139-141` documents "downloads only changed
  segments… otherwise fetches monolithic `base.tar.zst`," but the code
  unconditionally fetches the monolith first (`fetch.rs:154`) and *then*
  any segments (`fetch.rs:155-213`). Nothing consumes the segments: Recipe's
  `verify_before_unpack` checks only `base`+`recipes`
  (`tools/recipe/src/release.rs:190-222`) and there is no segment handling in
  Recipe or recab (grep). The builder publishes an empty `base_segments`
  array (`distro/builder/src/update_release.rs:529`), and every cached
  manifest (emberos 1–3, levitateos 1–4, acornos-1) has zero segments. The
  shared `<cache>/segments/` store is also outside the numeric-folder
  cleanup (EMBER-UPD-3), and `Manifest::download_bytes`
  (`release.rs:163-165`) counts only base+boot+recipes, so a future
  segment-publishing manifest would under-report and double-download.
- **Impact:** Inert for Ember 1.2 serial 3. If a future release ever lists
  segments, mutable (and A/B) systems pay monolith + segments bandwidth and
  disk for archives nothing reads, forever retained.
- **Fix:** Either wire segment-based base reconstruction into Recipe (and
  skip the monolith then), or delete the fetch path and the misleading
  comment until that exists.

## EMBER-UPD-11 — Documentation drift: README "not run yet" claims, and no irreversibility warning at the point of action on headless Ember

- **Severity:** Low · **Confidence:** confirmed-by-artifact / confirmed-by-code
- **Evidence:**
  - `tools/recupdate/README.md:263-272` ("Not done") states the `update`
    scenario "has not run yet, on either OS or install mode." The release
    gate report `20261221T092554Z-c0f734b9508b` records `update` ember in
    both modes as **pass** (from serials 1 and 2, mutable detail:
    "emberos-1 (1.0) mutable: jq runs; serial 3 (1.2) booted kernel
    6.18.70-ember…"). The statement is at best stale for Ember.
  - `docs/release-engineering.md:218-219` says of mutable: "the app says so
    before the first update" (no second root). On Ember there is no updater
    app — headless, `desktop = "none"` (`distro.toml:38`), and the headless
    base carries recab only among the checked tools (`update.rs:145-149`) —
    and the CLI itself prints no such warning: `apply` goes from step 1
    downloads straight to writing the intent record (`apply.rs:324-385`).
    `limits.json` has no Ember-applicable entry stating a mutable release
    update is in-place and cannot be rolled back (the nearest entries are
    OS-scoped to levitateos/acornos).
  - The same README's fetch-parts description does not match the streaming
    implementation (see EMBER-UPD-5).
- **Impact:** An Ember operator choosing mutable gets the "no fallback"
  disclosure only by reading internal design docs, after the update has
  already started; and maintainers reading the tool README will understate
  the actual gate coverage of the update path.
- **Fix:** Update the README "Not done" section from the gate record; print
  a one-line in-place/no-rollback warning at `apply` step 1 on mutable
  installs; add an emberos-scoped mutable-update limit entry.

---

## Verified correct

Checks that were read in the code (and, where a gate cell exists, are
covered by the passing release gate) and found sound:

- **Channel/manifest trust on the fresh path:** signature verified over the
  exact downloaded bytes against every key in the folder before JSON
  parsing; schema/OS/serial rules applied (`release.rs:283-312,488-511`);
  archive URLs must be https unless the channel itself is an http override
  (`fetch.rs:238-242`); serial rollback refused (`release.rs:293-300`,
  gate-tested in `update.rs` both modes).
- **Downloads:** size-bounded streaming with SHA-256 of the whole file
  including any resumed prefix, `.part` rename only after verification, and
  a whole-file retry when a resumed prefix is damaged (`net.rs:154-235`,
  `fetch.rs:217-262`). `update` gate cell proves a one-byte-damaged base is
  refused by `fetch` with system and boot choice unchanged.
- **Intent record and locking:** atomic write with file+directory sync
  (`util.rs:100-121`), single-apply flock (`apply.rs:176-193`), stale temp
  cleanup under the lock (`apply.rs:92-103`), and intent removal synced so
  a power cut cannot resurrect it (`apply.rs:80-90`).
- **Recipe journal:** stage-beside-final then rename commit, receipt last
  (`tools/recipe/src/system/journal.rs:1-24`); the `interrupted-change`
  gate cell proves staging-cut = undone and commit-cut = finished for a
  (small) system change, including recovery from the install medium.
  `apply-release` is resumable by construction: base-current groups are
  skipped, an already-recorded base is not reapplied, and groups/effects
  re-run (`release_route.rs:499-546,573-631`).
- **Boot-step write order on the ESP:** kernel/initramfs installed via
  temp-file+rename+sync before the entry file, default switched via
  `loader.conf` then the firmware variable with restore on failure
  (`target-root` `copy_durable`/`write_durable`,
  `tools/recstrap/target-root/src/lib.rs:503-559`; `boot.rs:405-484`); the
  booted entry's file and its kernel directory are explicitly refused as
  overwrite targets and are kept by `prune` (`boot.rs:383-389,489-540`).
- **Mutable/A-B discrimination:** by kernel option, installation record, or
  root marker — never by the presence of `/usr/bin/recab`
  (`boot.rs:50-76`); ESP read-write, efivarfs writability, and booted-entry
  identification are all checked before any change (`boot.rs:211-254`,
  `apply.rs:230-231`).
- **Old-kernel modules:** the running kernel's modules are planned into the
  reserved `previous-kernel` package so the previous entry can load them
  (`release_route.rs:301-326`; README caveat at
  `tools/recupdate/README.md:273-279` is accurate about the one-kernel limit).
- **Post-boot check:** `recupdate after-update` runs once per complete
  serial, writes findings atomically, retries after failures, and never
  fails the boot (`after_update.rs:89-146`; asserted by `mutable-update`).
- **Part verification (when downloaded):** signed manifest, size+SHA-256
  checked after streaming unpack into a stage directory, merge only after
  verification, `.done` record written last (`parts.rs:341-438`); the
  published-level `cold-fetch` mutable cell passes against the public
  servers with no overrides.
- **Disclosed behaviour confirmed in code:** updated systems keep the boot
  options they came from, so `audit=1`/`lockdown=integrity` do not arrive
  by update — stated in `emberos-1.2.json` updating notes and true in
  `boot.rs:432-437` (options copied verbatim). "No second root to fall
  back to" for mutable is stated in `docs/release-engineering.md:218-220`
  (but see EMBER-UPD-1/11 on what is *not* stated or enforced).
