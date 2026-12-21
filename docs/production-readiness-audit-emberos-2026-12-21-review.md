# EmberOS audit — adversarial review by 20 DeepSeek reviewers

Date: 2026-12-21.
Subject: `docs/production-readiness-audit-emberos-2026-12-21.md` (committed
at `71d8ea57`), its raw 20-agent reports archived in
`docs/emberos-audit-2026-12-21/raw/`, and
the EmberOS 1.2 serial 3 release built from `c0f734b9`.
Method: 20 concurrent `opencode-go/deepseek-v4.1-flash` reviewers, one per
audit area, read-only against the checkout, artifacts, gate reports and
published metadata. Raw review reports: `docs/emberos-audit-2026-12-21/deepseek-reviews/`.

## Verdict summary

Across the 221 raw findings, the DeepSeek reviewers classified:

- **161 confirmed**
- **27 overstated** (severity, scope or impact too strong)
- **5 wrong/refuted**
- **28 primary duplicates** (plus many secondary overlaps/duplicates)
- **0 unverifiable**

The core architecture findings held up: the release-trust root/key custody,
unsigned installed boot chain with preselected LUKS, absent MAC/sandboxing,
per-UID recmcp grant, mutable no-trial update, unsigned Recipe index and
port-only Ginux network, backup operability, missing server storage drivers,
audit mutability and gate/documentation overclaims are all real. The review
found no Critical/High finding that collapsed entirely; it did refute several
raw claims and sub-claims, corrected a number of mechanisms/citations, and
identified new issues the first swarm missed.

| Area | Confirmed | Overstated | Refuted | Duplicate (primary) | Notes |
|---|---:|---:|---:|---:|---|
| 01 Release trust | 8 | 2 | 0 | 0 | 4 exact cross-area duplicates (secondary, already counted in Confirmed) |
| 02 A/B updates | 9 | 0 | 1 | 2 | AB-2 refuted |
| 03 Mutable updates | 8 | 2 | 0 | 1 | UPD-10 duplicate of AB-7 |
| 04 Installer/recovery | 9 | 1 | 0 | 3 | INSTALL-1 mechanism wrong |
| 05 Boot/initramfs | 5 | 1 | 0 | 3 | BOOT-6 impact overstated |
| 06 Kernel hardening | 4 | 3 | 1 | 2 | KERN-9 refuted |
| 07 Auth/PAM/SSH | 4 | 2 | 2 | 2 | AUTH-2 and AUTH-10 refuted |
| 08 MAC/sandboxing | 9 | 0 | 0 | 0 | 5 duplicate clusters |
| 09 Audit subsystem | 9 | 1 | 0 | 0 | AUDIT-1 High→Medium |
| 10 Network/firewall | 4 | 2 | 0 | 2 | 5 duplicate root causes |
| 11 recweb/recmcp | 11 | 1 | 1 | 0 | MCP-2 refuted as stated |
| 12 Recipe supply chain | 8 | 0 | 0 | 2 | containment sub-claim overstated |
| 13 Backup/restore | 7 | 3 | 0 | 0 | BACKUP-1/6/7 severity high |
| 14 Release provenance | 10 | 2 | 0 | 2 | RELEASE-1 High→Medium |
| 15 Gate coverage | 6 | 3 | 0 | 3 | GATE-1/2 High→Medium |
| 16 Docs/claims | 9 | 1 | 0 | 2 | DOCS-5 partly overstated |
| 17 Rootfs contract | 7 | 1 | 0 | 1 | ROOTFS-4 overstated |
| 18 Crypto/keys/secrets | 10 | 1 | 0 | 0 | 10/11 overlap other areas |
| 19 Hardware/firmware | 14 | 1 | 0 | 3 | HW-10 overlaps BOOT-4 |
| 20 Red-team chains | 10 | 0 | 0 | 0 | all 10 are composites |

Duplicate counts are primary verdicts where reviewers counted them; many
additional secondary overlaps are recorded in the per-area review reports.

## Outright refutations

- **EMBER-AB-2 (reboot loop after make-default crash): refuted.** `boot.rs`
  strips the trial option from the booted trial root before changing the
  default; no crash window leaves the default carrying `rd.emergency=reboot`.
  A crash leaves stale trial state that the next `started` reconciles. The
  audit section and CHAIN-6 were corrected.
- **EMBER-KERN-9 (no kernel freshness gate): refuted.** `xtask/src/tasks/latest.rs`
  checks kernel pins against kernel.org and `fresh::require_current` makes
  build/gate fail on a stale or missing check. Removed from the Medium themes
  and added to verified-correct.
- **EMBER-AUTH-2 (faillock threshold mismatch / 3-try lockout): refuted.**
  `pam_faillock` 1.6.1's account phase is reset/audit-only and ignores
  `check_tally()`; all auth lines carry `deny=5 unlock_time=900`. The
  documented five-try/fifteen-minute behavior is effectively what runs.
- **EMBER-AUTH-10 (locked root defeats key SSH): refuted.** Shipped
  `UsePAM yes` makes OpenSSH skip the locked-account check; root pubkey SSH
  works under `prohibit-password`.
- **EMBER-MCP-2 (approval digests dropped): refuted as stated.** The helper's
  `approvals: Vec::new()` is intentional because Recipe rejects `--approve`
  with `--system`; a narrower one-root system-recipe TOCTOU remains, not a
  general digest drop.

## Major corrections and overstated claims

- **Release/key custody:** TRUST-5 severity overstated (latent override, no
  reachable path today); TRUST-8 silent-tamper impact refuted because Recipe
  re-hashes cached/pinned files before install; CRYPTO-9's claimed workflow
  monitor does not exist in `LevitateOS/releases`; CRYPTO-7's recpart race
  mechanism is wrong (the real temp-secret exposure is `recab passphrase`
  under `/run/recab` 0755); RELEASE-1 High→Medium and its tag timeline misread
  `created_at`; RELEASE-4 Medium→Low; RELEASE-6 wrongly said no
  `SOURCE_DATE_EPOCH` anywhere (only the ISO is non-deterministic);
  RELEASE-12 receipt is present as an array, not absent.
- **Boot/kernel:** BOOT-6 impact overstated (tampered root's init already runs
  as root; only pre-lock timing and repeat delay are distinct); BOOT-5 keymap
  failure is init fallback, not tailoring; KERN-1 impact wording corrected
  (`sig_enforce` is one-way once set; real gap is lockdown/`module.sig_enforce=0`);
  KERN-2 double-counts key custody/reproducibility; KERN-4/8 overstated;
  `machine.ts:60` citation corrected to `:29,79`.
- **Auth/PAM/SSH:** all installer-set passwords (root and users) bypass
  pwquality because Rocky 10.3 `chpasswd` is non-PAM; initial hashes are
  yescrypt, not sha512crypt (AUTH-1/AUTH-7/CRYPTO-5 corrected); AUTH-3 is
  password-auth SSH/console/sudo/recweb only, not pubkey SSH; AUTH-9 sudoers
  mode is 0440 in the artifact (staging tree 0640); base `gshadow` fields are
  empty rather than `!`.
- **Network/MAC:** NET-4 "marketed" GSSAPI/forwarding claim was invented and
  GSSAPI fails safe without a KDC; NET-3 stock-1.1 persistence mechanism is
  contradicted by recipe history (only admin-edited `public.xml` persists);
  MAC-1 `rg` path wrong and chronyd is not a full sandbox (`NoNewPrivileges=no`);
  "zero world-writable" ignores sticky `/tmp` and `/var/tmp`; `newgidmap` is
  `CAP_SETGID`; R13/R14 fixes are already in the pinned fork.
- **Backup/release/gate:** BACKUP-1 High→Medium (design/docs gap, not a clearly
  false claim); BACKUP-4 wrongly said restic password prompt omitted; BACKUP-6/7
  better rated Low; GATE-1/2 High→Medium; GATE-6 Medium→Low and duplicate of
  RELEASE-9; GATE-1 mis-cited the checklist for pwquality; GATE-3 rationale
  inaccurate; GATE-7 mislabels `recmcp-events` as desktop (it is base).
- **Docs/rootfs/installer/hardware:** DOCS-1's home-page claim was wrong (the
  home page says "tested in virtual machines so far"; unqualified spots are
  `DownloadPage.astro:103` and `variants.ts:73`); the recmcp "untested" text
  is on `07-post-installation.ts:16`, not the Updating page; DOCS-5 overstates
  three of four privacy sub-claims (only the revocation-fetch sentence is
  cleanly false); ROOTFS-4 overstated (`systemd-sysext.socket` is enabled;
  only the service is not auto-started); ROOTFS-2 dracut counts ~392 entries /
  ~1 MiB; INSTALL-1 MBR failure mechanism is wrong for normal MBR disks
  (failure is later in `firmware::encode` after ESP writes); INSTALL-2's
  ~200 MiB room-check claim wrong; INSTALL-5 says 34 Ember cells, not 33;
  HW-1 H700/H710/H720/H730 are `megaraid_sas`, not `aacraid`, and `LPFCDV`
  should be `SCSI_LPFC`; HW-5/6/7 udev modalias can autoload some IPMI/watchdog/
  EDAC drivers (no userspace/arming still true); AUDIT-1 High→Medium; AUDIT-3
  modprobe/`/etc/systemd/system` claims partly wrong; AUDIT-9 hidden-file
  claims wrong.

## Cross-area duplicates and severity conflicts

The appendix preserves raw IDs, but many describe the same root cause with
different severities:

- `TRUST-1` = `CRYPTO-1` = `CHAIN-1`; `TRUST-2` = `CRYPTO-8`; `TRUST-3` =
  `CRYPTO-9`; `TRUST-4` = `RELEASE-7`.
- `BOOT-4` = `CRYPTO-3` = `DOCS-7` = `CHAIN-5`; `BOOT-7` = `CRYPTO-2`;
  `BOOT-2` = `KERN-1` = `CRYPTO-6`.
- `MAC-2` = `WEB-4` (High vs Low); `MAC-4` = `MCP-1` = `CHAIN-3`;
  `MAC-6` = `RECIPE-7`; `MAC-8` = `RECIPE-9`; `MAC-7` overlaps `KERN-3/4/7`.
- `AUTH-6` = `NET-4` (Low vs Medium); `AUTH-9` = `ROOTFS-6`; `AUTH-3` =
  `WEB-1`/`CHAIN-4`; `NET-1` = `DOCS-9`; `NET-5` = `AUTH-8`.
- `AB-7` = `UPD-10` = `RELEASE-12`; `AB-11` = `INSTALL-12` = `DOCS-4`;
  `INSTALL-5` = `GATE-4`; `INSTALL-7` = `CRYPTO-4`.
- `RECIPE-1`'s claimed release-root containment is overstated: `release_refusal()`
  trusts `about.kind`/`needs` from the untrusted kept index and is not
  rechecked after the fresh index fetch.
- All 10 red-team chains are composites of prior-area findings; counting them
  as additional unique Critical/High findings double-counts the totals.

## Missed findings added by the reviewers

- **A/B/installer:** a half-written other root's safe-graphics entry can be
  booted and promoted by `started` (not just reported); `write_slot` hardcodes
  `trial=true` for copy/update even when no bootable A/B default exists;
  A/B `<target>/var` mountpoint is not checked by `recsetup plan`; `recab
  passphrase` refuses if `disk.key` is missing before testing the current
  secret; unsigned `release-set.json` payload hashes are unbound.
- **Boot/kernel/audit:** `recinit.keymap=` can disagree with the tailored
  keymap after a keymap change, making a non-US LUKS passphrase unenterable;
  `RANDOMIZE_KSTACK_OFFSET_DEFAULT=n`; fresh-install entries omit
  `audit_backlog_limit=8192`; `execveat` bypasses `root_exec`; live 64 MiB
  `/var/log` tmpfs conflicts with `space_left=75`/`admin_space_left=50`;
  `systemd-firstboot.service` is enabled and can prompt on first boot of a
  manual mutable install without `--machine-id`.
- **Auth/Recipe/recweb:** installer-set user passwords also bypass pwquality;
  missing `/etc/pam.d/chpasswd` is a latent relock failure; host-mode Recipe
  workers leave `socket()`/`io_uring` unfiltered; direct helper `recipes.put`
  bypasses `recipe validate`; `su` fallback shares the bare-PATH issue; mirror
  excludes `backup`/`web-console` inline SOURCES; builder `rpm-effects.rhai`
  has the same uid-0/duplicate-id defect.
- **Release/backup/hardware:** decrypted `GH_TOKEN` is exposed in `xtask`
  child environments/memory to same-user processes during publish; stale
  release-key docs/backup and no mode/owner check on plain key files;
  `SOURCES.txt` labels EmberOS's 140 Rocky SRPMs `[fedora-source-packages]`;
  publish's final superproject tag step is after channel push and not
  retry-safe; headless backup docs never remount after reboot/unplug, repeated
  restores into `~/Restored` without `--delete`, rclone fallback copies
  `~/Restored`/`~/.ssh` in plaintext; QLogic FastLinQ/Solarflare/Netronome/
  QLCNIC/NETXEN NIC drivers are unset; built-in `ice` probes before rootfs
  with no firmware in initramfs; console ordering (`console=... console=tty0`)
  hides initramfs errors/emergency shell on headless serial servers; PCI/ACPI
  hotplug and APEI memory-failure options unset.
- **Docs/gate:** release notes say every release asset is cryptographically
  signed but only `release.json`/`stable.json` have `.sig`; `no-mac` limit
  still repeats the false "Landlock confines Recipe" claim; post-installation
  docs imply disk encryption alone protects from keyboard access despite the
  unprotected ESP; Updating docs mislead on `check = off` persistence;
  Ember's interactive install-screen `driver = "ui"` path is absent from the
  gate; the shipped release ISO's installed system never runs installed-boot
  checks; cold-fetch report fingerprints lack serial/ISO digest binding; two
  of three Ember installed-boot cells skip the server block today.

## What held up

- Signatures/trust path and asset integrity: both `.sig` files verify, all 8
  asset digests/sizes match, shipped key is identical across serials 1–3,
  serial downgrade is refused, parts are hash-checked before merge.
- Fresh-install baseline in the artifact: `audit=1`, auditd, PAM faillock/
  pwquality, effective `sshd -T` values, signed modules, `kexec_load_disabled=1`,
  `lockdown=integrity`; fresh-install 9090 closed; no leaked host keys,
  authorized_keys, default passwords, private keys or test hooks.
- A/B and mutable updates from 1.0/1.1 passed; shared-ESP fallback, recmcp
  one-root, busybox reproducibility, encryption, machine state, held-back,
  bad-boot-files, unhealthy-other, ab-lock and interrupted `jq` install passed.
- Rootfs/LUKS/kernel basics: no non-sticky world-writable files, standard
  setuid set, sudoers/shadow/sshd modes, CA trust/crypto-policies/journald/zram/
  hwdb, microcode prefix, LUKS2 construction, SSH host-key seeding, audit
  kernel config, augenrules output, vmlinuz hash match, stack protector/fortify/
  RWX/randomization/slab/CPU mitigations.

## Changes applied to the audit report

The consolidated audit was corrected for the review's clear factual errors:
counts (92 Medium), `machine.ts:29,79`, AB-2 refutation, AUTH-2 refutation,
AUTH-1/AUTH-3/sshd wording, MCP-2/approvals narrowing, KERN-9 freshness check,
docs home-page/Updating-page/privacy attribution, rootfs sysext wording,
sticky-world-writable wording, scoped NOPASSWD wording, CHAIN-3/CHAIN-6
wording, and the mangled `EMBER-AUDIT-6` appendix title. The raw appendix
remains as reported, with a pointer to this review for refuted/corrected rows.
No product code was changed.
