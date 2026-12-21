# Area 18 review — cryptography, keys, secrets and trust material

- Date: 2026-12-21
- Reviewer: DeepSeek reviewer 18 (adversarial subagent)
- Target: `/home/vince/Projects/lev-wt/final` at `71d8ea57` (release built from `c0f734b9`), release folder
  `.artifacts/out/ember/releases/release/A2cvRiaBjU95lOUI/`, published `LevitateOS/releases@main` via read-only GET.
- Read-only. No private key or token file contents were read; the retained kernel signing key was stat'd only.
  The installed signer was run only for `--version` and public `verify`.

## Verdict summary

- Assigned findings: 11.
- **Confirmed** (core evidence verified): **10** — CRYPTO-1, 2, 3, 4, 5, 6, 8, 9, 10, 11, with corrections/duplicates below.
- **Overstated / wrong mechanism**: **1** — CRYPTO-7 (real code smell, but the stated recpart race/impact is wrong).
- **Wrong-or-refuted**: **0 findings entirely refuted**; however one material supporting claim is refuted
  (CRYPTO-9's "releases-repo workflow alerts below 10 days": no such workflow is deployed), plus citation/imprecision fixes.
- **Unverifiable**: **0**.
- **Duplicate/cross-area overlap**: **10 of 11** (all except CRYPTO-10); severity conflicts exist for
  CRYPTO-1 (Critical) vs RELEASE-TRUST-1/DOCS-2 (High), CRYPTO-2 (High) vs BOOT-7/KERN-2 (Medium),
  CRYPTO-4 (Medium) vs INSTALL-7 (Low), CRYPTO-5's sha512 part vs AUTH-7 (Low), CRYPTO-8 (Low) vs
  RELEASE-TRUST-2 (Medium), and CRYPTO-9 (Low) vs RELEASE-TRUST-3 (Medium).

## Corrections table

| Finding ID | Audit claim/severity | Verdict | Evidence | Suggested correction |
|---|---|---|---|---|
| EMBER-CRYPTO-1 | Critical — one clear-text release key, no root key/revocation | Confirmed; duplicate (RELEASE-TRUST-1, DOCS-2, CHAIN-1); minor citation drift | `SECURITY.md:31`, `docs/release-keys.md:23-29`; `distro/keys/release/` only `2026-11.pub`; `release.json`/`stable.json` key `9G114L…`; base tar has only `usr/share/levitate/release-keys/2026-11.pub`; published `channels/revoked.json` HTTP 404; `trust.rs:376-381`; signer `/usr/local/bin/levitate-release-key` root-owned 0755, commit `65b554fa…`. | Keep Critical and dedupe with RELEASE-TRUST-1/DOCS-2. Correct minor cites: README cut-off is line 45, runbook flag is lines 182-185. Do not treat `release-readiness.md:16`'s recorded backup as sufficient: it predates age encryption, so it is a clear-text offline copy that must be destroyed/replaced, not just shred the working `release.key`. |
| EMBER-CRYPTO-2 | High — retained kernel module-signing private key | Confirmed; duplicate (BOOT-7, KERN-2) | `publish.rs:490-560` allowlist excludes key; upload at `:810-839` has no key deletion/refusal; stat only: `.artifacts/kernel/ember/6.18.70-ember/build/certs/signing_key.pem` `-rw------- vince 5122`; `discover.rs:548-556` whitelists it; `CONFIG_MODULE_SIG_ALL=y`; decompressed `kvm-intel.ko.zst` ends `~Module signature appended~`; design 19 D7 unimplemented. | Keep the finding; count once with BOOT-7/KERN-2. High is defensible because the key remains permanent after release-key encryption, though today it is dominated by CRYPTO-1's same-user clear-text release key. Minor line range for `upload` should end at ~839. |
| EMBER-CRYPTO-3 | High — default LUKS defeated by ESP tampering; Ember notes omit limit | Confirmed; duplicate (BOOT-4, DOCS-7, CHAIN-5) | TUI `machine.ts:29,79` `encrypt:true`; parsed PE certificate table size 0 for `EFI/BOOT/BOOTX64.EFI` and three `EFI/Linux/*.efi`; template prompt `:79-147`; `limits.json:387-397` os list excludes `emberos`; `emberos-1.2.json:47-57` omits it; `pages.tsx:361` promise verified. | **Consolidated report cites `machine.ts:60` — wrong (that is an event type); use `:29,79`.** Evidence "only `systemd-cryptenroll` binary" understates shipped TPM pieces (`libcryptsetup-token-systemd-tpm2.so`, `systemd-tpm2-setup*`, dracut 91tpm2-tss), but no enrollment code exists. Dedupe with BOOT-4/DOCS-7. |
| EMBER-CRYPTO-4 | Medium — slot-2 `disk.key` never rotated; passphrase change does not revoke it | Confirmed; duplicate (INSTALL-7 Low, CHAIN-5) | `recpart/exec.rs:558-600` adds slot 2 with PBKDF2-1000; `recab/passphrase.rs:54,120-168` rewrites only slots 0/1 using `disk.key`; `luks.rs:136-145` writes 0600 though `REQUIREMENTS.md:53-56,367` says 0400; init opens `/var`/other root with `disk.key` at `:444,859`. | Resolve duplicate/severity with INSTALL-7 (Medium reasonable; Low also arguable because root access is already required). Scope as A/B-only; optionally note doc/code 0400-vs-0600 drift. |
| EMBER-CRYPTO-5 | Medium — installer passwords lack quality/length enforcement; sha512crypt initials | Confirmed; duplicate (AUTH-1 Medium; sha512 part AUTH-7 Low) | TUI `use-setup.ts:381-400` accepts any non-empty twice-typed password; `recsetup/apply.rs:195-225` rejects only empty; `plan.rs:558-574` pipes to `chpasswd`; artifact `etc/pam.d/system-auth` has `pam_pwquality.so … local_users_only` no `enforce_for_root` and `pam_unix.so sha512`; `pwquality.conf` leaves `minlen`/`enforce_for_root` commented; `10-hardening.conf` has `PasswordAuthentication yes`. | Merge with AUTH-1. Keep Medium. The installed pam_pwquality man page confirms root can override failed checks without `enforce_for_root`; the five-character root password proof is in AUTH-1. |
| EMBER-CRYPTO-6 | Medium — soft-fail module/lockdown hardening; absent on updated systems | Confirmed; duplicate (BOOT-1/2, KERN-1, INSTALL-12, CHAIN-6) | Built `.config` has `# CONFIG_MODULE_SIG_FORCE is not set` and `CONFIG_LOCK_DOWN_KERNEL_FORCE_NONE=y`; `_shared/kconfig:612,615-617`; init template `:261-279` only warns and treats `module.sig_enforce=0` as bypass; `plan.rs:930-942` adds `lockdown=integrity` only fresh headless installs; `emberos-1.2.json:45` admits updates keep old options. | Keep Medium; clarify title: module enforcement is attempted on every boot but fail-open; `lockdown=integrity` is the part absent on updated systems. Dedupe across the six IDs. |
| EMBER-CRYPTO-7 | Low — recpart writes secret files world-readable before chmod | **Overstated / wrong mechanism**; missed real path | `recpart/passphrase.rs:300-337`: `create_dir_all("/run/recpart")`, then `set_permissions(0o700).ok()` **before** any secret file is written; normal success makes the 0644 pre-chmod file unreachable to other users. Only a failed ignored directory chmod leaves `/run/recpart` traversable. The real same-pattern risk is `target-root/lib.rs:503-519` and `recab/passphrase.rs:251-255` → `luks::write_key`: `/run/recab` is 0755 and `write_durable` creates a 0644 temp sibling before chmod, on installed multi-user systems. | Reframe: `/run/recpart` normal path is protected by directory 0700; the risk is the ignored chmod error plus the uncited `recab passphrase` temp-file path under `/run/recab`. Fix still: create directories with `DirBuilder.mode(0o700)`, files with `O_NOFOLLOW/OpenOptionsExt.mode(0o600)` at creation, propagate errors. Keep Low (possibly Medium on multi-user installed systems). Correct CHAIN-5, which repeats the same overstated claim. |
| EMBER-CRYPTO-8 | Low — `revocations:"checked"` on bases where revocation cannot apply | Confirmed; duplicate (RELEASE-TRUST-2 Medium) | `trust.rs:376-381` sets `checked=true` with no root key; `check.rs:183-184,304` uses it; `channel-trust.rs:738-753` asserts this behavior. Human note only appears in stderr/JSON notes, not the headline field. | Dedupe with RELEASE-TRUST-2. Low is the more appropriate severity (Medium in RELEASE-TRUST-2 is arguable but less so); fix with a third state such as `"no-root-key"`. |
| EMBER-CRYPTO-9 | Low — channel freshness warn-only; manual 45-day renewal | Core confirmed; **supporting workflow claim refuted**; duplicate (RELEASE-TRUST-3 Medium) | `stable.json` issued/expires 45 days; `trust.rs:521,573-663`; `fetch.rs:75-82`; `apply.rs:127-137` warn and proceed. Published `LevitateOS/releases` tree `main` contains only README.md, SECURITY.md and `channels/`; `.github/workflows/channel-expiry.yml` is 404. The local template `docs/releases-repo/.github/workflows/channel-expiry.yml` is not deployed, and `docs/release-keys.md:222-224` falsely says it is. | Remove "releases-repo workflow only alerts below 10 days": there is no deployed workflow and no automatic reminder. Merge with RELEASE-TRUST-3; classify freeze as Medium under trust rather than Low here. Fix the stale docs claim or deploy the template. |
| EMBER-CRYPTO-10 | Low — future age-encrypted keys may use 12-char passphrase | Confirmed; impact wording correction; unique | `release-key/src/main.rs:31` `MIN_PASSPHRASE=12`; `:247-261` counts chars only; `:33,265-278` fixed scrypt logN 18; token encryption uses same `new_passphrase` at `:653-669`; no strength estimate. | Keep Low. Correct "USB/paper copy": the paper sheet contains the clear seed itself (no passphrase barrier); the `.age` USB copy is the passphrase-protected case. |
| EMBER-CRYPTO-11 | Low — cloned installed disk duplicates machine-id and SSH host keys | Confirmed; referenced by CHAIN-10; recweb key uncited | `system-setup.sh:158-186` returns 0 for valid machine-id and `ssh-keygen -A` never overwrites existing host keys; plan runs both on A/B at `plan.rs:635-640,659-660`; host keys otherwise generated by sshd-keygen.target (present in artifact); docs lack clone warning. `recweb/src/server/tls.rs` persists `/var/lib/recweb/server.{crt,key}`, so cloned `/var` duplicates TLS identity too. | Keep Low; add the recweb TLS citation. Merge the CHAIN-10 cross-reference. |

## Raw-report issues / consolidated contradictions

- **CRYPTO-9 workflow does not exist.** Raw 18 reports a weekly `LevitateOS/releases` workflow as if it mitigated
  expiry, and the docs repeat it. Actual GitHub `git/trees/main?recursive=1` has only `README.md`, `SECURITY.md`,
  `channels/`; raw workflow URL is 404. Raw area 01 correctly said "nothing monitors it"; raw 18 contradicts it.
  The previous audit (`docs/production-readiness-audit-levitateos-2026-12-09.md`, UPD-07) already recorded the
  reminder as not deployed.
- **CRYPTO-7's "local user racing recpart apply"** is quoted into CHAIN-5. The normal `/run/recpart` directory is
  chmod 0700 before file writes; the actual localized temp-file exposure is in `recab passphrase` (`write_temp` →
  `/run/recab/passphrase-<pid>` with `/run/recab` 0755) and `target-root::write_durable`.
- **CRYPTO-1 documentation citations** are mostly accurate but the README cut-off is line 45, not 23-24; runbook
  `--allow-plain-key` is lines 182-185 (not 185-199). `pages.tsx:361` lacks its path in the raw text.
- **CRYPTO-2** line range `publish.rs:810-848` overruns `upload` (ends ~839). Minor.
- **CRYPTO-3** "only RPM-shipped `systemd-cryptenroll` binary is present" is imprecise: base also ships
  `libcryptsetup-token-systemd-tpm2.so`, `systemd-tpm2-setup*`, dracut `91tpm2-tss`, and man pages. No enrollment
  code exists, so the impact stands.
- **CRYPTO-10** says the 12-char passphrase is the weakest link for a "USB/paper copy"; paper has the clear seed.
- **Verified-correct wording** says "size+SHA-256 checks on every download" in the recupdate section. That is true
  for recupdate manifest archives/parts, but not for the installer's local ISO payload (EROFS/kernel/initramfs),
  which EMBER-INSTALL-4 reports as unhashed. Qualify the scope to avoid contradicting area 04.
- **Verified-correct wording** "secrets only in 0600 files under `/run/recpart`" omits the pre-chmod window,
  `/run/install/passphrase`, and `/run/recab/passphrase-<pid>`; qualify as final-state only.
- Consolidated §1/§2 list duplicate root causes without resolving conflicting severities; the table above lists
  the conflicting pairs. The raw totals (221 findings) count these duplicates separately.

## Missed findings in this area (not in consolidated audit)

1. **GH publish token is exposed to same-user processes during publish (Low–Medium).**
   `xtask/src/tasks/release/remote.rs:16-23,94-103` stores the decrypted token in a non-zeroizing
   `OnceLock<String>` and passes it as `GH_TOKEN` in the environment of every `timeout`/`gh`/`git` child.
   xtask does not set `PR_SET_DUMPABLE(0)` and children are ordinary dumpable processes; any process running as
   the owner (the same agent-session user D11 is meant to isolate) can read `/proc/<pid>/environ` while publish
   runs. Scope is `LevitateOS/releases` and `LevitateOS/sources` write. This undermines the fine-grained-token
   isolation promised in `docs/release-keys.md:120-140`, and matters even after the release key is encrypted.
   Suggested fix: do not pass the token in child environments; feed it per-command through a locked-down fd/
   credential helper, set non-dumpable and zeroize in xtask, and prefer a short-lived GitHub App token.
2. **`recab passphrase` secret temp writes under `/run/recab` (extension of CRYPTO-7, Low).**
   `tools/recab/src/passphrase.rs:251-255` writes current/new passphrases to `/run/recab/passphrase-<pid>` via
   `luks::write_key` (`luks.rs:136-145`), which creates `/run/recab` with default umask (0755) and uses
   `target_root::write_durable` (`503-519`): temporary sibling file 0644 while secret is written, then chmod 0600.
   On an installed multi-user server, local users can race-read the current/new passphrase. This is the
   installed-system instance the raw CRYPTO-7 should have cited.
3. **Recorded offline release-key backup predates encryption (High remediation detail).**
   `docs/release-readiness.md:16` records the owner backed up `~/.config/levitate/release.key` before
   2026-12-07, when only the plain file existed (design 02:11). Encrypting the working copy and shredding it
   does not remove that plaintext backup; the fix in CRYPTO-1 should explicitly destroy/recreate the offline
   copies as `.age` (or paper custody for a future root key).
4. **Stale release-key documentation beyond the plain-key limit (Low).**
   `distro/keys/release/README.md:23-24,45-47` still says "1.1 is built and signed that way", "Cut-off: not set"
   and "no EmberOS 1.0 published yet" (EmberOS 1.0 exists as release `emberos-1`); `SECURITY.md:36` and
   `docs/release-keys.md:27-29,236-237` promised the root key/encryption in the first release after 1.1 while
   1.2 shipped without them; `docs/release-keys.md:222-224` asserts the nonexistent expiry workflow.
5. **LUKS passphrase has no strength floor beyond 8 chars / opt-out (Low/Info, design-accepted).**
   `recpart/passphrase.rs:25-27,67-89` requires 8 bytes unless `--short-passphrase`; TUI `pages.tsx:332-342`
   checks length 8 only; `recab/passphrase.rs:63-68` likewise with `--short-passphrase`. Argon2id 1 GiB slows
   guessing, but a one-character passphrase is accepted on the CLI with the flag and there is no strength
   estimator. Design 13 accepts the override; at minimum the docs should warn against short disk passphrases.
6. **No permission/owner check on the plain key file when the signer opens it (Low).**
   `tools/release-key/src/main.rs:344-372` reads any 44-char plain seed with only a warning; `xtask` checks the
   signer's ownership/mode but `signer.rs:224-239` never checks the key file mode/owner. Creation uses mode
   0600, but a copied/restored plain file with loose mode would be silently used. Add an ownership/mode check
   and refuse plain files wider than 0600.

## Verified-correct highlights

- Independently verified `release.json` (sha256 `4fb7720c…`) and `stable.json` (`4bd611e1…`) with the installed
  signer against `distro/keys/release/2026-11.pub`; each `.sig` is 89 bytes, one line. ISO sha256 is
  `ef87067b…` matching `release.json`; `sha512sum -c emberos-x86_64.sha512` OK (`a6232057…`). Base tar contains
  only `/usr/share/levitate/release-keys/2026-11.pub`; published channel carries one `2026-11` release key.
- Reviewed `trust.rs`/`release.rs`/`net.rs`: Ed25519 verifies exact manifest bytes; manifest keys are ignored as
  trust roots; schema/OS/serial checks and HTTPS archive rule (local-http exception) are present; recupdate
  archives/parts are size+SHA-256 checked. Revocation verification is root-only, schema/kind checked, union of
  floor/remembered/online, and ignores root entries.
- Released artifact checks: PE certificate table size 0 for `BOOTX64.EFI` and all three UKIs; `boot.tar.zst`
  contains only `vmlinuz` and `initramfs.img`; automated boot entry is plain `linux /<dir>/vmlinuz` +
  `initrd /<dir>/initramfs.img` on ESP; `kernel` has `CONFIG_LOCK_DOWN_KERNEL_FORCE_NONE=y` and no
  `MODULE_SIG_FORCE`; decompressed `kvm-intel.ko.zst` has `~Module signature appended~`; init template soft-fail
  lines match.
- Artifact PAM/SSH: `system-auth` has `pam_pwquality.so … local_users_only` without `enforce_for_root`,
  `pam_unix.so sha512`, `pam_faillock deny=5 unlock_time=900`; `pwquality.conf` defaults commented;
  `10-hardening.conf` has `PasswordAuthentication yes`, `PermitRootLogin prohibit-password`.
- LUKS/secret mechanics: slot 0/1 Argon2id 1 GiB/4 parallel/2 s, slot 2 PBKDF2-1000; recovery key 64 modhex
  chars; fresh random via `/dev/urandom`/`getrandom` fail closed; signer sets `PR_SET_DUMPABLE(0)`, reads
  passphrase from `/dev/tty` via rpassword, zeroizes seed, refuses overwrite, token refuses TTY stdout;
  `release-key` `getrandom` loops to 32 bytes.
- Key hygiene in builder/installer: `copy_release_keys` uses `git ls-files` only, validates 44-char `.pub`,
  verifies root-signed floor; `xtask base` checks RPM signatures with `rpmkeys`; SSH host keys are absent from
  base and generated at install/enable; `machine-id` is 0 bytes/0444 in base and generated on install; root and
  system accounts locked; no `ssh_host*`, `disk.key`, `authorized_keys`, `signing_key.pem` or private-key names
  in base/boot archive filename spot checks (only CA `.pem` roots).
- `recweb`/`recmcp` session randomness uses `/dev/urandom` with `read_exact` or `getrandom` exact-length check;
  the one clock/PID fallback in `reclogin-greeter/paint/mod.rs:114-132` is only for choosing a background image.
