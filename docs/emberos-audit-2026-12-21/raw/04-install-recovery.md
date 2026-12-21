# EmberOS 1.2 serial 3 — adversarial audit 04: installer and install recovery

- Scope: `recsetup`/`recstrap`/`recfstab` (`tools/recstrap`), `recpart`
  (`tools/recpart`), `recboot` (`tools/recboot`), the `recab init` boot step
  they delegate to, testing install/encrypted/shared-ESP/install-guards
  scenarios (`testing/install-tests`), `testing/gate.toml`, install docs and
  the EmberOS 1.2 release data. A/B and mutable installs, LUKS, ESP/fallback
  and shared ESP, boot entries, root sizing, `--take-fallback`, mid-install
  failure, part/signature verification, default server set, offline
  `--parts-from`, `audit=1`/`lockdown` defaults.
- Date: 2026-12-21. Checkout inspected: `/home/vince/Projects/lev-wt/final`
  at `4daac15f`; release built from `c0f734b9`. Release gate report
  `20261221T092554Z-c0f734b9508b` (passed) consulted for cell coverage.
- Read-only audit; no builds or VM runs. Line numbers are in the checkout
  above unless named as an artifact.

Headline: no Critical/High finding in this scope. The gated paths
(plain/encrypted install both modes, slot-B guards, shared-ESP fallback,
default server set receipt) are genuinely tested and pass at the release
commit. The defects below are mostly late-failure and coverage holes around
those paths, plus one unreachable boot configuration.

## Findings

### EMBER-INSTALL-1 — MBR ESP is accepted at plan level but can never be installed

- Severity: Medium
- Confidence: confirmed-by-code
- Evidence:
  - `tools/recboot/src/esp.rs:5,24-25,57-61,118-130` — install-level ESP check
    expressly accepts GPT ESP type or MBR `0xef`
    (`ESP_MBR_TYPE`), refusing other types.
  - `tools/recboot/src/firmware.rs:237-244` — design comment: an MBR ESP
    "is started through the fallback loader instead" when no firmware entry
    can name it.
  - `tools/recab/src/boot.rs:686-703` (`Esp::partition`) — after the ESP
    check passes, a `None` PARTUUID is fed to `partuuid()`.
  - `tools/recab/src/target.rs:335-347` — `partuuid()` refuses: "has no
    PARTUUID; root partitions must be GPT partitions". Called from
    `tools/recab/src/init.rs:83` (mutable) and
    `tools/recab/src/installation.rs:169` (A/B) before any boot write.
  - `tools/recstrap/src/bin/recsetup/plan.rs:741-758` — `recsetup plan`
    runs only the recboot ESP check, so it reports the boot step viable.
  - No test: `rg "0xef|MBR"` over `tools/recab/src`,
    `tools/recstrap/src`, `testing/install-tests/src/scenarios/` matches
    only the two comments/constants above.
- Impact: a shared/separate MBR ESP (legacy dual-boot disk mounted at
  `<target>/boot`) passes `recsetup plan`, completes the software and
  configuration steps, then fails at the final boot step. `--esp-type-any`
  does not help (it only skips the type check). The error also misnames an
  ESP as a "root partition". Recovery is to repartition to GPT ESP and
  re-run the boot step, which the failure text does not say.
- Fix: in `Esp::partition`, return an `Option<PARTUUID>` and support the
  fallback-only path the comments describe: allow non-GPT ESP only when
  the fallback will hold this loader (absent/ours/`--take-fallback`),
  refuse when foreign without `--take-fallback`; or refuse MBR ESPs in
  `recboot::esp::check` at install level. Add a scenario.

### EMBER-INSTALL-2 — Template ESP size is unvalidated; a tiny ESP passes plan, then the disk is wiped and mkfs fails

- Severity: Medium
- Confidence: confirmed-by-code
- Evidence:
  - `tools/recpart/src/policy.rs:213-215` — template `--efi-size-mb` is
    checked only `validate_positive`.
  - `tools/recpart/src/manual.rs:854-864` — the manual-layout path does
    check `efi_boot_files_mb(mode).max(MIN_NEW_EFI_MB)` (264 MiB A/B,
    260 MiB floor); the template path (`tools/recpart/src/plan.rs:29-36`)
    only sums sizes.
  - `tools/recpart/src/types.rs:87` — ESP format is `mkfs.vfat -F 32`,
    which needs roughly ≥260 MiB (policy.rs:169-170 says so itself).
  - `tools/recpart/src/exec.rs:803-820` — apply runs `wipefs -a` and the
    `sfdisk` script before any formatting, so the failure lands after the
    disk is erased; rollback (`exec.rs:432-481`) only unmounts.
- Impact: `recpart plan/apply --mode ab --efi-size-mb 100` (or 1) is
  accepted, erases the target disk, then fails in mkfs.vfat or, for
  ~200 MiB, later in `recab`'s ESP room check — the user is left with a
  wiped disk and a plan that lied. Defaults (1024 MiB) are safe; only
  explicit sizes hit this.
- Fix: apply the manual path's minimum in `resolve_layout_request` for
  template mode: ESP ≥ `max(MIN_NEW_EFI_MB, efi_boot_files_mb(mode))`.

### EMBER-INSTALL-3 — `recsetup plan` passes boot requests that `recab init` refuses only at the final step

- Severity: Medium
- Confidence: confirmed-by-code
- Evidence (each checkable before the long software/config steps run):
  - Encrypted A/B without `--disk-key`: `plan.rs:821-825` passes the key
    only if given and never requires it; `tools/recab/src/installation.rs:
    194-199` refuses ("root A is encrypted, so recab needs the disk key"),
    after testing slots at `:205-223` — i.e. inside the boot step, the last
    step of apply (`plan.rs:662-663` "boot step comes last").
  - ESP free space: `plan.rs:741-758` checks mountpoint/vfat/type only;
    room is first computed in `recab` (`installation.rs:285-290`,
    `init.rs:87-92`, `boot.rs:554-594` `require_init_room`).
  - `--take-fallback` collision: `tools/recboot/src/loader.rs:305-313`
    bails if `BOOT<ARCH>.EFI.<id>-saved` already exists, reached via
    `layout.install` (`loader.rs:360-361`) from `install_loader`
    (`init.rs:154-186`), which runs **after** both slots' entries and
    `loader.conf` default are written (`installation.rs:361-376`,
    mutable `init.rs:93-104`). The saved-file existence is knowable at
    plan time and is not checked there.
  - MBR ESP: see EMBER-INSTALL-1.
- Impact: predictable refusals surface after the default-set download/
  install and all personalization, and in the take-fallback case after
  partial ESP writes (`loader.conf` already defaults to the new entry).
  The documented retry-same-command recovery works for the A/B
  classified-partial path, but `recsetup plan`'s purpose — previewing
  exactly what apply will refuse (`plan.rs:86-91`, progress preview) —
  is defeated for the boot step.
- Fix: hoist into `plan.rs` boot validation: LUKS root A ⇒ require an
  existing `--disk-key`; ESP free ≥ the same estimate `require_init_room`
  computes (kernel+initrd per slot + loader files, cluster-rounded);
  `--take-fallback` ⇒ saved path must not exist. Keep `recab init` as
  authority and re-checker.

### EMBER-INSTALL-4 — Installer payload (EROFS, kernel, initramfs) is never hash-verified; signed manifest does not even name the EROFS

- Severity: Medium
- Confidence: confirmed-by-code / confirmed-by-artifact
- Evidence:
  - `tools/recstrap/src/bin/recstrap/guards.rs:273-282` — rootfs check is
    "named `.erofs` + readable EROFS superblock" via
    `tools/recstrap/target-root/src/lib.rs:596-640` (extension `:604`,
    magic `:623`). No digest anywhere (`rg sha256|signature` in
    `tools/recstrap/src` finds none for the image).
  - `guards.rs:302-313` `verify_extraction` — success is "os-release
    parses as a distro profile" only.
  - Release artifact `.artifacts/out/ember/releases/release/
    A2cvRiaBjU95lOUI/release.json` — signed manifest names `base`
    (base.tar.zst, sha256 a2bc9522…), `boot`, `iso`, `parts`, `recipes`,
    `sources`; there is **no filesystem.erofs entry** (full key walk).
  - Kernel/initrd at install: `plan.rs:705-723` checks existence (and
    refuses the live initramfs by path comparison `:684-695`); the
    initramfs content markers are checked later in `recab`
    (`installation.rs:247-262`), the kernel bytes never.
  - Contrast the default set, which does this properly:
    `tools/recupdate/src/parts.rs:350-376` size+SHA-256 against the
    signed manifest before unpacking; `release.rs:418-477`
    (`load_medium_release`) signature + serial match.
- Impact: whoever can write the USB payload partition (shared/flashed
  media, a resized ISO) can swap `filesystem.erofs`/kernel/initrd for a
  crafted image whose os-release carries a valid `REC_*` profile; the
  installer installs it as root and `recsetup`/`recab` trust its profile
  fields. The pre-flash ISO SHA-512 instruction
  (`docs/website/src/releases/emberos-1.2.json:33`) is the only defence,
  and it does not cover a stick modified after flashing, or corruption
  that leaves os-release intact. Release text (`:30`) says "The installer
  verifies the release signature and every part's hash" — true for parts,
  not for the base being installed.
- Fix: add `filesystem.erofs` sha256+size to the signed manifest at build
  time (payload file is separate from the live overlay that carries the
  manifest copy, so this is not circular for payload swaps), hash the
  payload files in recstrap/recsetup against it, refuse on mismatch.
  Also record the kernel/initrd hashes on the medium's signed record.

### EMBER-INSTALL-5 — ESP-check, prepopulated-entry, no-efivars and loader-refresh scenarios exist but are not in the release gate

- Severity: Medium
- Confidence: confirmed-by-artifact
- Evidence:
  - `testing/gate.toml:110-113` — "Left out: loader-refresh* and the
    fresh-install ESP scenarios; add them when their topics put them in
    the gate."
  - Scenarios exist: `testing/install-tests/src/scenarios/esp_checks.rs`
    (unmounted/ext4/wrong-type `/boot` refusals, `--esp-type-any` update
    compat), `firmware_entry_prepopulated.rs`,
    `boot_other_no_efivars.rs`, `loader_refresh.rs`; dispatch at
    `mod.rs:725-739`.
  - Gate report for the release commit (parsed
    `20261221T092554Z-c0f734b9508b/report.json`, 33 cells for ember):
    install (ab base+desktop, mutable base), encrypted ab+mutable,
    install-guards and shared-esp-foreign-fallback (ab) are present and
    pass; esp-checks / firmware-entry-prepopulated /
    boot-other-no-efivars / loader-refresh are absent.
- Impact: the ESP refusal paths and firmware-entry edge cases shipped in
  1.2 are ungated — a regression in `recboot::esp::check`,
  `ensure_entries`, or the take-fallback precheck would not block the
  release. The one gated ESP scenario (shared-esp, A/B only) does not
  cover mutable mode or the wrong-type update path.
- Fix: add cells for esp-checks (mutable, as written), firmware-entry-
  prepopulated and boot-other-no-efivars at release level; they make
  their own installs like `encrypted` does.

### EMBER-INSTALL-6 — Killed software step leaves Recipe scratch on root A; resume reuses it blindly and `--boot-unfinished` copies it to root B

- Severity: Low
- Confidence: needs-runtime
- Evidence:
  - `plan.rs:300-312` — for a non-desktop target (EmberOS) with ≥5 GiB
    free on root, scratch is `<target>/.recipe-install` **on root A**,
    not on the shared state partition used for desktop targets.
  - `apply.rs:287-293` (`HostScratch`) — scratch is deleted only when
    `run()` returns normally; a SIGKILL/power loss during the Recipe
    step never reaches the delete. Delete failure is only logged (`:290`).
  - `apply.rs:270-281` — on resume an existing scratch directory is
    chmodded 0700 and reused as-is (state/build/Ginux run roots from
    the killed attempt).
  - The kill test does not cover this: `install_guards.rs:268-288`
    kills a *configuration* apply on the **base** flavour, where
    `default_set` is empty and there is no software step at all
    (`plan.rs:286-384`).
  - If the user then resumes with `--boot-unfinished` (progress.rs:
    333-344), `recab init` copies root A to B including the stale
    `.recipe-install` tree.
- Impact: multi-GiB stale scratch can fill a minimum-size (8 GiB) root
  during the A→B copy, or poison a resumed Recipe/Ginux run with prior
  state. Graceful failures are handled; only abrupt termination hits it.
- Fix: place scratch on the state partition for all profiles (accept
  the cross-partition copy), or delete/ignore a previous attempt's
  scratch at the start of the software step and exclude it from the
  recab sync inventory.

### EMBER-INSTALL-7 — LUKS disk key (slot 2) can never be rotated; leaking it permanently opens /var and the other root

- Severity: Low
- Confidence: confirmed-by-code
- Evidence:
  - `tools/recpart/src/exec.rs:558-600` — slot 2 (disk key) is added to
    every encrypted container (A/B) with `--pbkdf pbkdf2
    --pbkdf-force-iterations 1000`; the same weak parameters are the
    prescribed recovery command in `tools/recab/src/luks.rs:119` and
    `installation.rs:216`.
  - `tools/recab/src/passphrase.rs:54,84-93,120-168` — `recab passphrase`
    only ever rewrites slots 0/1, authorized by the disk key; there is
    no command anywhere to rotate slot 2 (`rg disk.key` finds creation
    and use only).
  - The key itself is 64 random bytes
    (`tools/recpart/src/passphrase.rs:35,361-365`), stored 0600 at
    `/usr/lib/recab/disk.key` in **both** roots
    (`tools/recab/src/luks.rs:15-16`, `installation.rs:224-229`).
- Impact: the pbkdf2-1000 slot is not brute-forceable given a 512-bit
  random key, so this is not a KDF-strength bug. The defect is
  revocability: one disclosure of `disk.key` (root compromise, backup
  or forensic image of an unlocked root) opens `/var` and the other
  root forever, even after the passphrase (slot 0) and recovery key
  (slot 1) are rotated through the supported command. Nothing in the
  install docs warns that the disk key is a permanent credential.
- Fix: add disk-key rotation to `recab passphrase` (re-key slot 2 on all
  three containers, replace the file in both roots via a copy from the
  other root), or document irrevocability at install time.

### EMBER-INSTALL-8 — No LUKS header backup; a damaged header is total data loss and the built-in advice is `luksFormat`

- Severity: Low
- Confidence: confirmed-by-code
- Evidence: `rg "HeaderBackup|header.*backup"` over
  `tools/recpart/src tools/recab/src tools/recupdate/src` — no matches;
  the only header handling is `luksFormat` (`exec.rs:530`) and, for a
  damaged header, `tools/recab/src/luks.rs:112-116` advising
  `cryptsetup luksFormat --type luks2 <partition>` (safe on the blank
  root-B path where it is used, destructive if read as general advice).
  All key slots live in the header, so the recovery key cannot help
  once the header (first 16 MiB) is damaged.
- Impact: single-sector corruption, a stray write to the partition
  start, or the slot-B-erase accident ( EMBER-INSTALL-2 class) loses an
  otherwise intact encrypted server with no recovery path, despite the
  recovery key surviving on paper.
- Fix: `cryptsetup luksHeaderBackup` at install (to the ESP and/or
  offered to the user's USB), restore path in recab error text.

### EMBER-INSTALL-9 — Encrypted mutable installs have no supported passphrase/recovery-key change path

- Severity: Low
- Confidence: confirmed-by-code
- Evidence: `tools/recab/src/passphrase.rs:22,110-118` requires an A/B
  installation record and iterates root A, root B and /var; mutable
  encrypted containers get only slots 0/1 (`exec.rs:601-620`, no disk
  key). `rg passphrase tools/recupdate/src` finds no change command.
  Install docs (`03-installation-disk.ts`, `10-recpart.ts`,
  `09-troubleshooting.ts`) contain no LUKS passphrase-change procedure
  (`grep -i "LUKS|recovery key"` only matches architecture pages).
- Impact: on a mutable encrypted install, rotating a lost/compromised
  passphrase or recovery key means hand-running `cryptsetup
  luksChangeKey`/`luksAddKey` correctly, undocumented. A/B users get
  `recab passphrase`.
- Fix: extend `recab passphrase`-equivalent handling to the mutable
  single container, or document the cryptsetup procedure in
  troubleshooting.

### EMBER-INSTALL-10 — A foreign fallback byte-identical to a shipped loader counts as "ours" and may be overwritten

- Severity: Low
- Confidence: needs-runtime
- Evidence:
  - `tools/recboot/src/loader.rs:191-201` `is_ours_bytes`: true if the
    SHA-256 is in `shipped_sums(os.id)`, regardless of whose file it is;
    `fallback()` (`:295-304`) then overwrites it when absent/ours.
  - `tools/recboot/shipped-loaders` lists emberos `df0d281c…`
    (257-33.el10.rocky); measured from the release artifact:
    `tar --zstd -xOf base.tar.zst usr/lib/systemd/boot/efi/
    systemd-bootx64.efi | sha256sum` → `df0d281c…` — i.e. the stock
    Rocky loader any Rocky-based dual-boot system would carry as its
    fallback.
  - The gated shared-ESP scenario plants a text marker as the foreign
    fallback (`shared_esp_foreign_fallback.rs:28,31-44`), never a real
    foreign systemd-boot of a shipped version.
- Impact: on a shared GPT ESP, installing/refreshing EmberOS can
  replace another Rocky system's `EFI/BOOT/BOOTX64.EFI` when versions
  coincide but ours is newer — the opposite of the stated
  "another system's fallback is never overwritten" rule
  (`tools/recboot/README.md:58-64`), except via the explicit
  `--take-fallback` rename. The other system keeps its firmware entry
  if it has one; a fallback-only boot breaks.
- Fix: for the fallback path, ownership should be path/copy based
  (equals our current `.previous`/loader) not shipped-hash based;
  reserve shipped-hash ownership for the legacy `EFI/systemd/` case,
  which already has the entries-present guard (`loader.rs:226-251`).

### EMBER-INSTALL-11 — Manual install docs omit `--expect`, the binding recpart's own README requires

- Severity: Low
- Confidence: confirmed-by-code
- Evidence:
  - `tools/recpart/README.md:138-147` — without `--expect`, "a disk
    swapped since the confirm page (`/dev/sdb` now another disk) is
    what gets erased"; frontends must pass it.
  - `docs/content/src/install.ts:235` — the manual command the guide
    prints is `recpart apply --disk … --confirm DESTROY` (dry-run
    preview only); no `--expect`.
  - The TUI does pass it (`tools/tui/apps/install/disk-plan/src/app/
    plan-runner.ts:54-74`), so the gap is only the by-hand path the
    docs teach.
- Impact: between the dry-run preview and the real apply, a replugged
  USB disk renumbering devices makes apply erase the newly-numbered
  device at the same path. `DESTROY` is the only remaining guard.
- Fix: teach `plan --json > file` + `apply --expect file` in the disk
  page, or make the guide's apply command bind the reviewed plan.

### EMBER-INSTALL-12 — `audit=1`/`lockdown=integrity` reach fresh installs only; updated systems need manual edits in up to six entries

- Severity: Low
- Confidence: confirmed-by-code
- Evidence:
  - Fresh install: `plan.rs:922-942` appends `audit=1` (both modes) and
    `lockdown=integrity` (`Desktop::None`, i.e. EmberOS), honouring an
    explicit caller choice. Correct as far as it goes.
  - Update: entries are rewritten from the source entry's options
    (`tools/recab/src/boot.rs:630-647` `copy_slot`,
    `:653-682` `install_boot_files`), so a 1.1→1.2 update keeps 1.1
    options. `docs/website/src/releases/emberos-1.2.json:45` discloses
    this but says add the options "to the entry's `options` line"
    (singular). An A/B slot has three entries (normal, shipped, safe;
    `boot.rs:523-538`) × two slots = six files under
    `/boot/loader/entries/`; editing one leaves the others — including
    the trial root's entries the machine may actually boot — without
    audit/lockdown.
  - I verified `auditd` and its rules are in the release base
    (`multi-user.target.wants/auditd.service`,
    `etc/audit/rules.d/10-base.rules` in base.tar.zst), so the gap is
    purely the kernel cmdline defaults on updated systems.
- Impact: EmberOS 1.1 systems updated to 1.2 — the headline tested
  update — run without kernel auditing and integrity lockdown unless
  the operator hand-edits up to six ESP text files; the release note's
  instruction under-specifies this.
- Fix: have the update path add the missing headless defaults when
  writing new slot entries (preserving an explicit `audit=0`/
  `lockdown=none`), or list all six entry files in the release note.

### EMBER-INSTALL-13 — Fresh EmberOS install is console-only by default; SSH is off and the release text implies otherwise

- Severity: Low
- Confidence: confirmed-by-artifact
- Evidence:
  - `distro/builder/os-recipes/installed-system.rhai:94-97` — "sshd is
    installed but starts only when the user enables it"; base.tar.zst
    contains `sshd.service` but no `*.wants` enablement symlink
    (artifact listing).
  - Boot-setup preselects nothing: `tools/tui/apps/install/boot-setup/
    src/presentation/use-boot.ts:34` `services: target?.earlierServices
    ?? []`.
  - recweb socket is enabled by its recipe but the firewall leaves
    9090 closed (`recipes/web-console.rhai:40`,
    `recipes/firewall.rhai:63-68`; asserted by
    `testing/install-tests/test-scripts/test-installed-boot.sh:95-98`).
  - `docs/website/src/releases/emberos-1.2.json:10` "administered over
    SSH and the recweb web console" and `:37` "Log in at the text
    console or over SSH" — with no mention that SSH must first be
    ticked in the boot step. (The deeper docs do say so:
    `07-post-installation.ts:29`, `05-emberos.ts:47`.)
  - `testing/gate.toml:35-38` — "Wanted, not yet a scenario: EmberOS
    server checks (sshd enabled via the boot step, port 9090 open on a
    fresh system and recweb installed …)".
- Impact: a headless EmberOS installed without ticking `sshd` (easy to
  miss; nothing preselects or recommends it in the flow) has **no**
  remote access path — SSH off, recweb firewalled — contradicting the
  release page and the "your AI works over SSH" premise
  (`05-emberos.ts:10`). The tick-it-yourself path itself is also
  ungated (no scenario boots a fresh EmberOS with sshd listening).
- Fix: preselect `sshd` for headless profiles in boot-setup (or enable
  it in the Ember base), correct release-page install step 5, and add
  the wanted scenario.

## Verified correct

Checks that were read (and, where gated, run) and passed:

- **Slot-B protection (the 1.0 disaster class).** Structural check
  (same disk, GPT Linux type, exact size) in recsetup plan and again
  right before the boot step (`plan.rs:114-143`, `apply.rs:117-128`),
  full content check in `recab` (`slot_b.rs:50-120`: blank / recpart's
  empty ext4 / earlier copy of this install / recorded retry), and
  `--slot-b-erase` requires the partition's exact PARTUUID
  (`plan.rs:116-137`). `install-guards` (gated, pass) proves a Windows-
  type and a data-bearing ext4 partition named as root B are refused
  and byte-identical afterwards. Record reuse on retry
  (`slot_b.rs:75-77`) is bounded by the installation-record root
  comparison (`installation.rs:231-239`) and the PARTUUID re-read
  before the copy (`installation.rs:312-322`).
- **Mid-install resume design.** `recsetup` progress
  (`progress.rs:114-217`): passwords never stored, passwords step always
  re-runs, `recab init` step never counts as done, unfinished-config
  blocks boot (`:333-344`, exercised by install-guards' SIGKILL test),
  residue of an earlier attempt is refused-or-warned with undo
  commands (`:426-473`). A/B failure after entries are classified
  partial with "run the same recab init again"
  (`installation.rs:378-383`).
- **Shared ESP / fallback.** Foreign fallback left byte-identical,
  `EFI/other/` kept, system boots via its own firmware entry;
  efivars-read-only refusal with the exact remediation text, and
  `--take-fallback` renames (never deletes) to
  `BOOTX64.EFI.<id>-saved` — all asserted in
  `shared_esp_foreign_fallback.rs:65-157` (gated for Ember A/B, pass).
  Firmware entries are only written for files verified to be
  systemd-boot (`firmware.rs:245-256`), foreign entries keep their
  relative order (`:308-320`), ESP is mounted `umask=0077` by both
  recpart (`exec.rs:862-879`) and recfstab
  (`fstab.rs:478-493`).
- **LUKS construction.** Passphrase never on argv/in JSON, copied to
  `/run/recpart` 0600 and deleted on every exit path
  (`passphrase.rs:291-351`, `exec.rs:164-297`); slots 0/1 Argon2id
  (1 GiB cap, `--iter-time 2000`, `exec.rs:526-620`); recovery key is
  64 modhex letters (~256-bit, `passphrase.rs:31,275-278`); untypeable
  passphrases (control chars, >512 bytes) refused (`:43-90`); encrypted
  scenario (gated, both modes, pass) verifies per-slot secrets, wrong-
  passphrase refusal, recovery-key boot, German-keymap US-keyboard
  prompt behaviour, one-prompt A/B with disk key opening root B and
  /var, and no secret in clear on the raw ESP. Mixed plain/encrypted
  A/B+state is refused (`installation.rs:175-193`).
- **Offline `--parts-from` and default set.** Signed manifest verified
  with serial pinned to the medium (`release.rs:418-477`), part size
  and SHA-256 checked before merge (`parts.rs:341-378`), tar entries
  confined (no absolute/`..` paths, symlink targets must stay inside,
  no device/fifo entries: `parts.rs:490-666`), fetch failure reports
  still-missing parts with sizes and the way forward
  (`apply.rs:298-356`, tested at `install.rs:202-214`). Ember's gated
  desktop-flavour install proves the server set (`network, firewall,
  manuals, filesystems, web-console, backup`) lands with receipts on a
  1.2 A/B install; measured base unpacked size from the release
  base.tar.zst is 2,014,856,134 bytes / 21,698 entries, well inside
  the 8 GiB minimum slot.
- **Root sizing defaults.** A/B template: 12 GiB roots shrinking in
  256 MiB steps, 8 GiB floor, 8 GiB state floor, 25,602 MiB minimum
  disk, roots forced equal (`policy.rs:94-147,217-264,339-354`);
  manual layouts check the same minimums plus alignment
  (`manual.rs:711-870`). The 5,385 MiB installed-size derivation is
  documented in-code (`policy.rs:121-137`) and is conservative for
  EmberOS.
- **recpart safety rails.** Destructive apply needs the `DESTROY`
  token (`exec.rs:483-495`), preflight refuses mounted/in-use disks
  (holders, swap, exclusive open: `preflight.rs:246-352`), whole-disk
  signatures are listed for wipe confirmation (`inspect.rs:196-283`),
  `--expect` binds apply to the reviewed plan by JSON comparison
  (`cli.rs:390-483`) and the TUI passes it. `recstrap` guards
  (protected path on canonical path, host-root-filesystem by device
  number, mountpoint/empty, exact-size space check before copying:
  `guards.rs:87-111`, `rootfs.rs:86-97`) are as documented.
- **Audit/lockdown on fresh installs.** `audit=1` always and
  `lockdown=integrity` for headless targets are appended unless the
  caller chose otherwise (`plan.rs:922-942`), auditd is enabled in the
  shipped base (artifact above), and `recboot status` reports the
  lockdown level (`tools/recboot/src/main.rs:248-251`). Gaps are only
  on the update path (EMBER-INSTALL-12).

## Scope notes

- `tools/recsetup` does not exist as a crate; recsetup lives in
  `tools/recstrap/src/bin/recsetup/` and was audited there.
- EmberOS VM gate cells relevant here all pass at the release commit
  (install ab/mutable, encrypted ab/mutable, install-guards,
  shared-esp-foreign-fallback, test-installed-boot incl. desktop
  flavour). No real-hardware records exist (disclosed
  `hardware-unverified`); firmware-entry/ESP findings above are
  code-confirmed but their on-hardware frequency is
  needs-hardware.
- Known disclosed limits (no-revocation, Secure Boot off/UEFI-only,
  VM-only, plain signing key, 1.0 installer) were treated as
  background per the audit context and are not re-reported except
  where install-specific consequences above extend them
  (EMBER-INSTALL-4, -12).
