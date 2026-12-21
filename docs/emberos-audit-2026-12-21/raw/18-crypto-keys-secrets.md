# EmberOS 1.2 serial 3 — cryptography, keys, secrets and trust material

Auditor 18. Date: 2026-12-21. Target: `/home/vince/Projects/lev-wt/final`
(checkout `4daac15f`, release built from `c0f734b9`), local release folder
`.artifacts/out/ember/releases/release/A2cvRiaBjU95lOUI/`, published GETs from
`LevitateOS/releases`.

Method: code, configs, public keys/signatures, artifact listings and gate
reports only. No private-key or token file contents were opened, read or
copied; where a key file's existence is cited it is by name/stat only, never
content.

Verdict: the cryptography primitives and verification code are mostly sound
(Ed25519 over exact bytes, SHA-256-pinned downloads, LUKS2/Argon2id, no
shipped host keys or test hooks). The release nevertheless fails a
production trust bar on key custody: one clear-text release key, no root
key, no revocation, and a retained kernel module-signing key on the build
machine. Default-on disk encryption is not protected by any boot-chain
authentication and Ember's own release notes omit that limit.

## Findings

### EMBER-CRYPTO-1 — Critical — One clear-text release key signs the production release; no root key, no revocation

- Confidence: confirmed-by-code, confirmed-by-artifact, confirmed-by-docs
- Evidence:
  - `SECURITY.md:31`: "Today there is one key, the release key `2026-11`, and
    it is a plain file on the owner's machine; releases 1.1 and 1.2 are
    signed with it and carry no other key… has not happened as of 1.2".
  - `docs/release-keys.md:23-26,80-90,98-113`: private half is today the
    plain `~/.config/levitate/release.key`; the age-encrypt step is scheduled
    "right after the 1.1 publish" and still described as pending.
  - `docs/release-runbook.md:185-199`: the publish commands for this release
    carry `--allow-plain-key` ("required while signing uses the plain key
    file").
  - `distro/keys/release/README.md:23-24`: folder holds `2026-11.pub` alone,
    no root key, no list, cut-off "not set"; `git ls-files` folder contains
    only `2026-11.pub` + README.
  - Artifact: `release.json`/`stable.json` in the release folder and the
    published channel both carry exactly one key
    (`9G114LTUFWh3s/hKJGfg2HPtkQcemxX+baWHA/C0ScE=`, role `release`);
    `base.tar.zst` listing shows only
    `usr/share/levitate/release-keys/2026-11.pub`; GET of published
    `channels/revoked.json` returned HTTP 404.
  - `tools/recupdate/src/trust.rs:376-381`: with no root key in the base,
    `checked = true` and revocation is inert ("no list … can apply to it").
  - The mitigation exists but is bypassed for this key:
    `tools/release-key/src/main.rs:344-372` refuses a plain seed unless
    `--allow-plain-key`; `xtask/src/tasks/release/signer.rs:46-60,85-87,232-240`
    falls back to the plain file and forwards the flag. The installed signer
    binary itself is correctly root-owned 0755 and reports commit
    `65b554fa…` (matching the release pin), so the bypass is a custody
    decision, not missing tooling. `SECURITY.md:31`'s "sign only through a
    separate signer program has not happened" is also now imprecise: signing
    does go through the signer, but with a clear-text seed the signer's
    passphrase/non-dumpable protections do not protect the key at rest.
- Impact / attack path: any process running as the owner user on the dev
  machine (the same user that runs agent sessions, per
  `docs/production-readiness-designs/02-release-key-and-channel-trust.md:11`)
  can read the 44-character clear-text seed (recorded mode 0600 at creation,
  ibid.) and forge `release.json`/`stable.json` that every EmberOS 1.2
  (and 1.0/1.1) system accepts via `recupdate`/`recab update`/installer.
  There is no root key with which to withdraw `2026-11`; recovery after a
  suspected leak requires a future release carrying a root key and then a
  reinstall from a new ISO for systems that took a forged update
  (`docs/release-keys.md` runbook). This is the disclosed `no-revocation`
  limit, but the disclosure is incomplete in the user-facing release data:
  `docs/website/src/releases/emberos-1.2.json:47-57` lists `no-revocation`
  yet never mentions the clear-text key, while its contents claim the
  installer "verifies the release signature".
- Recommended fix: run the documented encrypt step now
  (`levitate-release-key encrypt …` + shred, offline backup already recorded
  in `docs/release-readiness.md:16`); perform the offline root-key and
  `2026-12` ceremonies in `docs/release-keys.md`; ship the next serial with
  `*.root.pub` + first revocation floor + new release key, set the cut-off
  in `distro/keys/release/README.md`, and retire (bridge, then revoke)
  `2026-11`. Until then add the plain-key fact to Ember's release limits.

### EMBER-CRYPTO-2 — High — Shipped kernel's module-signing private key is retained on the build machine after publish

- Confidence: confirmed-by-code, confirmed-by-artifact-metadata
- Evidence:
  - `xtask/src/tasks/kernels/publish.rs:490-560` (`package`) tars only an
    allowlist (runtime: `kernel.release`, `.config`, `vmlinuz`, modules;
    debug: `System.map`, `.config`), so the key is not in the published
    assets — verified: no `signing_key.pem` name in `base.tar.zst`,
    `boot.tar.zst`, initramfs listings or ISO pattern scan.
  - `xtask/src/tasks/kernels/publish.rs:810-848` (`upload`) contains no
    deletion of `build/certs/signing_key.pem` and no refusal if a staged
    path is a private key; searching the file for `signing_key` finds no
    handling at all. This is design 19 item 4/D7
    (`docs/production-readiness-designs/19-kernel-and-mac-hardening.md:107,216`),
    still unimplemented.
  - Stat-only check (content never read): the ephemeral key for the shipped
    kernel still exists at
    `.artifacts/kernel/ember/6.18.70-ember/build/certs/signing_key.pem`
    (`-rw------- vince 5122`, built the morning of the release).
  - `tools/recipe/src/inputs/discover.rs:549-558` explicitly whitelists
    `…/kernel-build/certs/signing_key.pem` as stageable Recipe input, so
    for Recipe-built kernels the key also transits the local Recipe store.
- Impact: kernel modules in the image are signed with this key
  (`CONFIG_MODULE_SIG_ALL=y`, `_shared/kconfig:615-617`) and the installed
  init turns `sig_enforce` on. Whoever obtains the retained key from the
  build machine (same owner-user/agent exposure as EMBER-CRYPTO-1) can
  sign a malicious module that loads on every EmberOS 1.2 system.
- Fix: implement D7 — refuse to package when any staged path matches
  `signing_key.pem`/`*.priv`, delete the key after a successful upload
  (rerun then fails with a rebuild message), and generate it only inside
  the ephemeral build sandbox.

### EMBER-CRYPTO-3 — High — Default disk encryption is defeated by ESP tampering; Ember notes omit encryption and this limit

- Confidence: confirmed-by-code, confirmed-by-artifact
- Evidence:
  - Encryption is preselected: `tools/tui/apps/install/disk-plan/src/machine.ts:29,79`
    (`encrypt: true`).
  - Boot chain is unauthenticated: PE certificate table is empty (size 0)
    for `/EFI/BOOT/BOOTX64.EFI` and all three UKIs in the shipped ISO
    (parsed from the artifact); Secure Boot signing exists only as optional
    env-var tooling (`distro/builder/src/release.rs:531-569`,
    `tools/recuki/src/lib.rs:263-348`) and was not used.
  - The passphrase/recovery key is typed into the ESP-resident initramfs
    (`tools/recinit/templates/init_installed.template:79-147`).
  - No TPM measured unlock is wired up: no `cryptenroll`/PCR enrollment
    anywhere in `tools/` installer/init code (only the RPM-shipped
    `systemd-cryptenroll` binary is present in `base.tar.zst`).
  - Disclosure gap: `boot-files-unencrypted` in
    `docs/website/src/releases/limits.json:387-397` applies only to
    levitateos/acornos; `emberos-1.2.json` neither lists it nor mentions
    that encryption is preselected (contrast
    `levitateos-1.2.json:35`, which says so). The installer page
    (`pages.tsx:361`) promises a switched-off stolen computer "keeps its
    data only when encrypted" with no ESP warning anywhere in disk-plan.
- Impact: an evil-maid attacker with brief physical access replaces the
  ESP initramfs/boot entry, captures the LUKS passphrase or recovery key
  at next boot (and can read `disk.key` from the unlocked root), defeating
  the confidentiality the preselected encryption appears to offer.
  `secure-boot-off` is disclosed, but its consequence for the passphrase
  prompt is not.
- Fix: add `boot-files-unencrypted` to Ember's limits and a plain warning
  on the encryption page; longer term sign UKIs/systemd-boot with the
  existing recuki path and/or enroll a TPM2 PCR token for the LUKS slots
  in the recinit unlock step.

### EMBER-CRYPTO-4 — Medium — LUKS disk.key is never rotated; passphrase rotation does not revoke it

- Confidence: confirmed-by-code
- Evidence:
  - Slot layout: slot 0 passphrase (Argon2id), slot 1 recovery key
    (Argon2id), slot 2 disk key with `--pbkdf pbkdf2
    --pbkdf-force-iterations 1000` (`tools/recpart/src/exec.rs:526-620`);
    disk key is 64 random bytes (`tools/recpart/src/passphrase.rs:34-35,258-272`).
  - The same disk key is stored plaintext (root-only) at
    `usr/lib/recab/disk.key` in both roots (`tools/recab/src/luks.rs:15-16,135-141`;
    `tools/recab/REQUIREMENTS.md:53-56,367` says 0400, code writes 0600),
    opens `/var` and the other root automatically at boot
    (`init_installed.template:444,859`), and authorizes header writes.
  - `recab passphrase` rotates only slot 0 or 1, authorized by the disk key
    (`tools/recab/src/passphrase.rs:57,120-141`); no code path kills/re-adds
    slot 2 (search finds no disk-key rotation).
- Impact: compromise of the booted root at any time (e.g. a root-running
  agent/service — the product premise) yields `disk.key`, which permanently
  opens `/var` + other root offline and can re-key slots 0/1 directly with
  cryptsetup. Changing the passphrase/recovery key afterwards does not
  revoke that copy. (The PBKDF2-1000 cost itself is not brute-forceable
  against a 64-byte random key; the defect is lifecycle, not KDF strength.)
- Fix: rotate slot 2 together with passphrase/recovery changes (new random
  disk key written to both roots), or document prominently that
  passphrase rotation does not revoke disk-key holders.

### EMBER-CRYPTO-5 — Medium — Installer-set passwords have no quality/length enforcement; initial hashes are sha512crypt

- Confidence: confirmed-by-code, confirmed-by-artifact
- Evidence:
  - TUI: `tools/tui/apps/install/system-setup/src/presentation/use-setup.ts:381-397`
    accepts any non-empty root password (1 character suffices) and only
    checks the twice-typed match.
  - `tools/recstrap/src/bin/recsetup/apply.rs:195-226` (`read_passwords`)
    rejects only empty passwords; passwords are then set by running
    `chpasswd` in the target (`tools/recstrap/src/bin/recsetup/plan.rs:558-574`).
  - Shipped PAM (`etc/pam.d/system-auth` in `base.tar.zst`, generated by
    `distro/builder/os-recipes/rpm-effects.rhai:112-152`): `pam_pwquality.so …
    local_users_only` with no `enforce_for_root` (`etc/security/pwquality.conf`
    in the artifact leaves `enforce_for_root` commented, default `minlen=8`
    commented), and `pam_unix.so sha512` — so the documented "password
    quality checks" baseline does not govern the password chosen at install,
    least of all root's.
  - SSH password login for ordinary users is on by design
    (`etc/ssh/sshd_config.d/10-hardening.conf`: `PasswordAuthentication yes`,
    artifact-verified), mitigated by `pam_faillock deny=5 unlock_time=900`.
- Impact: a fresh server can be installed with a trivially guessable user
  or root password and then exposed to SSH guessing (rate-limited by
  faillock, but offline-crackable if `/etc/shadow` leaks; sha512crypt is
  far cheaper to crack per guess than yescrypt/Argon2id).
- Fix: enforce a minimum strength in recsetup/TUI (reuse pam_pwquality
  defaults, add `enforce_for_root`), set initial passwords through the PAM
  password stack, and consider yescrypt (`pam_unix … yescrypt`).

### EMBER-CRYPTO-6 — Medium — Signed-module/boot hardening is soft-fail and absent on updated systems

- Confidence: confirmed-by-code
- Evidence: `distro/variants/_shared/kconfig:612`
  `CONFIG_LOCK_DOWN_KERNEL_FORCE_NONE=y`, no `CONFIG_MODULE_SIG_FORCE`;
  `tools/recinit/templates/init_installed.template:261-276` only warns if
  setting `sig_enforce=1`/disabling kexec fails ("never the end of the
  boot"), and `module.sig_enforce=0` on the cmdline skips it entirely.
  `lockdown=integrity` is added only as a boot-entry option for fresh
  headless installs (`tools/recstrap/src/bin/recsetup/plan.rs:930-942`);
  updates keep the source system's options, as `emberos-1.2.json` updating
  notes admit. Sample shipped module
  (`kvm-intel.ko.zst` in `base.tar.zst`) does carry a PKCS#7 module
  signature trailer.
- Impact: on upgraded systems (and any install where the sysfs write
  fails) lockdown defaults to none and module enforcement depends on a
  best-effort initramfs write; the release-notes claim "the installed init
  enforces signed kernel modules" overstates the guarantee.
- Fix: set `CONFIG_MODULE_SIG_FORCE=y` and/or make enforcement failure
  fatal under lockdown; have recupdate/recab add `audit=1
  lockdown=integrity` to boot entries on update instead of only advising
  a manual edit.

### EMBER-CRYPTO-7 — Low — recpart writes secret files world-readable before chmod

- Confidence: confirmed-by-code
- Evidence: `tools/recpart/src/passphrase.rs:300-337` creates `/run/recpart`
  with `create_dir_all` (default mode), then `set_permissions(0o700).ok()`
  (error ignored), and writes passphrase/recovery/disk.key with
  `fs::write` (0666 & umask) before a separate `set_permissions(0o600)`.
  The same create-then-chmod pattern exists in
  `tools/recstrap/target-root/src/lib.rs:503-520` (`write_durable`, tmp
  sibling renamed after chmod, so the destination is safe but the tmp
  secret is briefly loose).
- Impact: on a multi-user live/installer system a local user racing
  `recpart apply` can read the LUKS passphrase, recovery key or disk key
  during the window before chmod; also `/run/recpart` may remain
  traversable if the set_permissions call fails silently.
- Fix: create the directory with `DirBuilder.mode(0o700)` (fail hard) and
  files with `OpenOptionsExt.mode(0o600)` from creation.

### EMBER-CRYPTO-8 — Low — "revocations: checked" is reported on bases where revocation cannot apply

- Confidence: confirmed-by-code
- Evidence: `tools/recupdate/src/trust.rs:376-381` sets `checked=true`
  when no root key exists; `tools/recupdate/src/check.rs:183,304` surfaces
  this as `"revocations":"checked"` in JSON, and
  `testing/install-tests/src/bin/channel-trust.rs:738-753` asserts this
  behaviour. A human-readable stderr note does say no list can apply.
- Impact: JSON/GUI consumers of `recupdate check --json` on every EmberOS
  1.2 system read "checked" while no withdrawn-key list was or could be
  consulted — the exact false assurance revocation reporting exists to
  avoid.
- Fix: emit a third state (e.g. `"no-root-key"`) instead of folding it
  into `"checked"`.

### EMBER-CRYPTO-9 — Low — Channel freshness is warn-only and renewal is a manual 45-day signer run

- Confidence: confirmed-by-code, confirmed-by-artifact
- Evidence: published/local `stable.json` `channel.expires=2027-02-04`
  (45 days after issue); `tools/recupdate/src/trust.rs:521,573-663`
  freshness problems produce a warning, never a refusal, and
  `load_channel` proceeds. Renewal is the manual monthly
  `cargo xtask release refresh all` (`docs/release-keys.md` Routine;
  the releases-repo workflow only alerts below 10 days).
- Impact: freezing/replaying the current signed channel hides newer
  releases indefinitely (serial checks prevent rollback below installed,
  so this is a freeze, not a downgrade); if refresh lapses, every system
  warns stale forever while still accepting the channel.
- Fix: documented design, but for a production claim either automate
  refresh under the encrypted-key ceremony of EMBER-CRYPTO-1 or refuse
  `apply` (not `check`) on an expired channel after a grace period.

### EMBER-CRYPTO-10 — Low — Future age-encrypted keys may use a 12-character passphrase

- Confidence: confirmed-by-code
- Evidence: `tools/release-key/src/main.rs:31` `MIN_PASSPHRASE = 12`,
  enforced only by length (`:247-261`); scrypt work factor is fixed at
  logN 18 (`:33,265-278`); the same floor protects the GitHub publish
  token (`:653-669`). No strength estimator exists.
- Impact: none for 1.2 (the signing key is plain; no `.age` key exists
  yet), but the offline root key planned in `docs/release-keys.md` is a
  decades-long secret: a human-chosen 12-character passphrase is the
  weakest link if a USB/paper copy is stolen.
- Fix: require ≥20 characters (or a zxcvbn-style score) for `--role root`
  and token encryption, and print the passphrase-generation guidance at
  keygen time.

### EMBER-CRYPTO-11 — Low — Cloning an installed disk silently duplicates machine identity and host keys

- Confidence: confirmed-by-code
- Evidence: `distro/builder/guest/installed/system-setup.sh:158-186` —
  `machine-id` exits 0 if a valid ID already exists, `ssh-keygen -A`
  never overwrites existing host keys; rerunning `recsetup` on a cloned
  target therefore keeps the source machine's ID and SSH host keys. No
  clone/regenerate warning was found in the install/backup docs.
- Impact: VM-template or disk-image reuse gives two machines the same
  machine-id and SSH host identity (and recweb TLS key), enabling
  impersonation/confusion between clones.
- Fix: document the regeneration steps (`rm /etc/machine-id`, `ssh-keygen
  -A` after removing old host keys, recweb cert removal) for imaged
  installs, or warn when recsetup finds a pre-seeded identity.

## Verified correct

- Signature scheme: Ed25519 over the exact bytes of `release.json`/
  `stable.json` (no re-serialisation on verify:
  `tools/recupdate/src/release.rs:488-511`, `tools/recupdate/src/trust.rs:77-81,245-280`;
  signer `tools/release-key/src/main.rs:590-615`). Independently verified
  both files against committed `2026-11.pub` with the installed signer
  (`verify` OK, one-line sigs, 89 bytes each). ISO SHA-256 in the signed
  manifest matches the artifact; `sha512sum -c emberos-x86_64.sha512` OK.
- Verifier trust roots come only from the local key folder
  (`/usr/share/levitate/release-keys/*.pub`); the manifest's own `keys`
  array is ignored by recupdate, so a manifest cannot inject a trust root.
  Schema/OS/serial checks, HTTPS-archive rule (with the documented
  local-http exception), and size+SHA-256 checks on every download are
  present (`tools/recupdate/src/release.rs:283-312,488-511`,
  `tools/recupdate/src/fetch.rs:221-240`).
- Revocation machinery (for future root-carrying bases) is well built:
  root-only list signatures, kind/schema checks, serial anti-rollback
  against the remembered list, union of floor+remembered+online lists,
  root entries ignored (`tools/recupdate/src/trust.rs:290-508`).
- Signer hygiene: `PR_SET_DUMPABLE` off at start, passphrase only from
  `/dev/tty` without echo, zeroized seed, `getrandom` key generation,
  refuse-overwrite, token command refuses a TTY stdout
  (`tools/release-key/src/main.rs:109-149,219-261,412-434,671-697`).
  xtask refuses a non-root-owned signer (unless `--signer` is explicit),
  cross-checks the SHA-256 the signer prints, and verifies signatures
  against the release's own and currently-trusted keys before upload
  (`xtask/src/tasks/release/signer.rs:36-72,111-131`,
  `xtask/src/tasks/release/publish.rs:96-124,312-348`).
- Builder key handling: only `git ls-files`-tracked `*.pub` files enter
  the image, with format validation and root-signed floor verification
  (`distro/builder/src/recipe/tools.rs:1451-1560`); Rocky RPMs are
  signature-checked with `rpmkeys` against the committed Rocky 10 key at
  lock time (`xtask/src/tasks/base.rs:627,1155-1185`), and Recipe installs
  are SHA-256-pinned from the signed release manifest.
- No secret leakage in shipped artifacts (name/pattern scans only):
  `base.tar.zst` (21,698 entries), `boot.tar.zst`, `parts-server.tar.zst`,
  `recipes.tar.zst`, both initramfs cpio listings (419 / 1,063 entries),
  the live-overlay tree (659 files) and a raw ISO pattern scan found no
  `ssh_host_*`, `disk.key`, `authorized_keys`, `signing_key.pem`,
  `BEGIN … PRIVATE KEY`, `BOOT_INJECT` or test-hook content in the
  release media. `etc/machine-id` in the base is 0 bytes (0444);
  `/etc/shadow` has root locked (`!`) and every system account locked;
  no extra user exists in the shipped `etc/passwd`.
- SSH host keys: none shipped; they are seeded per machine at install
  when sshd is enabled (`system-setup.sh:181-194`,
  `tools/recstrap/src/bin/recsetup/plan.rs:655-661`), otherwise generated
  by systemd `sshd-keygen` on first enable. Shipped sshd hardening
  (artifact `10-hardening.conf`): `PermitRootLogin prohibit-password`,
  `PermitEmptyPasswords no`, `MaxAuthTries 4`, `LoginGraceTime 30`,
  `X11Forwarding no`, idle-close. faillock 5 tries/900 s is in the shipped
  PAM stack.
- LUKS construction (apart from EMBER-CRYPTO-3/4): LUKS2 AES-XTS-512,
  Argon2id with 1 GiB/4-thread/2 s targets for slots 0–1, 64-character
  modhex recovery key (~256-bit), fresh keys per install, secrets only in
  0600 files under `/run/recpart` and removed after apply (except the
  disk-key handoff), passphrase never on a command line or in JSON.
  Gate report cells `encrypted` pass for ember in both A/B and mutable
  modes, including the scenario's raw-disk search for passphrase/recovery/
  disk-key bytes (`testing/install-tests/src/scenarios/encrypted.rs:23,449-460`).
- Live-media test hooks: release-media gate cell passes on the real ISO
  (BOOT_INJECT ignored, no sshd, no `/root/.ssh/authorized_keys`); the
  residual `/run/boot-injection/payload.env` string in the shared
  install-ux launcher only gates the serial install screen and opens
  nothing on release media (`distro/builder/guest/install-ux/install-ux.sh:21-29`).
- CA trust: Rocky `ca-certificates` extracted via `update-ca-trust` at
  build (118-root `tls-ca-bundle.pem` in the artifact,
  `distro/builder/os-recipes/rpm-effects.rhai:300-416`); recupdate/Recipe
  use ureq `native-certs` (system roots) with Ed25519 signatures and
  SHA-256 pins as the actual trust decision, so a TLS MITM cannot forge a
  release, only withhold it.
- No default passwords found: base accounts locked, no credentials in the
  default server-set recipes (network/firewall/manuals/filesystems/
  web-console/backup), restic repository password is user-chosen at
  `restic init` per the backup docs.
- TPM/entropy basics: kernel has TPM drivers built in
  (`_shared/kconfig:543-545`) and the base ships the systemd TPM tooling,
  but nothing enrolls LUKS to the TPM (see EMBER-CRYPTO-3). Randomness
  consumers inspected (release-key `getrandom`, recpart `/dev/urandom`
  with `read_exact`, recweb/recmcp session tokens) fail closed on short
  reads; the one clock/PID fallback (`tools/reclogin/.../paint/mod.rs:114-132`)
  is explicitly for a non-secret picture choice.
