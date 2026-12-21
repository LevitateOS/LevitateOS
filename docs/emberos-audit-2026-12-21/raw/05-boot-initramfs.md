# EmberOS 1.2 serial 3 — adversarial audit 05: boot chain and initramfs

Scope: `tools/recinit` (templates, install/tiny builders, modules, microcode,
inspect), `tools/recboot` (ESP, loader, firmware, Secure Boot reporting),
`tools/recuki`, `tools/recstrap` (recfstab/recsetup boot options), the boot
parts of `tools/recab`/`tools/recupdate` that recinit/recboot feed
(`entry.rs`, `boot.rs`), `distro/builder` (`release.rs`, `release_media.rs`,
`microcode.rs`, `parts.rs`), kernel config
(`distro/variants/_shared/kconfig`, Ember 6.18.70-ember build `.config`),
tests (`testing/install-tests`), and the published artifact
`.artifacts/out/ember/releases/release/A2cvRiaBjU95lOUI/`
(ISO UKIs, loose `boot/vmlinuz`, `initramfs-installed.img`,
`initramfs-live.cpio.gz`, `microcode.img`, release `boot.tar.zst`).

Date: 2026-12-21. Target checkout `lev-wt/final` @ `4daac15f`
(release source commit `c0f734b9` per `release.json`).

Known disclosed limits taken as given (Secure Boot off, no revocation, no
real server hardware, VM-only gate) except where the *consequence* below is
undisclosed or wider than the disclosure.

---

## EMBER-BOOT-1 — One cmdline token disables module-signature enforcement *and* kexec disabling, and it persists across installs/updates

- Severity: Medium
- Confidence: confirmed-by-code
- Evidence:
  - `tools/recinit/templates/init_installed.template:264-279` and
    `init_tiny.template:56-71`: `case " $(cat /proc/cmdline) "` matching
    `*" module.sig_enforce=0 "*` takes a branch that logs to kmsg and skips
    *both* writes — sig_enforce stays at its kernel default and
    `kexec_load_disabled` is never set. The two protections are coupled to
    one token.
  - Kernel default is fail-open (see EMBER-BOOT-2): build config
    `.artifacts/kernel/ember/6.18.70-ember/build/.config:997`
    `# CONFIG_MODULE_SIG_FORCE is not set`, and 6.18.70
    `kernel/module/signing.c:22-23`
    `static bool sig_enforce = IS_ENABLED(CONFIG_MODULE_SIG_FORCE);`
    `module_param(sig_enforce, bool_enable_only, 0644);`
    So with the token present, enforcement is off for the whole boot.
  - Persistence: recab's own-option denylist
    `tools/recab/src/entry.rs:30-38,159-169` (`OWN_OPTIONS`,
    `extra_options()`) strips `root=`, `rootflags=`, `init=`, `rdinit=`,
    `recab.`, `rd.emergency=` from caller-supplied options but **not**
    `module.sig_enforce=` (nor `lockdown=`). A/B updates copy the from-root's
    options verbatim into the to-root's entries
    (`tools/recab/src/boot.rs:653-676` `install_boot_files` →
    `write_slot(..., &entry.options(), true)`), so the token propagates
    slot-to-slot indefinitely. recsetup builds entry options from a
    caller-supplied `options` string plus server defaults
    (`tools/recstrap/src/bin/recsetup/plan.rs:921-955`: audit, lockdown,
    keymap) with no filter on this token.
  - Release notes present it as a benign opt-out:
    `docs/website/src/releases/emberos-1.2.json` ("unless
    `module.sig_enforce=0` is on the command line") — the kexec coupling and
    the update-propagation are not mentioned.
- Impact / attack path: Anyone/agent who can add one word to a boot entry
  (root on the running system can write the ESP; the installer/CLI
  `--options` path accepts it) permanently disables both protections on
  every later boot: unsigned modules load as kernel code (defeating the
  read-only block-device lock on the booted A/B root and the Landlock
  boundary around Recipe), and `kexec_load` can replace the kernel without
  reboot. Within this system's own threat model (an administering agent's
  mistakes must be undoable via the other root) an agent following generic
  "fix driver loading" advice silently removes the guardrail for all future
  boots, with only a kmsg line (invisible under `loglevel=3`, see next).
- Recommended fix: Set `CONFIG_MODULE_SIG_FORCE=y` (with
  `bool_enable_only`, a cmdline `=0` is then rejected with `-EROFS` once
  true). Decouple kexec disabling from the sig token in both templates
  (always write `kexec_load_disabled=1`). Add `module.sig_enforce` and
  `lockdown` to `OWN_OPTIONS` in `entry.rs` so installs/updates cannot
  persist them via `--options`.

## EMBER-BOOT-2 — Enforcement is fail-open: kernel defaults off, init-script writes are warnings only, one failure path is silent

- Severity: Medium
- Confidence: confirmed-by-code / confirmed-by-artifact
- Evidence:
  - `distro/variants/_shared/kconfig:610-617`: `CONFIG_SECURITY_LOCKDOWN_LSM=y`,
    `CONFIG_LOCK_DOWN_KERNEL_FORCE_NONE=y` (line 612),
    `CONFIG_MODULE_SIG=y`, `CONFIG_MODULE_SIG_ALL=y`,
    `CONFIG_MODULE_SIG_SHA512=y` — and no `CONFIG_MODULE_SIG_FORCE` anywhere
    in `_shared/kconfig` or `distro/variants/ember/kconfig`. Build
    `.config:997` confirms unset; lockdown source
    (`security/lockdown/lockdown.c`) only locks down if
    `FORCE_INTEGRITY`/`FORCE_CONFIDENTIALITY` or a `lockdown=` cmdline word
    is present.
  - Both templates treat a failed enable as non-fatal by design
    ("A failure is a warning, never the end of the boot",
    `init_installed.template:261-263`):
    `init_installed.template:268-277`, `init_tiny.template:60-69`. The
    sig_enforce warning goes through `msg()` → `/dev/kmsg` while installed
    and live entries boot `quiet loglevel=3`
    (`tools/recab/src/entry.rs:23`, `distro/builder/src/release.rs:80-89`),
    so it never reaches the console. The kexec branch has **no else**: if
    `/proc/sys/kernel/kexec_load_disabled` is absent/not writable
    (e.g. sysctl registration changed, `CONFIG_KEXEC` dropped), nothing is
    logged at all (`init_installed.template:274-277`).
  - `lockdown=integrity` likewise exists only as a cmdline word added by
    recsetup for headless profiles (`plan.rs:930-942`); `recab init`
    directly, the live UKIs (`release.rs:69-105` `kernel_cmdline`: consoles,
    audit, loglevel, role word — no lockdown), and pre-1.2-updated systems
    (release notes concede options are kept) boot with lockdown `none`.
- Impact: The headline hardening ("enforces signed modules and disables
  kexec before loading boot modules") rests entirely on two busybox writes
  succeeding in the initramfs. Any kernel/config/sysfs regression boots a
  production server with enforcement off and no visible signal; the VM
  test (`test-installed-boot.sh`, "Kernel module signatures are enforced at
  boot") catches it in the gate's fixed config but nothing at runtime
  (recboot status reports lockdown level, but nothing alerts when
  sig_enforce/kexec are off on an installed Ember boot).
- Recommended fix: `CONFIG_MODULE_SIG_FORCE=y` and
  `CONFIG_LOCK_DOWN_KERNEL_FORCE_INTEGRITY=y` in the shared kconfig
  (cmdline `lockdown=none` still overrides the early param unless forced —
  decide explicitly), so the kernel defaults are enforced before /init.
  Make the initramfs writes fail closed (`fail()`), or at minimum `say()`
  (console) on failure including the absent-file case; verify by reading
  back `/sys/module/module/parameters/sig_enforce` and
  `/proc/sys/kernel/kexec_load_disabled` after writing.

## EMBER-BOOT-3 — Unauthenticated root shell in the installed initramfs on any default-entry failure, including on the serial console

- Severity: Medium
- Confidence: confirmed-by-code
- Evidence:
  - `init_installed.template:175-188`: `fail()` reboots only if
    `FAIL_REBOOT` (`rd.emergency=reboot`) is set; otherwise
    `exec busybox sh` — a root shell with no password check (the initramfs
    knows nothing of the installed system's accounts, by design,
    template header lines 2-6).
  - Default entries deliberately never carry the reboot word:
    `tools/recab/src/entry.rs:40-46` ("The default root's entries never
    carry it, so a real disk problem there keeps the shell for repair");
    only trial/non-default entries get it (`TRIAL_OPTION`).
  - LUKS exhaustion reaches the same path:
    `ask_passphrase` gives up after 6 tries (`init_installed.template:139-173`),
    `open_luks` returns false, root unlock failure calls `fail()`
    (`:328-329`). The shell has `cryptsetup`, `blkid`, `e2fsck` and raw
    device access, indefinitely (no timeout).
  - Live init is the same shape: `init_tiny.template:37-41`
    `emergency_shell()` → `exec busybox sh` on every failure after medium
    mount, and the published ISO ships a whole "(Emergency)" UKI whose
    cmdline adds the `emergency` token (`release.rs:31,44`;
    measured in artifact `.cmdline` of `emberos-emergency.efi`).
- Impact: On a headless EmberOS server the serial console (`console=ttyS0,115200n8`
  is in the installer's console options and the gate's encrypted scenario)
  is reachable via BMC SOL / management network, a weaker boundary than
  root login. Anyone reaching it at the moment of a boot failure — or who
  can *cause* one (wrong passphrase ×6, detached/unplugged disk, corrupt
  entry) — gets an unauthenticated initramfs root shell instead of a
  reboot or a password prompt. At minimum it is an indefinite boot DoS.
  The repair-shell rationale is documented in code but the exposure
  (console = network-reachable serial on the server product) is not in
  the release limits.
- Recommended fix: Offer an authenticated rescue (e.g. require the root
  password from the mounted rootfs's `/etc/shadow` copied into the
  initramfs, cryptsetup-style) before `exec busybox sh` on installed
  media; or default installed entries to `rd.emergency=reboot` with a
  timed shell (e.g. 120 s) on serial. Document the console-trust
  assumption in the server release limits if it is kept.

## EMBER-BOOT-4 — Installed boot chain on the ESP has no integrity at all: loose unsigned kernel+initramfs, fake LUKS prompt captures the passphrase

- Severity: High (root cause partly disclosed as "Secure Boot off"; the installed-entry form and LUKS consequence are not)
- Confidence: confirmed-by-code / confirmed-by-artifact
- Evidence:
  - Installed entries are plain `linux`/`initrd` file references generated
    by `tools/recab/src/entry.rs:189-228` (`Entry::new` writes
    `linux /<dir>/vmlinuz`, `initrd /<dir>/initramfs.img`,
    `options root=PARTUUID=...`). No UKI, no hash, no signature is
    involved on the installed ESP — unlike the live ISO, whose entries
    point at UKIs (`release.rs:309-320`).
  - Artifact measurement: `EFI/Linux/emberos-{live,emergency,debug}.efi`
    and `EFI/BOOT/BOOTX64.EFI` in the published ISO all have PE security
    directory (certificate table) VA/size `0/0` — unsigned. `recuki`
    signing is optional/off by default (`tools/recuki/src/lib.rs:6-11,236-241`)
    and the release build only signs when both env vars are set
    (`release.rs:339-342,541-569`); they were not for this release.
  - The ESP is vfat; runtime privacy is only `umask=0077` via the
    generated fstab (`tools/recstrap/src/fstab.rs:478-495`,
    `tools/recboot/src/loader.rs:526-567`), which any other OS, a live
    USB, or physical access bypasses — vfat has no integrity/authentication.
  - The LUKS passphrase (and recovery key) is typed into the *initramfs*
    binary on the ESP (`init_installed.template:79-173`); a replaced
    `initramfs.img` can prompt identically, record keys (to the ESP/other
    partition), then boot the real system.
- Impact: Classic evil-maid chain, specifically potent here because the
  flagship encryption feature's secret is entered into the least-protected
  file in the chain. A few minutes of unattended physical access (or any
  secondary boot with ESP write) yields the LUKS passphrase/recovery key
  and persistent boot control, while `limits.json`'s `uefi-only` entry
  only says "Secure Boot disabled (boot binaries are unsigned)" without
  the passphrase-capture consequence for encrypted installs.
- Recommended fix: Generate installed entries as UKIs and sign them
  (recuki path already exists; `recab` write path would need a UKI entry
  kind), with Secure Boot signing mandatory for encrypted installs; until
  then, state the evil-maid/LUKS limit explicitly in `limits.json` and
  the encrypted-install docs. (Firmware `BootOrder`/fallback entries in
  `tools/recboot/src/firmware.rs` are likewise unsigned descriptions —
  acceptable only under the same documented assumption.)

## EMBER-BOOT-5 — Install/update "tailoring" strips the other CPU vendor's microcode and all but two keymaps, with no re-verification of the rewritten initramfs

- Severity: Medium
- Confidence: confirmed-by-code / confirmed-by-artifact; cross-vendor impact needs-hardware
- Evidence:
  - `tools/recinit/src/microcode.rs:289-454` `tailor_initramfs_for_host`:
    drops the non-host vendor's `kernel/x86/microcode/*.bin` member from
    the early prefix (lines 354-372) and, when a keymap is configured,
    drops every `usr/share/recinit/kmaps/*.bmap` except `us.bmap` and
    `<keymap>.bmap` (lines 423-434), re-gzipping the result.
  - Callers install the tailored file without re-inspecting it:
    `tools/recab/src/boot.rs:481-505` (`write_slot`) and
    `tools/recupdate/src/boot.rs:407-430` rename `.initramfs.img.tailored`
    into place on `Ok(true)`; on `Err`/`Ok(false)` they silently copy the
    original. The strict whole-archive validator
    (`tools/recinit/src/installed.rs:187-347` `inspect_installed`, used by
    the builder's `require_installed` in `distro/builder/src/microcode.rs:170-175`
    and by recab/recupdate LUKS checks) is never run on the tailored bytes.
    The tailoring parser itself is lenient (`unwrap_or("")`, `parse_ok`
    flags, lines 301-353, 389-435).
  - Late loading is off, so stripped microcode never loads later: build
    `.config` `# CONFIG_MICROCODE_LATE_LOADING is not set`;
    `distro/builder/src/microcode.rs:1-6` ("Late loading is off in the
    kernel, so without this the microcode never loads").
  - Keymap selection is a raw string read from `etc/vconsole.conf` /
    `etc/conf.d/loadkeys` (`microcode.rs:253-277` `configured_keymap`),
    passed to the entries as `recinit.keymap=<name>`
    (`plan.rs:943-953`); the init falls back to US with a console warning
    if `<name>.bmap` is absent (`init_installed.template:232-240`).
- Impact: (a) A disk installed/tailored on Intel and moved to an AMD
  server (or vice versa — a normal server-repair/disaster-recovery move)
  boots forever without early CPU microcode security fixes, with no
  warning anywhere. (b) If the configured keymap name does not match a
  bundled `.bmap` (renamed layout, path-y name), tailoring keeps only
  `us` and the LUKS prompt's alternating-try logic
  (`init_installed.template:163-167`) can never type a non-US passphrase —
  encrypted system becomes unbootable without recovery key. (c) A
  tailor bug/corrupt rewrite is discovered only at next boot.
- Recommended fix: Re-run `inspect_installed` (strict mode, incl.
  microcode-vendor check appropriate to the host) on the tailored file
  before renaming it into place, and verify the kept keymap file exists;
  warn prominently (install-time, not boot-time) that the image is
  host-tailored, or keep both vendors and filter keymaps only. Log the
  tailoring decision in the install record.

## EMBER-BOOT-6 — `repair-modes` executes the booted root's own Recipe binary, read-write, before the A/B lock — existence checks only

- Severity: Medium
- Confidence: confirmed-by-code
- Evidence: `init_installed.template:350-407`. Before locking an immutable
  root (blockdev `--setro` is at `:411-413`, after repair), the init
  remounts the root read-write and runs, via chroot,
  `timeout -k 5 30 /usr/bin/recipe --system --root / repair-modes`
  (`:391-392`) whenever `usr/bin/recipe` and `usr/lib/recipe/system.json`
  exist and the mark `usr/lib/recipe/modes-checked` does not (`:387-388`).
  No hash/signature of the recipe binary against the receipt is checked
  anywhere in the template. Chroot is not a privilege boundary: the
  process runs as initramfs root with access to all block devices, the
  ESP, and `usr/lib/recab/disk.key` inside the rootfs (the slot-2 key that
  opens `/var` and the other root, `init_installed.template:444,859`).
  If the mark is never written, this repeats for 30+5 s at *every* boot.
- Impact: A tampered or buggy trial/update root (the exact object A/B
  rollback exists to distrust) gets arbitrary code execution in the
  initramfs, before any of the locked-root protections engage, able to
  write the *other* root and shared `/var` directly via `/dev` — defeating
  the isolation rollback depends on. A merely hung recipe adds a
  permanent ≥30 s boot delay per boot until repaired. (A tampered root's
  `/sbin/init` would run later anyway; the difference is pre-lock timing,
  unrestricted device access, and that it executes even on a root the
  system is about to roll back from.)
- Recommended fix: Verify the recipe binary against a hash/signature in
  the receipt (or in the initramfs) before executing; run it with dropped
  fds, `chroot`+`setpriv` restrictions and no access to other block
  devices (device allowlist / private mount namespace with other disks
  unmounted or masked); bound retries (record an attempt mark) so a
  failing repair cannot tax every boot.

## EMBER-BOOT-7 — Kernel signing key is a build-time autogenerated, 100-year, effectively irrevocable key kept in the builder's artifact tree

- Severity: Medium
- Confidence: confirmed-by-artifact / confirmed-by-code (private key contents not read)
- Evidence:
  - Build `.config`: `CONFIG_MODULE_SIG_KEY="certs/signing_key.pem"`,
    `CONFIG_SYSTEM_TRUSTED_KEYRING=y`, `CONFIG_MODULE_SIG_ALL=y`.
    Per-kernel-build generation is the upstream default this config keeps.
  - Public certificate of the Ember build
    (`.artifacts/kernel/ember/6.18.70-ember/build/certs/signing_key.x509`,
    read via `openssl x509` on the public cert only):
    `subject=CN=Build time autogenerated kernel key`,
    `notBefore=Dec 21 04:08:32 2026 GMT`, `notAfter=Nov 27 04:08:32 2126 GMT`
    (100 years), SHA256 fingerprint `C5:57:9D:9E:86:89:78:15:DA:9E:3C:BF:C2:33:CA:51:E8:35:D9:49:66:F7:2A:31:26:72:4E:DC:86:9D:22:04`.
    A `signing_key.pem` file is present alongside it in the builder's
    `.artifacts/kernel/ember/6.18.70-ember/build/certs/` tree (directory
    listing only; contents not read).
  - `distro/builder/os-recipes/linux.rhai:65-90` copies only `.config`,
    `.config.kconfig-hash`, `kernel.release` into the published bundle —
    the key stays with whoever built the (prebuilt) kernel. Modules are
    signed with it (verified: initramfs `.ko`s and rootfs `.ko.zst`s carry
    `~Module signature appended~`), and enforcement (EMBER-BOOT-1/2)
    trusts exactly this keyring.
- Impact: Possession of one builder's `signing_key.pem` = ability to sign
  arbitrary modules accepted as trusted kernel code on every system
  running that kernel build, for a century, with no revocation mechanism
  (disclosed `no-revocation` compounds this). Prebuilt-kernel reuse makes
  one key's blast radius span every release built from it.
- Recommended fix: Treat the key as a release-signing asset: generate it
  once per kernel line under owner custody (not per-build in a scratch
  tree), document custody/rotation, shorten validity, and plan
  `CONFIG_SYSTEM_REVOCATION_KEYS` support so a leaked key can be revoked
  by a kernel update. At minimum, delete/protect build-tree key material
  in the release pipeline and state the residual risk in the limits.

## EMBER-BOOT-8 — Live init lacks the installed init's kernel-release check, and both inits treat module-load failure as a warning; live medium lookup has no ambiguity check

- Severity: Low
- Confidence: confirmed-by-code (findfs duplicate behaviour needs-runtime)
- Evidence:
  - Installed init fails closed on kernel/initramfs mismatch:
    `init_installed.template:227`. The live template
    (`init_tiny.template`, whole file) contains no `uname -r` comparison;
    `KERNEL_RELEASE` is used only to build insmod paths (`:76-83`), and
    insmod failures are warnings (`*exists*` suppressed, everything else
    `msg WARNING`). Same warning-only handling in the installed init's
    `load_modules` (`init_installed.template:244-254`).
  - Medium selection differs in strictness: installed `find_device`
    (`init_installed.template:284-289`) fails the boot if a PARTUUID/UUID/
    LABEL matches more than one device. Live init
    (`init_tiny.template:97-110`) takes whatever `busybox findfs
    "LABEL=$ROOT_LABEL"` returns, with no duplicate check (two
    `EMBEROS`-labelled media → arbitrary first), then mounts any
    `/live/filesystem.erofs` it finds — payloads carry no integrity check
    in the init itself.
- Impact: A mismatched UKI (builder bug, hand-assembled medium, tampered
  live ESP) boots degraded or fails late and confusingly instead of
  immediately; duplicate-labelled media can boot the wrong (e.g. older
  serial) live system. Installed-boot parity shows the stricter pattern
  was known and applied only there.
- Recommended fix: Add the same `uname -r` check to the tiny template;
  fail the boot (or at least the live boot) when a boot-critical module
  fails to load; apply the multiple-match failure to the live medium
  search, or verify a serial/manifest on the medium before mounting its
  payloads.

## EMBER-BOOT-9 — Boot-menu editor is only disabled on a freshly created `loader.conf`; fixed 30 s device deadline and no multipath for a server OS

- Severity: Low
- Confidence: confirmed-by-code; deadline/multipath impact needs-hardware
- Evidence:
  - `tools/recab/src/entry.rs:389-403` `loader_with_default`: `editor 0`
    and `timeout 5` are added only when the file is newly created
    (`text is None`); an existing `loader.conf` (shared ESP, 1.0 install,
    another OS) keeps its lines. The ISO's loader.conf
    (`tools/reciso/src/lib.rs:349`) has `timeout 5` but deliberately no
    `editor 0`.
  - `tools/recinit/src/live.rs:134` `MEDIA_DEADLINE_SECS = 30` is baked
    into both templates (root wait `init_installed.template:303,315,433`;
    medium wait `init_tiny.template:102`) with no cmdline override.
  - Ember build `.config`: `# CONFIG_DM_MULTIPATH is not set`;
    initramfs storage presets (`tools/recinit/src/modules.rs:59-92`) have
    no multipath/LVM entries (README states "no LVM" for the installed
    init). Server targets with slow HBA/SAS enumeration (>30 s) or
    multipath roots cannot boot the installed initramfs.
- Impact: On a pre-existing ESP an unattended console user can still open
  the systemd-boot editor and add e.g. `module.sig_enforce=0` or
  `rdinit=` (compounding EMBER-BOOT-1/3) — "the installed loader does not
  allow editing" (`release.rs:65-66`) is only true for fresh ESPs. Slow
  or multipath server storage fails to an emergency shell after 30 s.
  Neither limit is in the release limits (only generic `vm-only`).
- Recommended fix: Always ensure `editor 0` (and an explicit timeout) in
  loader.conf at install/update (idempotent rewrite, preserving other
  keys). Make the device deadline a cmdline-tunable with a larger server
  default, and either add dm-multipath modules to the installed preset
  or document "no multipath/LVM roots" in the Ember limits.

---

## Verified correct

- **Module signing is real in the artifact, and enforcement ordering is
  right.** All 9 `.ko` files in the published installed initramfs and
  sampled rootfs `.ko.zst` modules (decompressed) end with
  `~Module signature appended~`. Both templates set sig_enforce and
  `kexec_load_disabled` *before* any `insmod`
  (`init_tiny.template:52-83`, `init_installed.template:261-280`), and in
  kernel 6.18.70 both are one-way (`bool_enable_only` in
  `kernel/module/signing.c:23` + `kernel/params.c:336-358` rejects
  unset-once-set; `kexec_load_disabled` is `proc_dointvec_minmax` 1..1 in
  `kernel/kexec_core.c:1092-1100`) — so *within* a boot, root cannot undo
  them. Gate test `test-installed-boot.sh` asserts
  `sig_enforce=Y`, `kexec_load_disabled=1`, `[integrity]` lockdown on
  Ember and passed in report `20261221T092554Z`.
- **Kernel/initramfs pairing (installed).** Artifact init carries
  `# recab-kernel-release=6.18.70-ember` matching `vmlinuz`
  (6.18.70-ember), and the init fails the boot on mismatch
  (`init_installed.template:227`).
- **Microcode prefix present and checked at build.** Published live and
  installed initramfs both start with an uncompressed newc prefix holding
  `AuthenticAMD.bin` (304,866 B) and `GenuineIntel.bin` (18,317,312 B);
  builder `require_built`/`require_installed`
  (`distro/builder/src/microcode.rs:149-175`) refuses a missing vendor, and
  `parse_prefix` (`tools/recinit/src/microcode.rs:25-105`) refuses any
  non-vendor member hiding in front of the gzip stream. The strict
  `inspect_installed` parser (`installed.rs:187-347`) rejects duplicates,
  unsafe names, non-zero trailer tails, trailing gzip data, oversize
  streams, and non-executable/markerless `/init`.
- **Root/state identity handling (installed).** PARTUUID ambiguity fails
  closed (`init_installed.template:284-289`); slot-marker fields are
  format-validated before use (`:422-438`, `:836-851`), including
  root≠/var and root≠other checks; `rootflags=rw` is refused on immutable
  roots (`:221-225`); the other root never stops the boot (`:833-884`).
- **LUKS flow basics.** Disk-key slot 2 is consistent across recpart
  (`tools/recpart/src/exec.rs:559-588`), the template
  (`--key-slot 2`, `:83`) and recab (`tools/recab/src/luks.rs:45-51`).
  Prompt: 6 tries/console, printk lowered during typing and restored
  (`:93-94,123`), all named consoles asked in parallel, first success
  wins. Keymaps: only `[A-Za-z0-9._-]` names accepted from cmdline
  (`:212-216`), `us.bmap` presence enforced at build
  (`tools/recinit/src/install.rs:370-375`). The gate's `encrypted`
  scenario passed for both A/B and mutable (wrong passphrase refused,
  recovery key opens, German-keymap alternating tries open, no secret
  material found on ESP/disk afterwards).
- **A/B trial fallback logic.** `panic=10` on all entries
  (`entry.rs:17`), trial entries carry `rd.emergency=reboot`, one-shot
  picks are consumed by systemd-boot, and `make_default` ordering
  (`tools/recab/src/boot.rs:406-449`) only marks the other root trial
  once the booted root really is default. Initramfs failure on a trial
  boot therefore reboots into the default root instead of shelling.
- **ESP handling in recboot/recstrap.** Loader writes are temp-and-rename
  with read-back comparison (`loader.rs:278-291`); refresh refuses when
  the ESP lacks room for the rewrite set and keeps the old loader as
  `.previous` (`loader.rs:408-464`); foreign fallback loaders are moved
  aside, never deleted (`:295-335`), with a claimed-by-other-firmware
  check (`:259-274`); install-time ESP check verifies vfat + ESP partition
  type (`esp.rs:74-133`); generated fstab mounts the ESP `umask=0077`
  (`fstab.rs:478-495`). The published loader hash
  `df0d281c…` matches the `emberos` line in `tools/recboot/shipped-loaders`,
  and the release builder refuses an unlisted loader for the `release`
  product (`release.rs:343-351,576-621`).
- **Live media hygiene.** Artifact UKI `.cmdline` sections measured from
  the ISO match the builder's tokens per role; the release-media gate
  (`distro/builder/src/release_media.rs`) extracts each UKI's `.initrd`
  and refuses test hooks (BOOT_INJECT tree/label, forced `video=`) in
  release media; recinit's own check (`tiny.rs:194-220`) refuses a
  release `/init` containing `BOOT_INJECT` or `/test-hooks`.
- **Settings-overlay path safety (spot-checked).** Request paths are
  validated (`settings_path_ok`, rejects `..`/`.`/absolute/empty
  components), symlink traversal out of the overlay upper is refused
  (`inside_upper`, `aside_way_clear`), saved-uppers are digit-serialised
  and symlink-checked, and moved-path listing precedes the move
  (`init_installed.template:497-720`). No escape found.
- **CPIO builder hygiene.** Entries are root-owned, mtime 0, sorted,
  device nodes refused, modes preserved from the build tree with tools
  forced to `0755` (`cpio.rs:113-158`, `install.rs:293`); build is
  reproducible in the tiny-initramfs test
  (`tools/recinit/tests/build_tiny.rs`).
