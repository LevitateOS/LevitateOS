# EmberOS adversarial swarm audit

Date: 2026-12-21.
Target: published EmberOS 1.2, serial 3 (`emberos-3` in `LevitateOS/releases`),
built from source commit `c0f734b9508b19a98dd2ac2b316e7c6e66479005`.
Local release folder: `.artifacts/out/ember/releases/release/A2cvRiaBjU95lOUI/`.
Gate reports: `20261221T092554Z-c0f734b9508b` (release) and
`20261221T123018Z-6a57d389524d` (published).

Method: 20 parallel adversarial auditors on `opencode-go/muse-ember-1.1`,
one per area: release trust, A/B updates, mutable updates, installer/recovery,
boot/initramfs, kernel hardening, auth/PAM/SSH, MAC/sandboxing, audit,
network/firewall, recweb/recmcp, Recipe supply chain, backup, release
provenance, gate coverage, docs/claims, rootfs contract, crypto/secrets,
hardware/firmware, and red-team chains. Each was read-only. They produced 221
raw findings (1 Critical, 27 High, 92 Medium, 91 Low, 10 Info), with overlap
between areas. The lead re-checked the Critical/High evidence and several
Medium claims against source and artifacts. No product code was changed by
this audit. A follow-up adversarial review by 20 concurrent DeepSeek V4.1
Flash 1214 reviewers is recorded in
`docs/production-readiness-audit-emberos-2026-12-21-review.md`; factual
corrections from that review are applied below, and the appendix preserves
the raw agent findings with review corrections recorded there.

## Verdict

EmberOS 1.2 is a solid, well-tested server base, but this audit does **not**
support an unqualified “production release” label. The happy paths are real:
fresh installs carry the audit/PAM/SSH/module-signing baseline, A/B and
mutable updates from 1.0/1.1 pass, the published cold-fetch gate passes, and
the release artifacts/signatures are internally consistent.

The serious gaps are in trust-root custody, installed boot-chain integrity
with default disk encryption, service confinement, the agent/root-helper
model, mutable-update resilience, Recipe supply-chain trust, backup
operability, server hardware coverage, and tests/docs that overstate what was
proven. Several disclosed limits are accurate in isolation but understate
their consequences (especially the plain release key with no root key, and
Secure Boot off with preselected LUKS).

Highest-priority issues:

1. **Release key and trust root (Critical).** A single clear-text release key
   signs the release; no root key or revocation list exists. The key cannot be
   withdrawn, `check` falsely reports revocations as `"checked"`, channel
   expiry is warn-only, and the kernel module-signing private key is retained
   on the build machine.
2. **Installed boot chain and LUKS (High).** Installed entries are loose
   unsigned kernel/initramfs files on a FAT ESP, while disk encryption is
   preselected and the passphrase is typed into that ESP-resident initramfs.
   An ESP replacement captures the passphrase; the slot-2 `disk.key` is never
   rotated. Module-signature and lockdown enforcement is fail-open in init.
3. **Service confinement (High).** No SELinux policy ships, and sshd, auditd,
   recguest, recupdate, recboot and recweb have little or no systemd
   sandboxing. recweb is the network admin console and brokers wheel passwords.
   The published “Landlock confines Recipe” claim is not true of the shipped
   code.
4. **Agent/root helper (High).** `recmcp` grants are per-UID with a passwordless
   sudo rule to the root helper; the human chat question is not enforceable
   against any process running as the agent user, and grants can last years or
   until removed.
5. **Mutable updates (High).** The new kernel becomes the permanent default
   without a trial boot or boot-success check. If the operator boots the
   previous entry, `check`/`apply` report up-to-date forever. Power loss during
   the real apply is untested, and there is no disk-space preflight.
6. **Recipe supply chain (High).** The recipe index is unsigned and fetched
   from a mutable `master` branch. Ginux recipes get port-only outbound network
   (any host on a granted port), RPM/APK signatures are skipped, and payloads
   installed at prepare level write shared `/etc` and `/var` that A/B rollback
   does not undo.
7. **Backup operability (High).** Only raw `restic` ships: no wrapper, timer,
   status or reminder. The headless backup docs tell users to
   `mkdir -p /mnt/backup` on a read-only A/B root, omit formatting/labelling the
   disk and never tell them to unmount before unplugging.
8. **Server hardware coverage (High).** Whole storage-controller classes
   (`hpsa`, `aacraid`, `arcmsr`, `pm8001`, `mvumi`, `stex`, FC/iSCSI/NVMe-oF,
   device-mapper multipath) are absent from the shipped kernel. Root on md/LVM
   cannot boot; there is no BMC/IPMI tooling, no armed hardware watchdog and no
   Intel EDAC. All gate cells use one virtio device profile.
9. **Audit tamper resistance (High).** Baseline rules have `-f 1` and no
   `-e 2` immutable rule; logs are local-only; rotation is 40 MB and suspends
   at 50 MB free. Root (including the administered agent) can erase the trail.
10. **Gate and docs overclaim (High).** Security checks are conditional and
    mostly grep-only; no installed-system SSH login is tested; updated systems
    are never checked for audit/lockdown posture; ESP/power-loss/disk-full
    cells are absent. The “first production release” label and verification
    text omit the plain key, boot-files-unencrypted limit, and boot-option
    migration in the Updating guide.
11. **Release publication (High).** `release publish` creates a non-draft GitHub
    release before assets and channel exist; the releases-repo tag
    `emberos-3` points at the serial-2 channel commit; gate→publish binds only
    the ISO SHA-256; published “tested” runs label the headless OS “desktop”.
12. **Composed red-team chains (High).** Key compromise → signed hostile update
    with no withdrawal; unsigned Recipe/Ginux → payload in shared state
    surviving A/B rollback; agent-user compromise → direct root helper;
    network → unsandboxed recweb/password sudo or faillock lockout; ESP write →
    fake LUKS prompt → permanent decryption; power loss/bad kernel → bricked or
    silently downgraded server.

## Critical and High findings

The IDs below are the raw agent finding IDs; several areas found the same root
cause. All Critical/High evidence was spot-checked by the lead against the
checkout, artifacts, or published metadata; specific lead-verified items are
noted.

### 1. Release trust root and key custody

- **EMBER-CRYPTO-1 (Critical)**, **EMBER-RELEASE-TRUST-1 (High)**,
  **EMBER-RELEASE-TRUST-2/3/4 (Medium)**, **EMBER-DOCS-2 (High)**,
  **EMBER-RELEASE-1 (High)**, **EMBER-CRYPTO-2 (High)**,
  **EMBER-RELEASE-2 (Medium)**, **EMBER-RELEASE-7 (Low)**.
- Shipped bases 1.0–1.2 carry only `2026-11.pub`; there is no `*.root.pub`
  and `channels/revoked.json` returns 404. `recupdate` sets
  `checked = true` when no root key exists, so `check` reports
  `"revocations":"checked"` even though revocation is inert. The future
  root-bearing rescue release must itself be signed by the very key it would
  distrust — a bootstrap deadlock if `2026-11` leaks.
- `SECURITY.md:31` admits the release key is a plain file on the owner’s
  machine; `--allow-plain-key` signed this release. The public release notes
  and `limits.json` have no plain-key limit, and the verify instructions still
  present the signature as proof of origin. (Lead verified key list, trust
  branch, limits and signer warning.)
- The channel expires 2027-02-04, but freshness is warn-only; replaying the
  last signed channel freezes updates indefinitely while `check` says up to
  date. `RECUPDATE_KEYS_DIR` and skip-revocation test overrides remain live in
  root update paths.
- `release publish` creates the GitHub release without `--draft`; `emberos-3`
  was public at 12:16:42Z, before assets (12:16:45Z+) and channel push
  (12:21:51Z). In `LevitateOS/releases`, tag `emberos-3` points to
  `36695011` (“Channel stable: emberos 1.1 (serial 2)”), not the serial-3
  channel commit `ec5e8050`; the superproject tag points at `c0f734b9`.
  (Lead verified both refs and the non-draft code.)
- The gate report’s hash of unsigned `release.json` (`de343a…`) is not the
  published signed `release.json` (`4fb772…`); gate→publish binding covers
  only the ISO SHA-256. The module-signing private key
  `.artifacts/kernel/ember/6.18.70-ember/build/certs/signing_key.pem` remains
  on the build machine (stat only; content not read), and no packaging guard
  refuses private keys. (Lead verified existence.)

### 2. Installed boot chain, LUKS and module enforcement

- **EMBER-BOOT-4 (High)**, **EMBER-CRYPTO-3 (High)**, **EMBER-BOOT-1/2/3/5/6/7
  (Medium)**, **EMBER-CRYPTO-4/6 (Medium)**, **EMBER-KERN-1/2 (Medium)**,
  **EMBER-DOCS-7 (Medium)**.
- Installed A/B entries are plain `linux /<dir>/vmlinuz` and
  `initrd /<dir>/initramfs.img` (`tools/recab/src/entry.rs:189-228`), not UKIs;
  PE certificate tables are empty and Secure Boot signing is optional tooling
  that was not used. The ESP is FAT with `umask=0077` only. LUKS is
  preselected (`tools/tui/apps/install/disk-plan/src/machine.ts:29,79`), and the
  passphrase is entered into the ESP-resident initramfs. A replaced initramfs
  can present an identical prompt and capture the passphrase/recovery key.
  (Lead verified entry generation, encryption default, optional recuki, and
  that Ember notes omit `boot-files-unencrypted`.)
- `boot-files-unencrypted` in `limits.json` applies only to LevitateOS and
  AcornOS; EmberOS 1.2 neither lists it nor says encryption is preselected.
  The LUKS slot-2 `disk.key` is stored in both roots and never rotated by a
  passphrase change.
- Enforcement is fail-open at boot: `CONFIG_MODULE_SIG_FORCE` is unset,
  `CONFIG_LOCK_DOWN_KERNEL_FORCE_NONE=y`, and init writes are warnings only.
  Once set, `sig_enforce` is one-way, but an operator-supplied
  `module.sig_enforce=0` token disables both signature enforcement and kexec
  disabling and can persist across updates. (Lead verified kconfig and init
  template.) The emergency shell on default-entry/LUKS failure is an
  unauthenticated root shell, including on serial/BMC consoles.
- `repair-modes` chroots the booted root’s own Recipe binary read-write before
  the A/B lock with existence checks only. Kernel signing uses a per-build
  autogenerated key retained on the builder.

### 3. MAC, service sandboxing and privilege boundaries

- **EMBER-MAC-1 (High)**, **EMBER-MAC-2 (High)**, **EMBER-MAC-4 (High)**,
  **EMBER-MAC-3/5/6 (Medium)**, **EMBER-WEB-4 (Low)**.
- `etc/selinux/` ships only `semanage.conf`; no policy is installed. The
  `no-mac` disclosure says services run with systemd limits, but sshd.service
  and sshd@.service have no sandbox directives at all, auditd has only three
  directives, and own root units (`recguest`, `recupdate-*`,
  `recboot-refresh`) are unsandboxed. (Lead verified sshd/auditd units and
  recweb.service.)
- recweb is deliberately unsandboxed (`NoNewPrivileges`, `ProtectSystem`,
  `PrivateTmp`, `SystemCallFilter` and all `Restrict*` are explicitly ruled
  out), listens on wildcard 9090, uses a self-signed per-host certificate and
  brokers user passwords through `su` and `sudo`. The firewall is the only
  network barrier.
- recmcp’s grant is a per-UID sudoers rule
  `{name} ALL=(root) NOPASSWD: NOSETENV: recmcp root-helper`, default 8 hours
  but up to 10 years or `--until-removed`. The root helper explicitly ignores
  caller-supplied `by`/`confirmed_by`; any process as that account can call it
  directly. (Lead verified grant rule and helper comments.) The helper’s empty
  approvals vector is intentional because Recipe rejects `--approve` with
  `--system`; a narrower one-root system-recipe TOCTOU remains, not a general
  digest drop.
- The release limits’ “Landlock confines Recipe’s sandboxed programs” is not
  true of the shipped code (host worker uses openat2/seccomp; Ginux is
  ptrace-native). Prepare-level installs can write accounts into shared `/etc`
  and files into shared `/var`, so A/B rollback does not undo them.

### 4. Mutable updates

- **EMBER-UPD-1 (High)**, **EMBER-UPD-2 (High)**, **EMBER-UPD-3–11
  (Medium/Low)**.
- `tools/recupdate/src/boot.rs:461-484` writes the new entry and sets
  `LoaderEntryDefault` before the kernel has ever booted; no boot counter or
  boot-success check exists. `apply.rs:341-352` decides “up to date” by serial
  alone, so manually booting the previous entry after a failed kernel leaves
  the system silently on the old kernel under a new serial record. (Lead
  verified code.)
- Power loss during the actual mutable apply (base/groups/boot step) is not
  in the gate; the only interruption cell cuts a `jq` install. Recovery
  depends on the half-updated system still booting and an operator noticing
  `interrupted` (no headless login banner). There is no disk-space preflight
  for a multi-gigabyte in-place update; the fetched cache and dead segment
  path are retained; encrypted mutable updates are untested and the LUKS
  refusal is only discovered after the base is replaced.

### 5. Recipe supply chain and agent/root abuse

- **EMBER-RECIPE-1 (High)**, **EMBER-RECIPE-2 (High)**,
  **EMBER-RECIPE-3–6 (Medium)**, **EMBER-MCP-1 (High)**,
  **EMBER-MCP-2 (Medium)**, **EMBER-CHAIN-2/3 (High)**.
- `fetch_index()` downloads and parses `index.json` with no signature check;
  the official source is mutable `LevitateOS/recipes@master` over HTTPS.
  Compromise of the repository or any source gives an attacker the recipe and
  pinned payload on the next install/update; `recipe source add` prints the
  keeper/title only after writing. (Lead verified `sources.rs`.)
- Ginux-run programs are held only by port, not by host or byte cap:
  `helpers/acquire/net.rs:6-9` says outbound TCP is allowed to any address on
  a granted port, and per-address endpoints/byte caps are not rendered. A
  recipe declaring `:443` can exfiltrate staging material to any host.
- RPM/APK signatures are skipped at install; the SHA-256 pin inside the
  (unsigned) recipe is the only authenticity check. `--approve` is opt-in and
  refused for `--system`; no approval/digest gate or NEEDS-expansion gate runs
  by default. The helper path’s approvals are empty by design; the remaining
  TOCTOU is narrower (a one-root system recipe can change between preparation
  and execution).
- Sysusers creation permits explicit `uid 0` for new names and duplicate IDs
  (latent; current artifact UIDs unique). The recmcp grant allows `recipes.put`,
  `recipe.install place=everyone`, `recab.boot-other` and restart without the
  advertised chat question. `recmcp connect` watches `/usr/bin` and
  auto-executes discovered agent binaries.

### 6. Backup and restore

- **EMBER-BACKUP-1 (High)**, **EMBER-BACKUP-2 (High)**,
  **EMBER-BACKUP-3–7 (Medium)**.
- The `backup` recipe ships only raw `restic`; `recipes/backup.rhai:8-11`
  explicitly says there is no `recbackup` wrapper and no schedule/autostart.
  Release notes and recipe index still say “the backup documentation gives the
  setup, daily command and restore steps”; the page is manual commands to
  retype every time. (Lead verified recipe comment and docs.)
- For Ember (`desktop = "none"`), the docs run
  `sudo mkdir -p /mnt/backup && sudo mount LABEL=BACKUP /mnt/backup`, but the
  booted A/B root is read-only and no `/mnt/backup` mountpoint ships, so
  `mkdir` fails EROFS; the page also never formats/labels the disk and ends
  with “unplug” without `sync`/`umount`. (Lead verified docs and read-only
  root mount.)
- The documented restore destination `~/Restored` is included in the next
  backup; `restic check` without `--read-data` is structural only; the gate
  only runs a root-owned `/var/tmp` roundtrip gated on `nmcli`, with no USB,
  mount, update, second-user or reinstall coverage. Only the caller’s home is
  covered; `/etc`/`/var` server state has no documented backup path.

### 7. Server hardware, firmware and kernel coverage

- **EMBER-HW-1 (High)**, **EMBER-HW-2–10 (Medium)**,
  **EMBER-HW-11–18 (Low/Info)**.
- Shipped built `.config` has `SCSI_HPSA`, `SCSI_AACRAID`, `SCSI_ARCMSR`,
  `SCSI_PM8001`, `SCSI_MVUMI`, `SCSI_STEX`, `SCSI_FC_ATTRS`, `ISCSI_TCP`,
  `NVME_TCP`, `NVME_FC`, `DM_MULTIPATH`, `TARGET_CORE` and `INFINIBAND` unset.
  A Dell PERC on `aacraid` or HPE Smart Array on `hpsa` presents no disk to
  the installer. (Lead verified built config.)
- The installed initramfs has no md/LVM assembly, so root on software RAID or
  LVM cannot boot. No BMC/IPMI userspace is installed; the hardware watchdog
  is never armed and lockup detectors do not panic; Intel EDAC is absent; all
  gate cells use one virtio-blk/virtio-net profile. LUKS is preselected with
  no TPM/network unlock. Hardware records for `intel-server`/`amd-server` are
  missing (disclosed), and the checklist/collector does not probe BMC,
  watchdog, EDAC, serial, microcode criteria or controller identity.
- Suspend remains enabled on the server, kexec disabled means no crashkernel
  capture, serial console is hard-coded to ttyS0@115200, kernel is capped at
  256 CPUs, and the full desktop/laptop driver stack ships despite the
  “server-only” claim.

### 8. Audit subsystem

- **EMBER-AUDIT-1 (High)**, **EMBER-AUDIT-2–6 (Medium)**.
- `audit-rules.rhai:11-34` has `-f 1`, `--loginuid-immutable`, but no `-e 2`
  immutable final rule; `auditd.conf` is stock (8 MB × 5 rotate, suspend at
  50 MB free, local-only, no remote plugin). Root or the administered agent
  can `auditctl -D`, edit rules, truncate logs, or flood them to erase the
  trail. (Lead verified rules file and unit.)
- `root_exec` requires `auid>=1000`, so systemd/timer/service-spawned
  privileged execution and setuid entry exec are blind. Missing watches cover
  cron/timers/user units, authorized_keys, time/chrony, mount/reboot/hostname,
  sysctl/modprobe and delete/perm-change. `audit-rules.service` is only a weak
  `Wants`; failure degrades silently. Gate checks only cmdline/is-active/file
  presence, never `auditctl -s/-l` or a generated event.

### 9. Gate coverage and documentation

- **EMBER-GATE-1/2 (High)**, **EMBER-GATE-3–10 (Medium)**,
  **EMBER-GATE-11/12 (Low)**, **EMBER-DOCS-1/2 (High)**,
  **EMBER-DOCS-3–12 (Medium/Low)**.
- The installed-boot security section is conditional on
  `/etc/pam.d/system-auth`, `ID=emberos` and `nmcli` presence; failed sections
  are skipped and a zero-check-failure pass is recorded without check counts.
  Faillock/pwquality/audit-rules are grep-only. No gate cell logs in to an
  installed EmberOS over SSH; the gate only starts/stops sshd locally and
  checks firewall service lists. (Lead verified conditional script and cached
  channel-trust cell.)
- Updated systems are never checked for audit=1/lockdown/firewall posture;
  ESP/firmware scenarios exist but are excluded from the gate; there are no
  power-loss-during-update, disk-full or mid-update network-failure cells.
  `cached` counts as pass at publish; publish revalidates report shape only.
  recmcp coverage on Ember is one mutable cell; backup/recweb claims rely on
  config presence/toy roundtrips; update cells use throwaway keys and skip
  revocation. `--allow-missing-hardware` waives VM-testable checklist items,
  not just hardware.
- The “first production release” label is repeated without adjacent
  qualification in release notes, `SECURITY.md`, `support-policy.md`, and
  download-page/meta/H1 labels (e.g. `DownloadPage.astro:103`,
  `variants.ts:73`) while hardware is unverified, no root key/revocation, no
  MAC and Secure Boot is off. The plain-key custody fact is not a public
  limit. The Updating page still says EmberOS updates are untested, and the
  post-installation/agent page repeats the untested-recmcp text; neither tells
  users to add `audit=1 lockdown=integrity` to existing entries. The privacy
  page has a false revocation-fetch sentence for all 1.2 systems and other
  inaccuracies; channel help points to the LevitateOS page; firewall
  trusted-zone instructions either do nothing or open everything;
  `boot-files-unencrypted` and preselected encryption are undisclosed. (Lead
  verified limits and key docs.)

### 10. Network, recweb and auth

- **EMBER-NET-1/2/3/4 (Medium)**, **EMBER-WEB-1/2 (Medium)**,
  **EMBER-AUTH-1–5 (Medium)**, **EMBER-WEB-3/5/6 (Low)**,
  **EMBER-NET-5–8 (Low)**.
- recweb’s `ListenStream=9090` has no bind address and is socket-enabled at
  boot; stopping/removing firewalld exposes 9090/22/123. Official docs say to
  open recweb in the `trusted` zone, whose shipped target is `ACCEPT` (or does
  nothing if the interface is not in it). 9090 closure is proven only on fresh
  installs; no 1.1→1.2 update cell asserts it. (Lead verified service/socket
  and docs.)
- Effective sshd leaves `GSSAPIAuthentication yes` and forwarding defaults
  inherited, and password auth permanently on with no key-only path; gate
  asserts only the nine drop-in values. All installer-set passwords (root and
  users) bypass pwquality because Rocky 10.3 `chpasswd` is non-PAM and the
  TUI/recsetup accept any non-empty password; the gate proves a five-character
  root password, and `login.defs` hashes those initial passwords with yescrypt,
  not sha512crypt. Faillock auth lines consistently enforce `deny=5
  unlock_time=900`; the bare account-phase line is reset/audit-only in
  pam_faillock 1.6.1, so the documented threshold is effectively correct
  (the raw finding claiming a 3-try/600-second mismatch was refuted). The
  shared tally still gives a repeatable 15-minute lockout for password-auth
  SSH/console/sudo/recweb (not pubkey SSH); recweb README claims locking never
  happens. Auth baseline is grep-tested only; no installed SSH login, lockout
  or weak-password behavior test exists.

### 11. Installer and A/B update details

- **EMBER-INSTALL-1–5 (Medium)**, **EMBER-AB-1–4 (Medium)**,
  **EMBER-INSTALL-6–13 (Low)**, **EMBER-AB-5–12 (Low)**.
- MBR ESP is accepted at plan level but unreachable (`recab Esp::partition`
  requires GPT PARTUUID); template ESP size has no minimum; `recsetup plan`
  passes requests recab init refuses late (encrypted A/B without disk-key, ESP
  free space, `--take-fallback` collision after entries written). Install
  payload (EROFS/kernel/initramfs) is never hash-verified; signed manifest
  does not name the EROFS. ESP-check, prepopulated-entry, no-efivars and
  loader-refresh scenarios exist but are excluded from the release gate.
- A/B has no power-loss test for copy/update/make-default; shared-ESP FAT
  rename is non-atomic. A crash between make-default steps leaves stale trial
  state that the next `started` reconciles; the raw claim that the default can
  be left carrying `rd.emergency=reboot` was refuted by the DeepSeek review.
  Other-root health checks never validate ESP kernel/initrd contents
  or entry options; plain updates never inspect the fetched or tailored
  initramfs for the immutable protocol. Encrypted A/B updates are untested;
  corrupt `.previous` makes `recboot refresh` fail every boot.

### 12. Rootfs and OS contract

- **EMBER-ROOTFS-1 (Medium)**, **EMBER-ROOTFS-2–7 (Low)**,
  **EMBER-ROOTFS-8/9 (Info)**.
- No polkit daemon exists in base/server locks while systemd/firewalld polkit
  policy files ship; wheel admins’ `hostnamectl`/`timedatectl`/`nmcli`/
  `firewall-cmd` fail instead of prompting. Full dracut ships via
  `microcode_ctl`’s `Requires` despite the builder comment “there is no
  dracut”. `/.recipe-target-metadata.json` (3.3 MB) and
  `/.live-payload-role` land in installed roots. Presets silently drop
  network-generator/userdbd/microcode/smartd; the sysext socket is enabled but
  its service is not auto-started; `/etc/system-release` is never written;
  C-sudo sudoers ships under sudo-rs; Fedora/RPMFusion/Valve keys and dnf
  configs ship with no dnf/rpm.

### 13. Composed red-team chains

- **EMBER-CHAIN-1–6 (High)**, **EMBER-CHAIN-7–10 (Medium)**.
- CHAIN-1: plain release key + no root key + warn-only freshness +
  `RECUPDATE_KEYS_DIR` + unverified `apply-release` → signed hostile update
  with no withdrawal.
- CHAIN-2: unsigned Recipe index + no approval gate + port-only Ginux
  exfiltration + RPM signatures skipped → payload in shared `/etc`/`/var`
  surviving A/B rollback.
- CHAIN-3: per-UID recmcp grant + forgeable `confirmed_by` + narrower
  system-recipe TOCTOU → any process as the agent user gets persistent root.
- CHAIN-4: wildcard unsandboxed recweb behind a single firewall + trusted-zone
  docs + self-signed MITM + password sudo/faillock → root or remote admin
  lockout.
- CHAIN-5: ESP write access → fake LUKS prompt + never-rotated slot-2
  `disk.key` → permanent decryption; `repair-modes` chroot-exec before lock.
- CHAIN-6: A/B make-default crash windows (stale trial state, corrupt
  `.previous`, ESP orphans); mutable no-trial boot, no space preflight, live
  base replacement, silent audit/lockdown downgrade on update.
- CHAIN-7–10: local→root surface (userns/io_uring/no MAC/unsandboxed
  services); audit flood/disk fill/no watchdog/BMC; backup gaps; encrypted
  headless recovery deadlock.

## Medium findings — main themes

The appendix lists all 92 Medium findings by area. The most consequential:

- **Trust/update:** expired channel accepted indefinitely; test env overrides
  in root paths; resume serial invariant; fail-open completeness; `.done`
  marker skips cache re-verification (Recipe re-hashes before install);
  `fetch-parts` cannot resume; dead base segments; mutable no disk preflight;
  encrypted mutable untested; setuid broken window omitted from limits.
- **Kernel/boot:** module signing/lockdown fail-open at boot; per-build module
  key; no sysctl limits for io_uring/user namespaces/perf/kptr; hardening
  inherited from defconfig not pinned; desktop kernel inherited by server;
  broad debug surface; boot-menu editor only disabled on fresh loader.conf.
- **Auth/network/audit:** installer password quality; repeatable 15-minute
  password-auth lockout; latent duplicate UID in builder sysusers; auth
  baseline grep-only; SSH password auth/forwarding/GSSAPI defaults; audit
  coverage gaps and 40 MB rotating log/SUSPEND; trusted-zone docs; wildcard
  socket; 9090 update untested; effective sshd defaults.
- **Release/docs/backup:** gate→publish binds only ISO SHA-256; weekly
  `sources-check` never checks EmberOS; published tested runs labeled
  desktop; licence completeness asserted unconditionally; plain key absent
  from public limits; unqualified production label; stale Updating/privacy/
  channel/firewall docs; `~/Restored` re-ingested; `restic check` structural
  only; no backup scenario; no `boot-files-unencrypted` limit.
- **Hardware/rootfs:** missing storage controllers; no md/LVM boot; no
  BMC/IPMI; no watchdog; no Intel EDAC; virtio-only gate; LUKS no TPM;
  missing polkit; dracut/dotfiles/residue; presets dropped; `/etc/system-release`
  missing; C-sudo sudoers drift.

## Verified correct

- Release artifacts and signatures: both `.sig` files verify against the
  shipped `2026-11` key; `stable.json` matches `release.json`+channel; all 8
  GitHub asset sizes and digests match the manifest; serial downgrade is
  refused; parts are hash-checked before merge; cold-fetch passed both modes.
- Fresh-install baseline in the artifact: `audit=1`, auditd active, PAM
  faillock/pwquality, effective `sshd -T` values from `10-hardening.conf`,
  signed modules, `kexec_load_disabled=1`, `lockdown=integrity`; firewall
  leaves 9090 closed on a fresh install; sshd off by default; no host keys,
  authorized_keys, default passwords, private keys or test hooks in
  ISO/base/initramfs artifacts.
- A/B and mutable updates from 1.0 and 1.1 passed in the release gate;
  shared-ESP foreign fallback, recmcp one-root, busybox reproducibility,
  encryption, machine state, held-back, bad-boot-files, unhealthy-other,
  ab-lock and interrupted `jq` install passed. The gate report binds the exact
  cell set/ISO/commit; fingerprints are content-addressed; negative controls
  and forced cold-fetch rerun passed.
- Rootfs: only the standard sticky world-writable `/tmp` and `/var/tmp`;
  standard setuid set; sudoers/shadow/sshd permissions correct; locked root
  and empty machine-id; CA trust, crypto-policies, journald/zram configs,
  `/var/run` links, hwdb; microcode prefix in the initramfs; LUKS2
  construction and SSH host-key seeding sound; no SELinux policy (disclosed)
  and no general NOPASSWD wheel rule (only the command-scoped
  recipe-ginux-guard rule).
- Audit/kernel: `CONFIG_AUDIT`/`AUDITSYSCALL` built-in; locked Rocky audit
  package; augenrules output matches artifact; PAM loginuid stamping for
  SSH/console; `/var/log/audit` 0700 and persistent on shared `/var`; kernel
  6.18.70 was current LTS at ship; shipped vmlinuz matches audited bundle;
  stack protector/fortify/RWX/randomization/slab/CPU mitigations present; the
  kernel pin freshness check exists in `xtask/src/tasks/latest.rs` (raw
  EMBER-KERN-9 was refuted).

## Recommended fix order

**Before the next release / before unqualified production use**

1. Encrypt the release key now; create the offline root key and publish an
   empty root-signed revocation floor; make `check` report `no-root-key` rather
   than `checked`; add plain-key and boot-files-unencrypted limits; remove
   test env overrides from production root paths; make publish create a draft
   and fix the releases-repo tag; delete/refuse retained kernel signing keys.
2. Fix installed boot integrity and LUKS story: document the evil-maid/ESP
   consequence immediately; add UKI/hash-pinned entries or mandatory Secure
   Boot signing; rotate `disk.key` with passphrase; authenticate the emergency
   shell; fix `module.sig_enforce=0` coupling and fail-open init writes.
3. Sandbox network/root services (sshd, auditd, recweb, recboot, recupdate,
   recguest); split recweb’s password broker from the web front end; make the
   recmcp grant enforceable per agent/token, cap grant duration, and close the
   system-recipe TOCTOU; add `-e 2` and fix audit coverage/rotation.
4. Fix mutable update resilience: trial boot/boot-success, previous-entry
   detection in `check`/`apply`, power-loss and disk-full gate cells, preflight
   and encrypted mutable tests.
5. Fix backup operability: ship `recbackup`/timer/status or disclose
   manual-only; fix the read-only `/mnt/backup` mount docs, formatting and
   `sync`/`umount`; exclude `~/Restored`; add a real backup scenario.
6. Sign the Recipe index, pin official source key, render host/byte network
   grants into Ginux (or netns+nft), verify RPM/APK signatures, add digest/
   NEEDS approval gates, and document that A/B rollback does not undo shared
   `/etc`/`/var`.
7. Enable the missing server storage/md/LVM/BMC/watchdog/EDAC support and
   test at least one aacraid and one hpsa machine, or publish an explicit
   supported-hardware list.

**Next**

8. Gate hardening: unconditional security checks with recorded counts;
   installed-system SSH login cell; post-update audit/lockdown/firewall
   checks; include ESP/firmware scenarios; add power-loss/disk-full/network
   failure cells; do not count cached cells as fresh evidence at publish.
9. Documentation corrections: qualify the production label everywhere; add
   plain-key, encryption/boot-files and backup-manual limits; fix Updating,
   privacy, channel-help and firewall trusted-zone pages; label tested runs
   accurately; fix `sources-check` and licence completeness claims.
10. Longer-term: SELinux policy, Secure Boot/UKI chain and TPM unlock,
    hardware watchdog/BMC/EDAC integration, package-signature verification,
    rootless service isolation.

## Appendix — all raw findings by auditor area

The tables below reproduce every raw finding ID, severity and title from the
20 agent reports. Evidence and recommended fixes for each are in the agent
reports; the Critical/High and major Medium findings are detailed above.
Severities and duplicate root causes across areas are preserved as reported.
The DeepSeek adversarial review in
`docs/production-readiness-audit-emberos-2026-12-21-review.md` refuted or
materially corrected several raw findings (including `EMBER-AB-2`,
`EMBER-AUTH-2`, `EMBER-AUTH-10`, `EMBER-KERN-9` and `EMBER-MCP-2` as stated)
and flagged many cross-area duplicates; consult that review before acting on
an individual raw row.

### 01 — Release artifacts, signatures, channel trust

| ID | Severity | Finding |
|---|---|---|
| `EMBER-RELEASE-TRUST-1` | High | No root key exists anywhere; the sole release key is irrevocable on every shipped system |
| `EMBER-RELEASE-TRUST-2` | Medium | `recupdate check` reports `revocations: "checked"` when no revocation check was possible |
| `EMBER-RELEASE-TRUST-3` | Medium | Expired/replayed channel is accepted indefinitely (freeze attack); "up to date" still reported |
| `EMBER-RELEASE-TRUST-4` | Medium | GitHub tag `emberos-3` in `LevitateOS/releases` does not identify serial 3 |
| `EMBER-RELEASE-TRUST-5` | Medium | Test/env overrides remain live in root update paths (`RECUPDATE_KEYS_DIR` etc.) |
| `EMBER-RELEASE-TRUST-6` | Low | Resume path lacks a serial-vs-installed invariant; intent record is unsigned |
| `EMBER-RELEASE-TRUST-7` | Low | "Is the installed release complete?" fails open; broken Recipe ⇒ "up to date" |
| `EMBER-RELEASE-TRUST-8` | Low | `fetch-parts` skips unpacked parts on a `.done` marker without re-verifying contents |
| `EMBER-RELEASE-TRUST-9` | Info | Manual ISO verification is self-referential (unsigned checksum, in-band key) |
| `EMBER-RELEASE-TRUST-10` | Info | Freshness/signature parsing loose ends |

### 02 — A/B update path

| ID | Severity | Finding |
|---|---|---|
| `EMBER-AB-1` | Medium | No power-loss/interruption test for recab copy/update/make-default; shared-ESP FAT rename windows untested |
| `EMBER-AB-2` | Medium | Crash between make-default steps can leave the boot default carrying `rd.emergency=reboot` (reboot loop, no emergency shell) |
| `EMBER-AB-3` | Medium | Other-root health checks never validate ESP boot-file contents or entry contents beyond existence |
| `EMBER-AB-4` | Medium | Plain-install updates never inspect the fetched (or tailored) initramfs for the immutable boot protocol |
| `EMBER-AB-5` | Low | Encrypted A/B `recab update` is not gate-tested, and step 5 never verifies the other root's disk key |
| `EMBER-AB-6` | Low | Corrupt `.previous` loader makes `recboot refresh` fail every boot with no way forward; refresh can overwrite a good `.previous` with a corrupt loader |
| `EMBER-AB-7` | Low | Base “wire-delta segments” path is dead: builder emits none, Recipe ignores them, fetch would double-download and never clean the cache |
| `EMBER-AB-8` | Low | `before-<serial>` settings snapshot is not crash-faithful despite REQ-7's “faithful copy” |
| `EMBER-AB-9` | Low | Interrupted copy/update leaves orphan temp files on the ESP; nothing sweeps them and the space error misdirects |
| `EMBER-AB-10` | Low | User docs contradict held-back behaviour and EmberOS update test evidence |
| `EMBER-AB-11` | Low | New boot-option hardening defaults do not propagate on update, and `recab update` stays silent |
| `EMBER-AB-12` | Low | recab's lock wait ignores `--stop-on-stdin-close`; a hung holder wedges the waiter indefinitely |

### 03 — Mutable update path

| ID | Severity | Finding |
|---|---|---|
| `EMBER-UPD-1` | High | New kernel becomes the permanent default with no trial boot, no boot-success check, and no way back into the boot step |
| `EMBER-UPD-2` | High | Power loss during the actual mutable apply is untested, and recovery depends on the half-updated system still booting and on an operator noticing |
| `EMBER-UPD-3` | Medium | No disk-space preflight for a multi-gigabyte in-place update; the fetched cache is retained after success and segments are never pruned |
| `EMBER-UPD-4` | Medium | The running system is replaced live with no service restart, no restart-pending state, and a known setuid-broken window that the Ember limits omit |
| `EMBER-UPD-5` | Medium | `fetch-parts` cold path cannot resume, contrary to the documented resume behaviour |
| `EMBER-UPD-6` | Medium | Encrypted mutable updates are untested, and the LUKS/initramfs refusal is only discovered after the base has been replaced |
| `EMBER-UPD-7` | Low | Concurrent `fetch`/`fetch-parts` are not locked against `apply` or each other |
| `EMBER-UPD-8` | Low | Boot-step failure swallowing: stale `LoaderEntryOneShot` and failed initramfs tailoring pass silently |
| `EMBER-UPD-9` | Low | Resumed applies verify the release offline only, skipping the online revocation freshness a fresh fetch requires |
| `EMBER-UPD-10` | Low | Dormant segment downloads: `fetch` always downloads the monolith and then unused segments; shared segment cache never cleaned |
| `EMBER-UPD-11` | Low | Documentation drift: README "not run yet" claims, and no irreversibility warning at the point of action on headless Ember |

### 04 — Installer and install recovery

| ID | Severity | Finding |
|---|---|---|
| `EMBER-INSTALL-1` | Medium | MBR ESP is accepted at plan level but can never be installed |
| `EMBER-INSTALL-2` | Medium | Template ESP size is unvalidated; a tiny ESP passes plan, then the disk is wiped and mkfs fails |
| `EMBER-INSTALL-3` | Medium | `recsetup plan` passes boot requests that `recab init` refuses only at the final step |
| `EMBER-INSTALL-4` | Medium | Installer payload (EROFS, kernel, initramfs) is never hash-verified; signed manifest does not even name the EROFS |
| `EMBER-INSTALL-5` | Medium | ESP-check, prepopulated-entry, no-efivars and loader-refresh scenarios exist but are not in the release gate |
| `EMBER-INSTALL-6` | Low | Killed software step leaves Recipe scratch on root A; resume reuses it blindly and `--boot-unfinished` copies it to root B |
| `EMBER-INSTALL-7` | Low | LUKS disk key (slot 2) can never be rotated; leaking it permanently opens /var and the other root |
| `EMBER-INSTALL-8` | Low | No LUKS header backup; a damaged header is total data loss and the built-in advice is `luksFormat` |
| `EMBER-INSTALL-9` | Low | Encrypted mutable installs have no supported passphrase/recovery-key change path |
| `EMBER-INSTALL-10` | Low | A foreign fallback byte-identical to a shipped loader counts as "ours" and may be overwritten |
| `EMBER-INSTALL-11` | Low | Manual install docs omit `--expect`, the binding recpart's own README requires |
| `EMBER-INSTALL-12` | Low | `audit=1`/`lockdown=integrity` reach fresh installs only; updated systems need manual edits in up to six entries |
| `EMBER-INSTALL-13` | Low | Fresh EmberOS install is console-only by default; SSH is off and the release text implies otherwise |

### 05 — Boot chain and initramfs

| ID | Severity | Finding |
|---|---|---|
| `EMBER-BOOT-1` | Medium | One cmdline token disables module-signature enforcement *and* kexec disabling, and it persists across installs/updates |
| `EMBER-BOOT-2` | Medium | Enforcement is fail-open: kernel defaults off, init-script writes are warnings only, one failure path is silent |
| `EMBER-BOOT-3` | Medium | Unauthenticated root shell in the installed initramfs on any default-entry failure, including on the serial console |
| `EMBER-BOOT-4` | High | Installed boot chain on the ESP has no integrity at all: loose unsigned kernel+initramfs, fake LUKS prompt captures the passphrase |
| `EMBER-BOOT-5` | Medium | Install/update "tailoring" strips the other CPU vendor's microcode and all but two keymaps, with no re-verification of the rewritten initramfs |
| `EMBER-BOOT-6` | Medium | `repair-modes` executes the booted root's own Recipe binary, read-write, before the A/B lock — existence checks only |
| `EMBER-BOOT-7` | Medium | Kernel signing key is a build-time autogenerated, 100-year, effectively irrevocable key kept in the builder's artifact tree |
| `EMBER-BOOT-8` | Low | Live init lacks the installed init's kernel-release check, and both inits treat module-load failure as a warning; live medium lookup has no ambiguity check |
| `EMBER-BOOT-9` | Low | Boot-menu editor is only disabled on a freshly created `loader.conf`; fixed 30 s device deadline and no multipath for a server OS |

### 06 — Kernel configuration and hardening

| ID | Severity | Finding |
|---|---|---|
| `EMBER-KERN-1` | Medium | Module-signature & lockdown enforcement is fail-open, late, and not kernel-compiled |
| `EMBER-KERN-2` | Medium | Ephemeral per-build module-signing key; prebuilt kernel not reproducible, out-of-tree modules effectively incompatible |
| `EMBER-KERN-3` | Medium | No shipped sysctl restricts io_uring, user namespaces, perf, or kptr for unprivileged users |
| `EMBER-KERN-4` | Medium | Hardening posture mostly inherited from x86_64_defconfig, not pinned; a one-line kernel bump can silently flip it |
| `EMBER-KERN-5` | Low | Desktop-first shared kernel inherited wholesale by the headless server; only GPUs are dropped |
| `EMBER-KERN-6` | Low | Production kernel carries a broad debug/tracing surface |
| `EMBER-KERN-7` | Low | SELinux compiled in permissive-develop mode with no policy (disclosed `no-mac`; residual confusion risk) |
| `EMBER-KERN-8` | Low | Shipped kernel carries no embedded config; config cannot be verified from the published ISO |
| `EMBER-KERN-9` | Low | Kernel pin currency relies on manual bumps; no freshness gate |
| `EMBER-KERN-10` | Info | Public debug bundle publishes System.map for the monoculture kernel |

### 07 — Authentication, PAM, SSH, accounts and sudo

| ID | Severity | Finding |
|---|---|---|
| `EMBER-AUTH-1` | Medium | Root passwords have no quality or length enforcement anywhere |
| `EMBER-AUTH-2` | Medium | pam_faillock thresholds disagree with each other and with the docs |
| `EMBER-AUTH-3` | Medium | Network-reachable lockout DoS on the admin account, including pubkey SSH |
| `EMBER-AUTH-4` | Medium | Builder sysusers can hand out a duplicate UID; diverges from Recipe's fixed copy |
| `EMBER-AUTH-5` | Medium | Test coverage asserts auth by grep, not by behaviour |
| `EMBER-AUTH-6` | Low | SSH hardening leaves password auth permanently on and several defaults unexamined |
| `EMBER-AUTH-7` | Low | Password hashing pinned to sha512crypt; no reuse history; nothing pinned |
| `EMBER-AUTH-8` | Low | NSS references modules the Ember base does not ship |
| `EMBER-AUTH-9` | Low | sudo-rs runs Rocky's C-sudo sudoers with untested semantic drift, and a duplicate wheel rule |
| `EMBER-AUTH-10` | Low | Locked root (`!`) silently defeats key-based root SSH that prohibit-password implies |

### 08 — MAC, sandboxing and privilege boundaries

| ID | Severity | Finding |
|---|---|---|
| `EMBER-MAC-1` | High | No MAC policy, and most own/upstream services have little or no systemd sandboxing either |
| `EMBER-MAC-2` | High | recweb: network admin console deliberately runs with no sandbox, and brokers user passwords |
| `EMBER-MAC-3` | Medium | Recipe/Ginux guard: passwordless root helper for all of wheel, shared host uid, no per-user caps |
| `EMBER-MAC-4` | High | recmcp grant is per-UID, not per-agent: any process as that user bypasses the human ask |
| `EMBER-MAC-5` | Medium | A/B rollback does not undo shared-state damage: prepare-level installs write accounts into shared /etc and /var |
| `EMBER-MAC-6` | Medium | Published claim "Landlock confines Recipe's sandboxed programs" is not true of the shipped code |
| `EMBER-MAC-7` | Low | Kernel MAC posture is unpinned: SELinux/LSM selection comes only from x86_64_defconfig; unprivileged userns unrestricted |
| `EMBER-MAC-8` | Low | Root-effects recipe runs target-root programs on the host; mount-namespace protection has a silent fallback |
| `EMBER-MAC-9` | Low | Live medium: passwordless root on every console (disclosed in /etc/issue, still an unattended-boot risk) |

### 09 — Kernel audit and auditd

| ID | Severity | Finding |
|---|---|---|
| `EMBER-AUDIT-1` | High | Rules are mutable at runtime, failures are fail-open, logs are local-only: the audited principal can erase the trail |
| `EMBER-AUDIT-2` | Medium | `root_exec` is blind to privileged execution that is not descended from an interactive login |
| `EMBER-AUDIT-3` | Medium | Baseline coverage omits persistence, time, mount and tamper classes it claims to cover |
| `EMBER-AUDIT-4` | Medium | Stock `auditd.conf` (builder never edits it): 40 MB of rotating local log, then SUSPEND — a trivial evidence-erasure / audit-DoS |
| `EMBER-AUDIT-5` | Medium | Audit failure degrades silently: rules are a weak `Wants`, boot proceeds unaudited/rule-less |
| `EMBER-AUDIT-6` | Medium | Gate coverage proves audit *files exist*, not that anything is recorded |
| `EMBER-AUDIT-7` | Low | Recipe changes never refresh audit rules until reboot; RO shipped-settings boots can freeze stale rules |
| `EMBER-AUDIT-8` | Low | `audit=1` is guaranteed only on the recsetup fresh-install path; explicit `audit=0` is silently honoured |
| `EMBER-AUDIT-9` | Low | Augenrules is reimplemented in Rhai with only substring drift-guards and silent-skip paths |
| `EMBER-AUDIT-10` | Low | The audit log itself is unwatched, shared across A/B slots, and volatile on live media |

### 10 — Network services and firewall

| ID | Severity | Finding |
|---|---|---|
| `EMBER-NET-1` | Medium | Official docs open recweb in the `trusted` zone, which either does nothing or opens everything |
| `EMBER-NET-2` | Medium | recweb's wildcard socket makes 9090's closure depend entirely on firewalld staying alive |
| `EMBER-NET-3` | Medium | 9090 closure is only proven on fresh installs; the 1.1→1.2 update path (both modes) has no firewall assertion |
| `EMBER-NET-4` | Medium | Effective sshd config is weaker than the marketed hardening: GSSAPI on, forwarding on, password auth with no key-only path |
| `EMBER-NET-5` | Low | Public zone pre-opens mDNS (UDP 5353) on a server with no mDNS responder installed |
| `EMBER-NET-6` | Low | chronyd always enabled, binds UDP 123, trusts DHCP NTP; live session runs it with no firewall at all |
| `EMBER-NET-7` | Low | Network sysctl / NM / DNS / IPv6 posture is entirely inherited upstream default — nothing pinned, nothing tested |
| `EMBER-NET-8` | Low | Docs/test drift around exactly this area: stale gate comment, SSH-login implication, shallow firewall checks |

### 11 — recweb and recmcp

| ID | Severity | Finding |
|---|---|---|
| `EMBER-MCP-1` | High | The chat question is not a limit on root changes; person-facing texts say it is |
| `EMBER-MCP-2` | Medium | Recipe approval digests are dropped on the root-helper path (question↔execution TOCTOU) |
| `EMBER-WEB-1` | Medium | Shipped PAM faillock makes recweb sign-in a remote account-lockout oracle; README says locking never happens |
| `EMBER-WEB-2` | Medium | recweb has no installed-system exercise in the gate; the refusal/limits suite never runs on EmberOS |
| `EMBER-MCP-3` | Low | All users' root runs (args + output) are readable (and stoppable via recweb) across accounts |
| `EMBER-WEB-3` | Low | Sign-in refusal texts enumerate account existence/state |
| `EMBER-WEB-4` | Low | recweb.service ships with no sandboxing at all |
| `EMBER-WEB-5` | Low | Self-signed certificate trains click-through; no HSTS; SANs disclose host addressing |
| `EMBER-MCP-4` | Low | speculative — Service-limit checker does not inspect bind/mount unit properties or specifier/env paths |
| `EMBER-WEB-6` | Low | recweb launches `sudo` by bare name via PATH |
| `EMBER-MCP-5` | Info | Grants can last 10 years or until removed |
| `EMBER-DOC-1` | Low | Stale security decisions in REQUIREMENTS/gate comments contradict shipped behaviour |
| `EMBER-MCP-6` | Info | `recmcp connect` auto-executes discovered agent binaries and is triggered by any /usr/bin change |

### 12 — Recipe supply chain

| ID | Severity | Finding |
|---|---|---|
| `EMBER-RECIPE-1` | High | Unsigned recipe index is the sole trust root for catalog installs/updates |
| `EMBER-RECIPE-2` | High | Ginux-run programs get port-only network: any IP on a granted port, no byte cap |
| `EMBER-RECIPE-3` | Medium | RPM/APK signatures are never verified at install; SHA-256 pin is the only authenticity check |
| `EMBER-RECIPE-4` | Medium | `recipe --system apply-release` performs no signature verification (trusts caller) |
| `EMBER-RECIPE-5` | Medium | Builder prebuilt downloads are verified only against their own manifest; "signed = exact" is unenforced |
| `EMBER-RECIPE-6` | Medium | No approval/digest or NEEDS-expansion gate by default in the CLI; `--approve` is opt-in and refused for `--system` |
| `EMBER-RECIPE-7` | Low | Release limits falsely claim Landlock confines Recipe programs |
| `EMBER-RECIPE-8` | Low | Sysusers creation permits explicit uid/gid 0 for new names and duplicate ids |
| `EMBER-RECIPE-9` | Low | Effects-recipe read-only mount view silently falls back to the live root |
| `EMBER-RECIPE-10` | Low | Mirror-fallback install scenario is not gated for EmberOS |

### 13 — Backup and restore

| ID | Severity | Finding |
|---|---|---|
| `EMBER-BACKUP-1` | High | No backup system ships: no wrapper, schedule, status or reminders — only raw restic |
| `EMBER-BACKUP-2` | High | Documented headless mount steps fail on the default A/B install; no unmount step |
| `EMBER-BACKUP-3` | Medium | Docs backup command backs up its own restore destination (`~/Restored`) |
| `EMBER-BACKUP-4` | Medium | `restic check` as documented does not verify the data; after-reinstall flow omits mount/password |
| `EMBER-BACKUP-5` | Medium | Automated coverage proves almost none of the documented user flow; no backup scenario exists |
| `EMBER-BACKUP-6` | Medium | Backup covers only the caller’s home; Ember-critical `/etc`/`/var` state has no documented backup path |
| `EMBER-BACKUP-7` | Medium | Password handling forces interactive typing on every run; no strength, file, or second-key guidance |
| `EMBER-BACKUP-8` | Low | SFTP/cloud claims exceed the shipped docs and default set |
| `EMBER-BACKUP-9` | Low | Version pins are hand-moved with no cross-version or post-update repo test; glibc comment understates requirements |
| `EMBER-BACKUP-10` | Low | Backup/update ordering traps on A/B; no “finish and unmount before updating” guidance |

### 14 — Release provenance and publication

| ID | Severity | Finding |
|---|---|---|
| `EMBER-RELEASE-1` | High | `release publish` creates the GitHub release non-draft; it is public before assets and channel exist |
| `EMBER-RELEASE-2` | Medium | Gate→publish binding covers only the ISO SHA-256; the signed files systems actually fetch are not bound to the gate report |
| `EMBER-RELEASE-3` | Medium | Weekly `sources-check` never checks EmberOS, and its only run ever failed |
| `EMBER-RELEASE-4` | Medium | Published "tested" runs are labelled "(A/B, desktop)" for a headless server OS |
| `EMBER-RELEASE-5` | Medium | Licence completeness is asserted unconditionally for RPM systems; user-facing copy overclaims |
| `EMBER-RELEASE-6` | Medium | No byte-reproducibility for the ISO (or whole OS); busybox check fell back to the local store |
| `EMBER-RELEASE-7` | Low | Release tags are unsigned, and the releases-repo tag names the wrong commit |
| `EMBER-RELEASE-8` | Low | Publication infrastructure copy/settings still describe only LevitateOS + AcornOS |
| `EMBER-RELEASE-9` | Low | Gate report is an unsigned local file; "gate: pass" glosses one cached cell and two skipped steps |
| `EMBER-RELEASE-10` | Low | Provenance checks prove submodule SHAs exist somewhere, not that they are the pinned gitlinks; builder ignores untracked files |
| `EMBER-RELEASE-11` | Low | Publish does not reject unexpected extra assets on the GitHub release |
| `EMBER-RELEASE-12` | Low | `release.json` publishes an empty `base_manifest` placeholder; delta manifest silently absent |
| `EMBER-RELEASE-13` | Info | Plain signing key: warning is ephemeral, no artefact records it |
| `EMBER-RELEASE-14` | Info | Small integrity/copy inconsistencies |

### 15 — Release gate and test coverage

| ID | Severity | Finding |
|---|---|---|
| `EMBER-GATE-1` | High | Security-baseline checks in the installed-boot script are conditional and grep-only; a pass cannot show which ran |
| `EMBER-GATE-2` | High | No end-to-end SSH login to an *installed* EmberOS is ever tested |
| `EMBER-GATE-3` | Medium | Updated systems' security and server posture is never verified; the gate cannot see the known audit/lockdown downgrade |
| `EMBER-GATE-4` | Medium | ESP/firmware scenarios exist but are excluded from the release gate |
| `EMBER-GATE-5` | Medium | No power-loss-during-update, disk-full, or mid-update network-failure cells |
| `EMBER-GATE-6` | Medium | `cached` counts as pass at publish time, and publish revalidates only the report's shape |
| `EMBER-GATE-7` | Medium | recmcp coverage on Ember is one mutable-mode cell; the A/B agent path and agent events are untested there |
| `EMBER-GATE-8` | Medium | Backup and web-console claims outrun their tests |
| `EMBER-GATE-9` | Medium | `--allow-missing-hardware` is mechanically narrow but effectively waives VM-testable behaviour, not just hardware |
| `EMBER-GATE-10` | Medium | Update cells prove the mechanism with a throwaway key and revocation-check skipped; the from-serial set is dynamic and unasserted |
| `EMBER-GATE-11` | Low | Pass evidence can silently contain sub-checks that "did not run" |
| `EMBER-GATE-12` | Low | The published-level gate runs after publishing and is not a publish precondition; the full evidence trail is local and prunable |

### 16 — Documentation and public claims

| ID | Severity | Finding |
|---|---|---|
| `EMBER-DOCS-1` | High | "First production release" label is unqualified where it is repeated |
| `EMBER-DOCS-2` | High | Plain-text release signing key is absent from the public limits |
| `EMBER-DOCS-3` | Medium | Updating page and agent page still say EmberOS updates / recmcp are untested |
| `EMBER-DOCS-4` | Medium | Boot-option migration after update is only in the release notes, not the Updating guide |
| `EMBER-DOCS-5` | Medium | Privacy page is inaccurate for EmberOS in four places |
| `EMBER-DOCS-6` | Medium | Channel-help URL sends EmberOS users to the LevitateOS verification page |
| `EMBER-DOCS-7` | Medium | Disk encryption and unprotected boot files are undisclosed for EmberOS |
| `EMBER-DOCS-8` | Low | "What was tested" does not contain the runs behind the headline claims |
| `EMBER-DOCS-9` | Medium | "Open 9090 on a trusted network" firewall instructions do not bind anything to the trusted zone |
| `EMBER-DOCS-10` | Low | Server-group lists and support-policy supply-chain claim omit `backup` (and its Fedora origin) |
| `EMBER-DOCS-11` | Low | Troubleshooting Secure-Boot answer describes a signed-release path EmberOS 1.2 does not have |
| `EMBER-DOCS-12` | Low | Backup docs never say no schedule is installed |

### 17 — Base rootfs and OS contract

| ID | Severity | Finding |
|---|---|---|
| `EMBER-ROOTFS-1` | Medium | No polkit daemon anywhere, while polkit-mediated admin tools and policies ship |
| `EMBER-ROOTFS-2` | Low | dracut ships in full although the builder asserts "there is no dracut" |
| `EMBER-ROOTFS-3` | Low | Build-tooling dotfiles ship at `/` in the EROFS and base.tar, and are copied to installed roots |
| `EMBER-ROOTFS-4` | Low | Hand-replicated systemd presets silently drop upstream-preset units, undocumented |
| `EMBER-ROOTFS-5` | Low | `/etc/system-release` (and `redhat-release`) declared provided-elsewhere but never written |
| `EMBER-ROOTFS-6` | Low | Shipped sudoers is C sudo's file, but the binary is sudo-rs; wheel rule duplicated |
| `EMBER-ROOTFS-7` | Low | Cross-distro residue: Fedora/RPMFusion/Valve keys and dnf configs ship with no dnf/rpm binary |
| `EMBER-ROOTFS-8` | Info | Vestigial `systemd-oom` account with no oomd; smartd disabled with mail alerts to no MTA |
| `EMBER-ROOTFS-9` | Info | chrony keeps Rocky's unauthenticated pool; the Fedora-pool rewrite does not apply |

### 18 — Cryptography, keys and secrets

| ID | Severity | Finding |
|---|---|---|
| `EMBER-CRYPTO-1` | Critical | One clear-text release key signs the production release; no root key, no revocation |
| `EMBER-CRYPTO-2` | High | Shipped kernel's module-signing private key is retained on the build machine after publish |
| `EMBER-CRYPTO-3` | High | Default disk encryption is defeated by ESP tampering; Ember notes omit encryption and this limit |
| `EMBER-CRYPTO-4` | Medium | LUKS disk.key is never rotated; passphrase rotation does not revoke it |
| `EMBER-CRYPTO-5` | Medium | Installer-set passwords have no quality/length enforcement; initial hashes are sha512crypt |
| `EMBER-CRYPTO-6` | Medium | Signed-module/boot hardening is soft-fail and absent on updated systems |
| `EMBER-CRYPTO-7` | Low | recpart writes secret files world-readable before chmod |
| `EMBER-CRYPTO-8` | Low | "revocations: checked" is reported on bases where revocation cannot apply |
| `EMBER-CRYPTO-9` | Low | Channel freshness is warn-only and renewal is a manual 45-day signer run |
| `EMBER-CRYPTO-10` | Low | Future age-encrypted keys may use a 12-character passphrase |
| `EMBER-CRYPTO-11` | Low | Cloning an installed disk silently duplicates machine identity and host keys |

### 19 — Hardware, firmware and server platform

| ID | Severity | Finding |
|---|---|---|
| `EMBER-HW-1` | High | Whole classes of server storage controllers (and all SAN boot) are not in the kernel at all |
| `EMBER-HW-2` | Medium | Hardware records are missing (disclosed), and the gate that was waived would not prove much anyway |
| `EMBER-HW-3` | Medium | The Ember hardware checklist and collector do not cover the server platform |
| `EMBER-HW-4` | Medium | Root on software RAID or LVM cannot boot: the installed initramfs has no md/LVM assembly |
| `EMBER-HW-5` | Medium | No BMC/IPMI userspace: kernel modules exist, nothing can talk to the BMC |
| `EMBER-HW-6` | Medium | No automatic hang recovery: hardware watchdog never armed, lockup detectors do not panic |
| `EMBER-HW-7` | Medium | Intel ECC is unreported: no Intel EDAC driver in the shipped kernel, no RAS userspace |
| `EMBER-HW-8` | Medium | Every gate cell runs one virtio device profile; the server-relevant paths are never exercised, even in a VM |
| `EMBER-HW-9` | Medium | LUKS is preselected for a headless server, with no TPM or network unlock to survive a reboot |
| `EMBER-HW-10` | Medium | Secure Boot off (accurately disclosed) still means a default-configured server will not boot, and there is no signed path |
| `EMBER-HW-11` | Low | PCIe error reporting, SR-IOV and NIC teaming are off in the shipped kernel |
| `EMBER-HW-12` | Low | Suspend remains enabled on the server; only hibernation is turned off |
| `EMBER-HW-13` | Low | Crash capture is impossible: kexec is disabled at boot and no crashkernel/kdump payload exists |
| `EMBER-HW-14` | Low | Serial console is hard-coded to ttyS0 @ 115200; other BMC SOL ports get nothing |
| `EMBER-HW-15` | Low | Kernel is capped at 256 CPUs; high-core-count servers are silently truncated |
| `EMBER-HW-16` | Low | Microcode reaches the machine only inside a full release, and Broadwell-EP/EX is excluded entirely |
| `EMBER-HW-17` | Low | Server dataplane tooling gaps: no nvme-cli, no fwupd route, no sensor readers |
| `EMBER-HW-18` | Info | "Server-only configuration" is overstated: the full desktop/laptop driver stack ships |

### 20 — Adversarial red-team chains

| ID | Severity | Finding |
|---|---|---|
| `EMBER-CHAIN-1` | High | Release-key compromise → signed hostile update → irrevocable fleet-wide root |
| `EMBER-CHAIN-2` | High | Malicious/compromised Recipe (index, Ginux build, or payload) → exfiltration + persistence that survives A/B rollback |
| `EMBER-CHAIN-3` | High | Compromised/low-trust process as the agent user → recmcp root helper → persistent root (agent-with-root abuse) |
| `EMBER-CHAIN-4` | High | Network → admin root (or permanent admin lockout): recweb/SSH password surface behind one firewall |
| `EMBER-CHAIN-5` | High | ESP write access (physical or any root/code-exec foothold) → fake LUKS prompt → passphrase + disk.key → permanent data compromise |
| `EMBER-CHAIN-6` | High | Power loss / disk-full / bad kernel → bricked or silently downgraded server (A/B windows + mutable no-trial) |
| `EMBER-CHAIN-7` | Medium | Local unprivileged user/service compromise → root: unrestricted kernel surface, no MAC, passwordless guards |
| `EMBER-CHAIN-8` | Medium | DoS & evidence destruction: audit flood/rotate/suspend, disk fill, hung-server with no watchdog/BMC recovery |
| `EMBER-CHAIN-9` | Medium | Backup compromise → unrecoverable server: no schedule, broken headless mount, unverified checks, home-only scope |
| `EMBER-CHAIN-10` | Medium | Admin-recovery deadlock: encrypted headless server, no TPM/network unlock, no header backup, recovery paths that fight each other |
