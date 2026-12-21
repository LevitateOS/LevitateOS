# EmberOS 1.2 serial 3 — Auditor 02: A/B update path

- Scope: `recab update/copy/boot-other/keep/started` trial & rollback, power-loss/interruption, bad boot files, held-back, locks, unhealthy other root, shared ESP, updates from 1.0/1.1, boot options after update, old-root cleanup, `/etc` persistence, fstab/crypttab, kernel/initrd, update parts, rollback loops. Inspected `tools/recab`, `tools/recboot`, `tools/recupdate`, relevant scenarios in `testing/install-tests/src/scenarios/`, `testing/gate.toml`, docs, released base tarballs, and both gate reports.
- Target checkout: `/home/vince/Projects/lev-wt/final` @ `4daac15f` (release built from `c0f734b9`).
- Date: 2026-12-21. Read-only audit; no builds/VMs run.

## Findings

### EMBER-AB-1 — No power-loss/interruption test for recab copy/update/make-default; shared-ESP FAT rename windows untested

- Severity: Medium
- Confidence: confirmed-by-code (coverage), needs-runtime (torn-ESP outcomes)
- Evidence:
  - Release gate report `20261221T092554Z-...` cells include `interrupted-change` only as mutable Recipe install; the only power-cut scenario in the tree is `testing/install-tests/src/scenarios/interrupted_change.rs:1-6` ("on a mutable install, `recipe --system install` … loses its power"). No scenario destroys power during `recab copy`, `recab update` steps 2–5, or `recab started`'s make-default.
  - `testing/gate.toml:73-89` release cells cover update/ab-* scenarios, but `boot-other-no-efivars`, `loader-refresh*`, `late-update-from-1.0`, `update-bridge` are not cells (cf. comment `testing/gate.toml:110-113`).
  - All ESP writes go through temp+rename on FAT, explicitly non-atomic: `tools/recstrap/target-root/src/lib.rs:498-502` ("On FAT, as on the ESP, the rename itself is not guaranteed atomic"); `sync_dir` treats `EINVAL` as success (`:533-540`).
  - Entry removal order leaves a window: `tools/recab/src/boot.rs:227-244` removes normal, then shipped, then safe entry. A kill/power loss after the normal entry is gone but before shipped/safe are removed leaves menu-pickable shipped/safe entries for a half-written other root (recovery `started` only reports, `tools/recab/src/ab.rs:718-727`), contradicting the strict reading of REQ-5 "a copy that did not finish cannot be started" (`tools/recab/REQUIREMENTS.md:117-124`).
- Impact / attack path: Power loss is precisely the event A/B exists to survive. Torn FAT directory updates during kernel/entry/loader.conf writes can damage the one ESP shared by both roots, the loader, and the fallback; current tests only prove clean-interruption behaviour (entries removed before filesystem writes, `tools/recab/src/ab.rs:446-450`).
- Recommended fix: Add an `ab-power-cut` scenario (power=destroy at points: mid-copy sync, mid-Recipe step 3, step 4 ESP writes, mid-make-default, mid-loader-refresh) asserting the default root boots, `recab status` is coherent, and `recab copy`/`recab update` recovers. Sweep orphan ESP temp files (see EMBER-AB-9).

### EMBER-AB-2 — Crash between make-default steps can leave the boot default carrying `rd.emergency=reboot` (reboot loop, no emergency shell)

- Severity: Medium
- Confidence: confirmed-by-code (ordering), needs-runtime (loop)
- Evidence:
  - `tools/recab/src/boot.rs:410-433` `make_default`: step 1 removes trial option from the trial root's entries, step 2 changes the default, step 3 adds trial to the other root. A crash after step 1 leaves the *current default* (other root) carrying the trial option and the trial root plain; a crash after step 2 leaves the new default plain but the old root also plain.
  - Initramfs `fail()` with the trial option syncs and `reboot -f` instead of opening a shell: `tools/recinit/templates/init_installed.template:175-188`.
  - Repair depends on the next boot succeeding so `started` runs `reconcile_trial` (`tools/recab/src/boot.rs:440-448`, called at `tools/recab/src/ab.rs:862-867`). The code acknowledges crash repair on the next `started` (`tools/recab/src/boot.rs:406-409`) but not the case where that next boot is the one that fails.
- Impact / attack path: Power loss in the step1→step2 window + an initramfs failure on the next (default) boot = infinite reboot loop on a headless server; the emergency shell that is the designed repair path for the default root never appears. The initramfs fail text "switch the computer off and on: the boot default starts" (`init_installed.template:182-184`) is also wrong in the after-step-2 window, where the failing root *is* the default.
- Recommended fix: Make the initramfs itself refuse the reboot when it can tell it is the default (e.g. compare its `root=`/entry against `LoaderEntryDefault`/`loader.conf` readable via efivars/ESP in the initramfs), or adopt systemd-boot boot counting for trials. At minimum, add a scenario reproducing the post-step-1 entry state with a broken default initramfs and document the manual menu-pick recovery.

### EMBER-AB-3 — Other-root health checks never validate ESP boot-file contents or entry contents beyond existence

- Severity: Medium
- Confidence: confirmed-by-code
- Evidence:
  - `tools/recab/src/proven.rs:176-318` `check_other_with_fingerprint` checks only: mounted-or-e2fsck, slot marker shape, `/sbin/init` resolves executable, no `writing`, fingerprint as a note. It does not read the ESP entries, kernel, or initramfs at all.
  - `pick_other` (`tools/recab/src/ab.rs:610-638`) refuses only a missing normal entry or a missing file it loads (`missing_boot_file`, `tools/recab/src/boot.rs:105-119` — existence only). `bootable()` (`boot.rs:248-267`) likewise only checks existence of loaded files for all three entries.
  - No check anywhere in this path that the entry's `root=PARTUUID=` names the other slot, that `recab.immutable`/`ro`/`panic=10` are present, that the trial option matches the default rule, that the kernel/initrd are non-empty/well-formed, that the initrd's kernel release matches the other root's `usr/lib/modules/<release>`, or that the other root's fstab `/var` line names the shared `/var`.
  - The only bad-boot-files scenario corrupts the release string inside a valid initramfs (`testing/install-tests/src/scenarios/ab_bad_boot_files.rs:124-150`), i.e. the one case the initramfs itself detects and reboots for.
- Impact / attack path: A truncated/garbage-but-present kernel or initramfs (torn ESP write, foreign OS updating the shared ESP, hand edit) passes update step 5 (`tools/recab/src/update.rs:872-887`) and `boot-other` as "healthy" and is picked. Rollback then depends on untested systemd-boot loader-failure and kernel-panic behaviour rather than on recab's checks. A wrong-`root=` other entry boots the wrong root under a one-time pick with no complaint.
- Recommended fix: Extend `check_other` (under lock, cheap-first): parse entry and require `root=PARTUUID=<other uuid>`, `recab.immutable`, `ro`; require trial option iff that root is not the bootable default; inspect the ESP initramfs with `recinit::installed::inspect_installed` and require its kernel release to have a modules directory in the other root; check the other fstab's `/var` line. Add truncated-kernel / truncated-initrd / wrong-`root=` scenarios.

### EMBER-AB-4 — Plain-install updates never inspect the fetched (or tailored) initramfs for the immutable boot protocol

- Severity: Medium
- Confidence: confirmed-by-code
- Evidence:
  - Install path refuses a non-recinit initramfs for every install: `tools/recab/src/installation.rs:247-253` (`check_immutable_initramfs`).
  - Update path only inspects when encrypted: `tools/recab/src/update.rs:764-773` calls `check_luks_unlock_initramfs` (which does inspect) only `if encrypted_install(...)`. `unpack_boot` (`update.rs:527-619`) checks only the tar SHA-256 vs the signed manifest and that exactly `vmlinuz`+`initramfs.img` are present.
  - After microcode/keymap tailoring, `write_slot` renames the tailored file over the ESP initrd with no re-inspection: `tools/recab/src/boot.rs:487-505` (any tailor result other than `Ok(true)` silently removes the tailored file and copies verbatim).
- Impact / attack path: A signed release whose boot archive is mis-bound (wrong-protocol initramfs, release mismatch, tailor corruption) is copied and picked on plain installs. A non-immutable initramfs boots the trial root unlocked (no locked booted root, no other-root mount from the initramfs); `recab started` judges by the root marker in the filesystem, not by the initramfs protocol, so the degraded root can still be promoted and cemented as default.
- Recommended fix: Call `check_immutable_initramfs` on the unpacked initrd in `unpack_boot` for all installs (before step 2), and on the tailored ESP file before installing it. The encrypted-only LUKS check then stays as the additional gate.

### EMBER-AB-5 — Encrypted A/B `recab update` is not gate-tested, and step 5 never verifies the other root's disk key

- Severity: Low
- Confidence: confirmed-by-code
- Evidence:
  - `testing/install-tests/src/scenarios/encrypted.rs:15-16` covers encrypted install, `recab copy`, and `recab boot-other` — not `recab update`. No release-gate cell updates an encrypted install (`testing/gate.toml:69-70` encrypted cells are fresh installs; gate report confirms "copy/boot-other" only).
  - `verify-installation` compares both roots' disk keys and tests keyslot 2 (`tools/recab/src/installation.rs:530-549`), but update step 5 / `check_other` does not. `open_other` opens the other LUKS container with the *booted* root's key (`tools/recab/src/luks.rs:131-133`), so a missing/wrong disk key *inside* the other root is invisible.
  - Trial-boot consequence is softened but not prevented by prompts: `/var` falls back to a passphrase prompt (`init_installed.template:444-447`) and the other root is left unmounted with a warning (`:859-862`).
- Impact / attack path: If the updated root's `usr/lib/recab/disk.key` is corrupt/mismatched (torn copy, hand damage), the trial still promotes; every later boot then prompts for the `/var` passphrase (headless server stuck at a console prompt) and other-root tooling is broken until a copy from a good root. The LUKS-unlock initramfs gate for updates (`update.rs:764-773`) likewise has no end-to-end encrypted-update cell behind it.
- Recommended fix: In `check_other` on encrypted installs, compare the other root's disk key bytes with the booted root's and `test_keyslot` it against the other root and `/var` (reuse `verify_encrypted` logic). Add an encrypted synthetic-next-release update cell (as `machine-state-update` does for plain).

### EMBER-AB-6 — Corrupt `.previous` loader makes `recboot refresh` fail every boot with no way forward; refresh can overwrite a good `.previous` with a corrupt loader

- Severity: Low
- Confidence: confirmed-by-code (sequence), needs-runtime (trigger)
- Evidence:
  - `ensure_entries` bails if any wanted loader file (including `.previous`) is not a systemd-boot: `tools/recboot/src/firmware.rs:245-256`. Refresh propagates this as an error and the service exits 1 (`tools/recboot/src/main.rs:190-198`, unit `tools/recboot/dist/recboot-refresh.service:11-12`).
  - When the current ESP loader's version is unparsable, refresh treats the root's loader as newer and copies the *unparsable* bytes to `.previous` first: `tools/recboot/src/loader.rs:445-459`.
  - Error text ("no firmware entry was written: '…' is not a systemd-boot") names no remedy.
- Impact / attack path: A torn `.previous` write (power loss during refresh, EMBER-AB-1) leaves `recboot-refresh.service` failing on every boot (degraded baseline), firmware entries stop being refreshed, and the only fix is undocumented manual ESP surgery. In the corrupt-main case refresh "repairs" the main loader but preserves the corruption into `.previous`, keeping the failure permanent.
- Recommended fix: Treat an unparsable `.previous` as absent (remove file and its Boot entry, continue); never copy an unparsable old loader to `.previous`; put the remedy ("remove EFI/<ID>/systemd-boot….previous and reboot") in the error.

### EMBER-AB-7 — Base “wire-delta segments” path is dead: builder emits none, Recipe ignores them, fetch would double-download and never clean the cache

- Severity: Low
- Confidence: confirmed-by-code / confirmed-by-artifact
- Evidence:
  - Builder writes `base_segments: []` and an empty `base_manifest` (`distro/builder/src/update_release.rs:522-529`); serial 3's published `release.json` confirms `base_manifest={url:"",sha256:"",size:0}`, `base_segments=[]` (checked in `.artifacts/out/ember/releases/release/A2cvRiaBjU95lOUI/release.json`).
  - No consumer in `tools/recipe/src` reads `segments/` from a fetched release folder (search: no hits); `archives()` still downloads the monolithic `base.tar.zst` first, then segments (`tools/recupdate/src/fetch.rs:153-157`), contradicting the “downloads only changed segments” comment (`:139-141`).
  - `Manifest::download_bytes` excludes segments (`tools/recupdate/src/release.rs:162-166`), and `into_cache` cleanup removes only numeric serial dirs, never `<cache>/segments/` (`tools/recupdate/src/fetch.rs:123-135`).
- Impact / attack path: Dormant for serial 3. If a future publish populates segments expecting delta savings, clients download base + all segments anyway, UI byte counts under-report, and the shared segment cache grows unboundedly on `/var`.
- Recommended fix: Either implement segment-based base assembly in Recipe end-to-end with a gate cell and cache cleanup, or remove the fetch path and fields so the dead code cannot be switched on by a manifest alone.

### EMBER-AB-8 — `before-<serial>` settings snapshot is not crash-faithful despite REQ-7's “faithful copy”

- Severity: Low
- Confidence: confirmed-by-code (sync gap), needs-runtime (torn restore)
- Evidence:
  - `tools/recab/src/settings.rs:440-464`: `copy_node` uses `fs::copy` with no per-file sync; `save_upper` (`:585-635`) syncs only the top saving directory (`target_root::sync_dir(&saving)`, `:622`) before renaming it into place (`:623-625`). Subdirectory entries and file data are not flushed (contrast the copy path's whole-filesystem `syncfs`, `tools/recab/src/sync.rs:1408`).
  - Only account files are copied under account locks (`settings.rs:610-621`); all other live `/etc` files are copied unlocked while the system runs (`:609`).
  - REQ-7 promises “a faithful copy of the stored settings” (`tools/recab/REQUIREMENTS.md:217-219`).
- Impact / attack path: Power loss just after a successful update can leave `before-<serial>` with zero/truncated files in subdirectories; a later `recab settings restore before-<serial>` then applies torn settings at boot (recovery via shipped-settings entry remains, at the cost of the incident the snapshot was meant to soften). Live edits during the snapshot can also produce a torn cross-file snapshot (e.g. config + data from different moments).
- Recommended fix: `syncfs` the settings directory after `copy_node` and before the rename (one flush, as in `sync.rs`), and document the live-edit race or snapshot via the overlay upper's own consistency rules.

### EMBER-AB-9 — Interrupted copy/update leaves orphan temp files on the ESP; nothing sweeps them and the space error misdirects

- Severity: Low
- Confidence: confirmed-by-code
- Evidence:
  - Durable writes use sibling temps `.<name>.tmp-<pid>` (`tools/recstrap/target-root/src/lib.rs:548-551`); kernel/initrd copies temp in the kernel dir and tailoring adds `.<initrd>.tailored` (`tools/recab/src/boot.rs:482-508`; same pattern mutable `tools/recupdate/src/boot.rs:411-430`).
  - No cleanup of such temps exists in recab/recboot/recupdate ESP paths; the room refusal tells the operator to remove “the kernel directory of a root that no longer exists” (`tools/recab/src/boot.rs:600-604`).
- Impact / attack path: Each power-cut/killed update can strand a full initramfs-sized temp (~tens of MB) on a small ESP. Repeated interruptions eventually make `require_esp_room` refuse every copy/update, with a way-forward that does not name the actual junk.
- Recommended fix: Under the recab lock at the start of copy/update/init, remove `.*.tmp-*` and `.*.tailored` files in the ESP kernel/entry dirs; name those patterns in the room-check message.

### EMBER-AB-10 — User docs contradict held-back behaviour and EmberOS update test evidence

- Severity: Low
- Confidence: confirmed-by-code / confirmed-by-artifact
- Evidence:
  - `docs/content/src/content/01-getting-started/08-updating.ts:70`: “The updated root becomes the boot default once it finishes starting … even if some services failed.” Code holds it back when a service that worked on the default root failed (`tools/recab/src/ab.rs:794-809`, REQ-6 in `tools/recab/REQUIREMENTS.md:156-169`); it stays running but the next boot reverts unless `recab keep` is run.
  - `docs/content/src/pages.ts:31-32` EmberOS banner: “Updating EmberOS has never been run in our tests: 1.1 is its second release, and the update from 1.0 has not been tested.” The release gate report (`20261221T092554Z-…`) shows `update` ab+mutable passing from emberos-1 **and** emberos-2 to serial 3, and `docs/website/src/releases/emberos-1.2.json` itself claims tested updates (its `limits` list correctly omits `update-untested`, whose `fixed_in.emberos` is `"1.2"` in `docs/website/src/releases/limits.json`).
- Impact / attack path: Operators are surprised when a finished trial does not stick (and no doc in the updating page mentions held-back/`keep` in that passage); the Ember banner is false in the conservative direction, undermining trust in the release notes' tested claims.
- Recommended fix: Reword the updating page to the held-back rule (`recab status` names new failures; `recab keep` overrides) and replace the Ember banner with the tested-from-1.0(with installer workaround)/1.1 wording already used in `emberos-1.2.json`.

### EMBER-AB-11 — New boot-option hardening defaults do not propagate on update, and `recab update` stays silent

- Severity: Low
- Confidence: confirmed-by-code
- Evidence:
  - Fresh installs add `audit=1` and (headless) `lockdown=integrity` to entry options (`tools/recstrap/src/bin/recsetup/plan.rs:924-941`).
  - Updates preserve only the booted entry's options: `install_boot_files` passes `&entry.options()` (`tools/recab/src/boot.rs:653-682`) through `Entry::new`/`extra_options` (`tools/recab/src/entry.rs:159-169,189-228`), which strips recab-owned words but adds no profile defaults and emits no note. Mutable apply copies options unchanged too (`tools/recupdate/src/boot.rs:432-437`).
  - The manual remedy is disclosed only in release notes (`docs/website/src/releases/emberos-1.2.json`, `updating` last item: add `audit=1 lockdown=integrity` by hand after updating).
- Impact / attack path: Every 1.1→1.2 (and future default-change) update silently boots without the new hardening defaults unless the operator hand-edits ESP entries — on a headless server, precisely the machine least likely to be watched at boot. The same gap applies to any future default kernel option.
- Recommended fix: Have `recab update` (step 4) report when the preserved options lack the distro profile's install-time defaults, or apply profile default options in `Entry::new` generation; add a gate assertion on the updated system's `/proc/cmdline`.

### EMBER-AB-12 — recab's lock wait ignores `--stop-on-stdin-close`; a hung holder wedges the waiter indefinitely

- Severity: Low
- Confidence: confirmed-by-code
- Evidence:
  - Lock acquisition blocks in `flock(LOCK_EX)` and retries on `EINTR` with no stop check: `tools/recab/src/target.rs:213-225`. The stdin-close latch (`tools/recab/src/stop.rs:44-55`) only signals the *child* pid slot, not a lock waiter.
  - Recipe's equivalent `wait_for` polls stop every 100 ms: `tools/recipe/src/bin/recipe/recab_lock.rs:156-170`.
  - Holder is printed once (`tools/recab/src/target.rs:214-216`); a stopped/hung holder (e.g. orphaned Recipe holding fd 9) is never re-reported and there is no timeout.
- Impact / attack path: Closing the front-end window during a lock wait does not stop `recab copy/update` until the lock is acquired and a later safe point is reached (inventory taking can precede it); if the holder is wedged, the root helper waits forever holding the user's session.
- Recommended fix: Poll `LOCK_NB` in a loop with `stop::check()` (and periodic holder re-print), mirroring Recipe's `wait_for`.

## Verified correct

- **Published-release updates pass end-to-end in the release gate.** Report `20261221T092554Z-c0f734b9508b`: `update` ab and mutable on ember pass from emberos-1 (1.0, with the harness GSettings-schema workaround for the disclosed 1.0 installer defect, `testing/install-tests/src/scenarios/update.rs:278-287`) and from emberos-2 (1.1) to serial 3, with settings/home/catalog-program survival; `ab-bad-boot-files`, `ab-held-back`, `ab-unhealthy-other`, `ab-lock`, `other-root`, `other-root-guard`, `machine-state`, `machine-state-update`, `settings-fallback`, `shared-esp-foreign-fallback` also pass for ember ab. No finding above contradicts these passes; they are clean-interruption results.
- **Interrupted clean updates cannot boot the half-written root via the default/one-shot path**: entries are removed before the other filesystem is written (`tools/recab/src/ab.rs:446-450`, `begin_overwrite` first), failures after that point are classified `partial_update` with the booted root/default untouched (`tools/recab/src/ab.rs:514-528`, `tools/recab/src/update.rs:624-637`), and the other root's filesystem write ends in `syncfs`+verify (`tools/recab/src/sync.rs:1408-1419`).
- **Trial/rollback core logic is sound in normal operation**: trial option only on the non-default root (and plain everywhere with no bootable A/B default), `make_default` three-step ordering with repair calls (`tools/recab/src/boot.rs:410-448`), held-back comparison against `last-good.json` gated on slot+init (`tools/recab/src/proven.rs:129-147`), 30-minute timeout → restart to default (`tools/recab/src/init_system.rs:24-25,113-136`), recovery boots change nothing (`tools/recab/src/ab.rs:718-727`). Scenarios `ab-bad-boot-files`/`ab-held-back` prove the initramfs-reboot and held-back paths.
- **Fetch integrity**: `recab update` requires the fetched serial to equal the checked serial (`tools/recab/src/update.rs:487-491`), verifies `boot.tar.zst` SHA-256 in-flight against the signed manifest and requires exactly the two files (`:598-617`); ESP room is pre-checked before any copy (`:751-761`, `tools/recab/src/ab.rs:428-430`); `install_boot_files` refuses if the booted entry loads from the other root's ESP directory (`tools/recab/src/boot.rs:664-673`).
- **Slot identity survives Recipe**: copy materializes per-slot fstab (root spec + 1.0 ESP `umask=0077` rewrite) and slot marker (`tools/recab/src/sync.rs:193-217`, `SLOT_FILES` in `tools/recab/src/immutable.rs:17`); Recipe system packages may not own `etc/fstab` or `usr/lib/recab/` (`tools/recipe/src/system.rs:456-464`) and the serial-3 base tarball contains no `etc/fstab` (verified by listing `.artifacts/out/ember/releases/release/A2cvRiaBjU95lOUI/base.tar.zst`). No `etc/crypttab` exists in the base; LUKS unlock is by slot marker/mapping names, so crypttab is not a boot dependency.
- **Settings copy source is the bare shipped root**, never the `/etc` overlay (`tools/recab/src/booted.rs:1-12`, bind verified against `/proc/self/mountinfo` before every read), so shared `/etc` settings are not copied into the other root's own `/etc`; `machine-state`/`machine-state-update` gate cells prove user/timezone/hostname/account persistence across copy, update, role swap, restore, and reset.
- **Lock fd hygiene**: recab's own lock fd is close-on-exec; only the Recipe child gets fd 9 via `pre_exec` dup (`tools/recab/src/target.rs:304-329`); Recipe adopts it and re-marks it close-on-exec so its workers/builds do not inherit (`tools/recipe/src/bin/recipe/recab_lock.rs:88-94`). `ab-lock` gate cell passes, including the no-inherited-descendant assertion.
- **Hand-change guard**: fingerprint (path/kind/size/inode/ctime/mode/owner, no content) + `changed_by_hand` flag gate copy/update, with interrupted-Recipe distinguished from hand changes (`tools/recab/src/other_record.rs:343-371,451-457`); `other-root-guard` gate cell passes including touch-hidden edits.
- **Loader refresh ordering**: previous loader is written before the main loader and both firmware entries are maintained main-then-previous (`tools/recboot/src/loader.rs:451-453`, `tools/recboot/src/firmware.rs:494-502`), so a corrupt main loader has a firmware fallback in the normal case (EMBER-AB-6 covers the corrupt-previous residue).
- **Shared-ESP foreign fallback** is preserved at install and tested (`shared-esp-foreign-fallback` gate cell passes for ember); `recab init`/recboot never overwrite a foreign `EFI/BOOT/BOOT<ARCH>.EFI` without `--take-fallback` (which renames it aside, `tools/recboot/src/loader.rs:305-325`).
- **Serial-3 loader binding**: the systemd-boot in the serial-3 base hashes to `df0d281c…7086…`, which is listed for `emberos` in `tools/recboot/shipped-loaders` (verified by extracting `usr/lib/systemd/boot/efi/systemd-bootx64.efi` from the local release base and hashing it), so ownership detection will not misclassify EmberOS's own loader as foreign after update.
