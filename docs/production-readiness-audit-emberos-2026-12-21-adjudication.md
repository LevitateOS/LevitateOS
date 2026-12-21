# EmberOS 1.2 serial 3 — Grand adjudication

Date: 2026-12-21. Adjudicator: single mega-context pass over the consolidated audit, the 20 raw
audit reports, the 20 DeepSeek review reports, the supplied context files and the repository at
`/home/vince/Projects/lev-wt/final` (HEAD `c1d808bf`; release source `c0f734b9508b`). Read-only: no
build, gate, VM, install or artifact mutation was run, and no private key content was read (key
files are cited by name and stat only).

Confidence words used throughout: **confirmed-by-code**, **confirmed-by-artifact**,
**needs-runtime**, **needs-hardware**, **speculative**. Claims that could only be checked against
live GitHub objects by the reviewers are marked *reviewer-live* and were not re-checkable offline.

---

## 1. Verdict

**Is the EmberOS 1.2 production claim supported?** As written, *no* — not unqualified. As a
*limited* production release inside its published limits, it is defensible: the VM gate is real
and broad, the artifacts are internally consistent, and many security basics are genuinely
shipped and tested. What the evidence does not support is the unqualified "first production
release" label combined with an *unstated* trust-root, boot-chain, confinement, backup and
hardware story.

The strongest case **for**:
- A 34-cell release gate (33 pass + 1 cached `channel-trust`) on the release commit, plus 2
  published cold-fetch cells, covering A/B and mutable installs, encryption, updates from 1.0 and
  1.1 in both modes, A/B rollback/held-back/bad-boot-files/unhealthy-other/lock, shared-ESP
  fallback, release media, channel trust (17 cases) and a recmcp one-root cell
  (`context/gate-release.json`, `context/gate-published.json`).
- Artifact integrity verified: base tar hash equals the signed manifest
  (`a2bc9522…49b0`), `release.json`/`stable.json` verify against the shipped key, all assets match,
  serial downgrade is refused, and the shipped bases carry no host keys, authorized keys, default
  passwords or private keys.
- Fresh installs really carry `audit=1`, `lockdown=integrity`, PAM faillock/pwquality, the sshd
  hardening drop-in, signed modules, kexec disabled, 9090 closed, sshd off. Many limits are
  honestly disclosed (`vm-only`, `hardware-unverified`, `no-revocation`, `no-mac`,
  `secure-boot-off`, `uefi-only`).

The strongest case **against**:
- **Trust root (T-01).** One plain-file release key, no root key, no revocation floor, and a
  bootstrap deadlock: the future "rescue" release must be signed by the very key it exists to
  distrust. `check` reports `revocations: "checked"` while revocation is inert
  (`tools/recupdate/src/trust.rs:214-220,376-381`; `src/check.rs:183-184`).
- **Installed boot chain and LUKS (B-01).** Installed entries are loose, unsigned kernel and
  initramfs files, while encryption is preselected and the passphrase is typed into that
  ESP-resident initramfs (`tools/recab/src/entry.rs:189-228`;
  `tools/tui/apps/install/disk-plan/src/machine.ts:29,79`). `boot-files-unencrypted` is not listed
  for EmberOS (`context/limits.json:387-397`).
- **Confinement (M-01/M-02).** No MAC policy, sshd/auditd/own units with little or no systemd
  sandboxing, and recweb is deliberately unsandboxed on a wildcard socket while brokering
  passwords (`tools/recweb/data/recweb.service`, `recweb.socket`).
- **Agent-with-root model (M-04).** The per-UID NOPASSWD root helper is callable by any process
  running as the agent user; the chat question decides nothing
  (`tools/recmcp/src/helper.rs:15-20,492-503`).
- **Operability.** Backup is raw restic with docs that fail on a default A/B install; audit is
  mutable by root and local-only; server storage/NIC/BMC/watchdog/EDAC support is incomplete;
  mutable updates have no trial boot, no power-loss test and no disk preflight.
- **Evidence gaps.** Conditional, grep-only security checks; no installed-system SSH login; no
  recweb end-to-end run on Ember; the release ISO's installed system never runs the
  installed-boot script; hardware records missing and a hollow record would pass.

**Single most important thing to fix before the next release:** establish the release trust root
and make it honest — create the offline root key, encrypt the release key, ship `*.root.pub` plus
an empty root-signed revocation floor in the next base, make `check` say `no-root-key` instead of
`checked`, and publish the plain-key fact as a limit. Reason: a release-key compromise is
fleet-wide and *irreversible* on every shipped system, and every other fix is delivered through
that key. (If the question is "biggest confidentiality risk", it is B-01, the unsigned ESP around
a preselected LUKS install.)

**Severity arithmetic.** The raw corpus counts 221 findings (1 Critical, 27 High, 92 Medium, 91
Low, 10 Info). The 28 Critical/High raw IDs collapse into **10 canonical High** root causes after
deduplication and adjudication: 20 raw IDs appear in those High rows (including the composite
CHAIN-1..6 and CHAIN-2 split across P-01/P-02), and 8 are adjudicated down to Medium (MAC-1,
AUDIT-1, BACKUP-1, BACKUP-2, RELEASE-1, GATE-1, GATE-2, DOCS-1) with reasons. None survives as
Critical: a plain key at rest is a custody risk, not a demonstrated compromise. The 92 raw
Mediums are presented below as canonical material rows; exact cross-area duplicates and claims
whose stated impact did not survive verification are folded in or downgraded. The 10 red-team
chains are composites, not independent findings.

---

## 2. Canonical finding ledger

Method: every raw ID was clustered by root cause across areas. The ledger accounts for **all 28
raw Critical/High IDs**: the High table holds those that stay High, and the rest appear in the
Medium tables with their adjudicated severity and the reason. The Medium tables give every
material root cause; when a raw Medium merged into a High row it is named there. Low/Info findings
are grouped by theme with counts and IDs at the end. A raw ID may legitimately describe one root
cause seen from two areas; it is listed once as primary and cross-referenced.

### 2.1 Canonical High findings (all raw Critical/High covered)

| Canon | Title | Merged raw IDs | Area(s) | Sev (adjudicated) | Status | Concise evidence | Audit/raw/review disagree? |
|---|---|---|---|---|---|---|---|
| T-01 | Release root and key custody: single plain release key, no root key/revocation, bootstrap deadlock | RELEASE-TRUST-1, CRYPTO-1, DOCS-2, RELEASE-13, CHAIN-1 | 01,16,18,20 | High | confirmed | `git ls-files distro/keys/release/` = `2026-11.pub`+README; base tar carries only `usr/share/levitate/release-keys/2026-11.pub`; release.json `keys` has one release key; `SECURITY.md:31`; `--allow-plain-key` in the runbook; `channels/revoked.json` 404 (reviewer-live) | Yes: raw Critical (CRYPTO-1) vs High (TRUST-1/DOCS-2); review keeps Critical; I adjudicate High |
| B-01 | Installed boot chain unauthenticated around preselected LUKS (fake prompt can capture passphrase) | BOOT-4, CRYPTO-3, DOCS-7, HW-10, CHAIN-5 | 05,16,18,19,20 | High | confirmed | `entry.rs:189-228` writes plain `linux`/`initrd`; PE cert table `0/0` in ISO binaries (reviewer artifact); `machine.ts:29,79` `encrypt:true`; init prompts from the ESP initramfs; `boot-files-unencrypted` os list excludes emberos; Secure Boot signing env-gated and unused | Yes: HW-10 Medium overlaps; DOCS-7 is the disclosure half; one root cause, several severities |
| B-07 | Kernel module-signing private key is a per-build 100-year key retained in the build tree | BOOT-7, CRYPTO-2, KERN-2 (key part) | 05,06,18 | High | confirmed-by-artifact (stat only) | `.artifacts/kernel/ember/6.18.70-ember/build/certs/signing_key.pem` exists `-rw------- 5122`; cert `CN=Build time autogenerated kernel key`, 2026→2126; `xtask/.../kernels/publish.rs` upload has no deletion/refusal (design 19 D7 unimplemented); all 589 modules signed | Yes: BOOT-7/KERN-2 Medium vs CRYPTO-2 High; I keep High but note it is dominated by T-01 |
| M-02 | recweb is an unsandboxed wildcard credential broker, firewall the only barrier | MAC-2, WEB-4, NET-2, WEB-5, WEB-6, CHAIN-4 | 08,10,11,20 | High | confirmed | `recweb.service:18-26` explicitly rejects NNP/Protect*/Private*/Restrict*/SystemCallFilter; `recweb.socket:6` `ListenStream=9090`; socket enabled at boot; `web-console` `deps=[]`; sign-in via `su`, admin via `sudo -k -S`; self-signed 2-year TLS cert, no HSTS; bare-name `sudo` | Yes: WEB-4 Low vs MAC-2 High; review keeps High for the combined issue |
| M-04 | Agent root grant is per-UID, not per-agent; the human question is not enforceable | MAC-4, MCP-1, MCP-5, CHAIN-3 | 08,11,20 | High (design risk) | confirmed | sudoers `{name} ALL=(root) NOPASSWD: NOSETENV: recmcp root-helper` (`grant.rs:640-669`); helper ignores `by`/`confirmed_by` (`helper.rs:15-20,492-503`); 8 h default, 10 y max, `--until-removed`; TABLE allows `recipes.put`, `recipe.install place=everyone`, `recab.boot-other`, restart | Partly: grant ceremony (`grant.rs:894-900`), README and full-systems.md disclose the per-UID scope; MCP-1's "person-facing texts say it is a limit" is overstated |
| U-01 | Mutable update makes the new kernel the permanent default with no trial boot or boot-success check | UPD-1 | 03 | High | confirmed-by-code | `recupdate/src/boot.rs:461-484` writes entry and `LoaderEntryDefault` before first boot; no boot-counter logic; `apply.rs:341-352` decides up-to-date by serial alone; `apply.rs:421-444` reports done before reboot | No material disagreement |
| U-02 | Power loss during a real mutable apply is untested; recovery assumes the half-updated system boots and someone notices | UPD-2, GATE-5 (part), AB-1 (part), CHAIN-6 | 02,03,15,20 | High | confirmed-by-code; recovery needs-runtime | Gate cuts power only during `recipe --system install jq` (`interrupted_change.rs`); `update-bridge` is not a gate cell; after-update check is read-only; no login-banner surface on headless Ember | Yes: raw claimed a desktop notification reports it; review 03 showed `notify.rs` never reports `interrupted` |
| P-01 | Recipe index is unsigned and fetched from a mutable `master` branch | RECIPE-1, CHAIN-2 (part) | 12,20 | High | confirmed-by-code | `sources.rs:459-473` parses index with no signature; `:711-723` refresh only compares source name; `runtime.rs:19` `LevitateOS/recipes@master`; `docs/recipe-sources.md:309-310,359-362` admits it; `source add` writes before showing keeper | Yes: review 12 says the release-root containment claim is overstated (RECIPE-11) |
| P-02 | Ginux-run programs get port-only outbound network with no byte cap | RECIPE-2, CHAIN-2 (part) | 12,20 | High | confirmed-by-code | `helpers/acquire/net.rs:6-9` "any address on a granted port"; `inputs/config.rs:18-21` per-address endpoints/caps not rendered; `docs/recipe-ginux-boundary.md:66-69` still says "cannot reach an undeclared host" | No material disagreement |
| Q-01 | Whole server storage-controller classes and SAN boot absent from the kernel | HW-1 | 19 | High | confirmed-by-artifact | Built `.config`: SCSI_HPSA, SCSI_AACRAID, SCSI_ARCMSR, SCSI_PM8001, SCSI_MVUMI, SCSI_STEX, SCSI_FC_ATTRS, ISCSI_TCP, NVME_TCP, NVME_FC, DM_MULTIPATH, TARGET_CORE, INFINIBAND all unset; shipped SCSI drivers only megaraid_sas/mpt3sas/smartpqi/virtio; `machines.toml` requires only NVMe/SATA | Yes: review 19 corrects the PERC model claim (H700-H730 are megaraid_sas) and symbol names; finding stands |

### 2.2 Canonical Medium findings (material root causes)

Severity here is adjudicated, not copied. "Disagree" names the raw/review conflict, if any.

#### Trust, release and provenance

| Canon | Title | Merged raw IDs | Sev | Status | Evidence | Disagree |
|---|---|---|---|---|---|---|
| T-02 | `revocations:"checked"` reported when no root key exists | RELEASE-TRUST-2, CRYPTO-8 | Medium (Low defensible) | confirmed-by-code | `trust.rs:214-220,376-381`; `check.rs:183-184`; human warning only for `unchecked` (`check.rs:304-309`); `channel-trust.rs:738-753` asserts the current behaviour | TRUST-2 Medium vs CRYPTO-8 Low; one root cause |
| T-03 | Channel expiry and replay are warn-only; 45-day refresh is manual | RELEASE-TRUST-3, CRYPTO-9 | Medium | confirmed; monitor subclaim refuted | `stable.json` expires 2027-02-04; `trust.rs:521,573-663`; `fetch.rs:75-82`; `apply.rs:127-137`; `docs/release-keys.md:222-224` claims a deployed weekly workflow, but `LevitateOS/releases` main has none (reviewer-live; the local template exists) | Yes: CRYPTO-9 claimed the workflow alerts; review 18 refuted |
| T-04 | Releases-repo tag names the previous serial; superproject tag unsigned | RELEASE-TRUST-4, RELEASE-7 | Low | confirmed-by-artifact | `git cat-file -p emberos-3` is an annotated unsigned tag on `c0f734b9`; releases tag `36695011` is serial-2 (reviewer-live); `mirror.rs` uses `git tag -a` | TRUST-4 Medium vs RELEASE-7 Low |
| T-11 | `release publish` creates a non-draft release before assets and channel | RELEASE-1 | Medium | confirmed-by-code | `remote.rs:255-266` `gh release create` with no `--draft`; assets then channel; `published_at 12:16:42Z`, first asset 12:16:45Z, channel 12:21:51Z (reviewer-live) | Review 14: High→Medium; I agree |
| T-12 | Gate→publish binds only the ISO SHA-256 | RELEASE-2 | Medium | confirmed-by-code/artifact | `gate.rs:2725-2745,2778-2792` match by ISO only; gate report `release.json de343a44…` vs published `4fb7720c…`; publish re-hashes and signs folder bytes | No material disagreement |
| T-13 | Weekly `sources-check` omits EmberOS; its only run failed | RELEASE-3 | Medium | confirmed-by-code (workflow); reviewer-live (run) | `docs/sources-repo/.github/workflows/sources-check.yml:42` loops `levitateos acornos`; review 14 found the failure is old-format 1.0 lists, not checkout | Yes: raw said it failed in checkout; review corrected |
| T-15 | Licence completeness asserted unconditionally for RPM systems | RELEASE-5 | Medium | confirmed-by-code | `distro/builder/src/licence_files.rs:108` returns `complete:true` with no per-package check; website and `LICENSES.txt` overclaim; 45 of 169 lock names lack a licence dir (review 14) | No material disagreement |
| T-16 | No byte-reproducibility of ISO/kernel; busybox "reproducible" used the local store | RELEASE-6, KERN-2 (repro part) | Medium→Low (owner accepted ISO non-determinism in `release-readiness.md:44`) | confirmed | `reciso/src/iso.rs` has no date/UUID normalisation; `scenarios/mod.rs:1741-1745` documents different ISO bytes; busybox cell detail says "from the store, not yet published" | Yes: raw said no SOURCE_DATE_EPOCH anywhere; review 14 showed it exists in places |
| T-18 | Gate report is unsigned/local; a cached cell counts as pass; published-level gate is not a precondition | RELEASE-9, GATE-6, GATE-12 | Low | confirmed-by-code/artifact | `gate.rs:149` PASSED includes cached; `report_passed` re-checks cells/products/ISO/commit but not run manifests (`:2911-3034`); the cached channel-trust run finished 07:26Z, gate started 09:25Z; two steps skipped by design | Review 15: GATE-6 Medium→Low; I agree |
| T-21 | Signed manifests advertise an unimplemented delta manifest | RELEASE-12, AB-7, UPD-10 | Low | confirmed-by-artifact | release.json `base_manifest` empty; receipt `packages.base.files` is a list of 21,621 rows but `write_base_manifest` expects an object (`update_release.rs:660-680`); no xtask reader/uploader | Yes: raw said receipt missing; review 14 corrected |
| T-23 | Documented key cut-off would break `trust-path` (new) | missed by raw 01, found by review 01 | Low | confirmed-by-code | `docs/release-keys.md:245` says delete `2026-11.pub` at cut-off; `xtask/src/tasks/trust_path.rs:102-114` fetches serial 1 and verifies against current `production_keys()` (`testing/install-tests/src/release_cache.rs:166-208`), so verification fails before `--break-trust-of` applies | New finding |

#### Boot, encryption and modules

| Canon | Title | Merged raw IDs | Sev | Status | Evidence | Disagree |
|---|---|---|---|---|---|---|
| B-02 | Module-signature/lockdown enforcement fail-open; no compile-time policy; lockdown absent on updated systems | BOOT-1, BOOT-2, KERN-1, CRYPTO-6 | Medium | confirmed; impact corrected | Built config `# CONFIG_MODULE_SIG_FORCE is not set`, `LOCK_DOWN_KERNEL_FORCE_NONE=y`; `init_installed.template:261-279` warns only; `module.sig_enforce=0` skips sig+kexec; `lockdown=integrity` only from fresh recsetup (`plan.rs:930-942`) | Yes: review 06 notes sig_enforce is one-way once set and normal non-recsetup entries still get it; design 19 rejected MODULE_SIG_FORCE/forced lockdown as owner decisions |
| B-03 | Unauthenticated root emergency shell on default-entry failure | BOOT-3 | Medium | confirmed-by-code | `init_installed.template:175-188` `exec busybox sh` when not `FAIL_REBOOT`; LUKS failure after 6 tries reaches it; default entries deliberately never carry `rd.emergency=reboot` (`entry.rs:40-46`) | Review 19 shows console ordering complicates the serial exposure (B-04) |
| B-04 | Console ordering hides initramfs errors/emergency shell on headless serial/BMC | HW-14 (part), new | Medium | confirmed-by-code | `release.rs:60-76` emits `console=ttyS0 console=tty0` and says tty0 is `/dev/console`; `init_installed.template:69,193` binds init/shell to /dev/console; only `open_luks` prompts on all active consoles | Yes: raw HW-14 said helper-path ttyS0 installs are "fine"; review 19 refuted for diagnostics/shell |
| B-05 | Tailored initramfs installed without re-inspection; keymap token can disagree with kept keymaps | BOOT-5, missed-05-A | Medium | confirmed (vendor strip); keymap subclaim refuted | `microcode.rs:354-372,423-434`; `recab/boot.rs:481-505` and `recupdate/boot.rs:407-430` rename on `Ok(true)` with no `inspect_installed`; late loading off; `recupdate/boot.rs:436` copies `recinit.keymap=<old>` while tailoring keeps the *current* keymap | Yes: review 05 corrects raw subclaim (b); adds the token mismatch |
| B-06 | `repair-modes` runs the root's own Recipe rw before the A/B lock | BOOT-6 | Low/Medium | confirmed-by-code; impact overstated | `init_installed.template:350-407` chroot of root's recipe; `blockdev --setro` only later `:411-413`; no receipt hash check; 30+5 s repeat if mark never written | Yes: review 05 notes a tampered root's init runs as root anyway; the delta is pre-lock timing, device access and repeat delay |
| B-10 | LUKS slot-2 disk key can never be rotated | CRYPTO-4, INSTALL-7 | Medium | confirmed-by-code | slot 2 PBKDF2-1000 added at install; `recab passphrase` rewrites only slots 0/1 (`passphrase.rs:54,120-168`); key stored 0600 in both roots; opens /var and the other root | Yes: INSTALL-7 Low vs CRYPTO-4 Medium |
| B-11 | No LUKS header backup; damaged header is total loss | INSTALL-8 | Low | confirmed-by-code | no `luksHeaderBackup` anywhere; `luks.rs:112-116` advises `luksFormat` on a damaged header | No material disagreement |

#### A/B, installer and mutable updates

| Canon | Title | Merged raw IDs | Sev | Status | Evidence | Disagree |
|---|---|---|---|---|---|---|
| A-01 | No power-loss tests for recab copy/update/make-default; FAT windows; half-written safe entry promotable | AB-1, GATE-5 (part), CHAIN-6 (part) | Medium | confirmed-by-code; torn outcomes needs-runtime | Only mutable `jq` cut is tested; ESP temp+rename on FAT explicitly non-atomic (`target-root/src/lib.rs:498-540`); entry removal normal→shipped→safe with one sync (`boot.rs:227-244`); `started` can reconcile/promote (review 02 missed finding) | AB-2 refuted (see §3) |
| A-02 | Other-root health checks validate existence only, not entries/kernel/initrd/options | AB-3 | Medium | confirmed-by-code | `proven.rs:176-318`; `pick_other` `ab.rs:610-638`; `boot.rs:105-119,248-267`; the only bad-boot-files scenario corrupts the release string inside a valid initramfs | No material disagreement |
| A-03 | Plain-install update never inspects fetched/tailored initramfs for the immutable protocol | AB-4 | Medium | confirmed-by-code | Install path checks every install (`installation.rs:247-253`); update path checks only when encrypted (`update.rs:764-773`); `unpack_boot` checks SHA and names only | No material disagreement |
| A-07 | New boot-option defaults do not propagate on update; docs say add to "the entry" (up to six) | AB-11, INSTALL-12, DOCS-4, AUDIT-8 (part) | Medium | confirmed-by-code | Fresh defaults `plan.rs:922-942`; updates copy booted options (`recab/boot.rs:653-682`, `recupdate/boot.rs:432-437`); 3 entries × 2 slots; release note singular (`emberos-1.2.json:45`); Updating guide silent | Several severities (Low code, Medium docs) |
| A-09 | Template ESP size unvalidated; disk can be wiped before mkfs fails | INSTALL-2 | Medium | confirmed; impact corrected | `policy.rs:213-215` only positive; manual path enforces `max(efi_boot_files_mb, 260)`; `exec.rs:803-820` wipes before format; measured boot payload ~83.5 MiB per two slots (17,823,232 + 25,794,804 per slot), so a 200 MiB ESP passes recab; mkfs failure depends on sector size | Yes: review 04 corrects the ~200 MiB threshold and the unconditional mkfs claim |
| A-10 | `recsetup plan` passes boot requests that `recab init` refuses only at the last step | INSTALL-3, missed /var mountpoint | Medium | confirmed-by-code | disk-key optional at plan (`plan.rs:821-825`) but required (`installation.rs:194-199`); ESP room only in recab; `--take-fallback` saved-name collision after entries written (`loader.rs:305-313`); `<target>/var` mountpoint only checked by recab (`immutable.rs:26-45`) | Review 04 adds the /var and initramfs checks |
| A-11 | Installer payload (EROFS, kernel, initramfs) never hash-verified; signed manifest does not name them | INSTALL-4 | Medium | confirmed-by-code/artifact | `guards.rs:273-282` checks extension+magic only; no digest in `recstrap`; signed release.json has no filesystem.erofs/kernel/initrd entries; unsigned `release-set.json` has the hashes but nothing binds it | Review 04 adds the release-set detail |
| A-12 | ESP/firmware/loader-refresh scenarios exist but are not gate cells | INSTALL-5, GATE-4 | Medium | confirmed-by-artifact | `gate.toml:110-113`; scenarios exist; the release report has 34 Ember cells (33 pass + 1 cached) and none of them | Yes: raw said 33 cells; review corrects to 34 |
| A-19 | A foreign fallback byte-identical to a shipped loader is classified as ours | INSTALL-10 | Low | needs-runtime | `loader.rs:191-201` uses shipped sums regardless of owner; the shipped `df0d281c…` loader equals the `emberos 1.0` line and is a stock Rocky loader; the gated scenario plants a text marker | No material disagreement |
| U-03 | No disk-space preflight; fetched cache retained; segment store never pruned | UPD-3 | Medium | confirmed-by-code | no statvfs in recupdate; peak = 582,828,211 B archives + staging + journal on an 8 GiB-min root; journal space check runs after staging; ESP copy has no room check; cache cleanup only on next fetch | Yes: review 03 corrects "entire base tree" staging wording |
| U-04 | Running system replaced live with no restart-pending state; 1.0 setuid window missing from Ember limits | UPD-4 | Medium | confirmed-by-code | no restart/inhibitor record in recupdate; `check` compares serials; `sudo-gap` os list excludes emberos (`limits.json:420-430`); 1.0 Recipe loses setuid bits | Review 03 corrects one citation |
| U-05 | `fetch-parts` cold path cannot resume despite the README | UPD-5 | Medium (Low for Ember's 35.6 MB part) | confirmed-by-code | README:131-136 promises `.part` resume; cold path streams with no Range and deletes the stage on drop (`parts.rs:403-425,128-135,339`) | No material disagreement |
| U-06 | Encrypted mutable update untested; LUKS refusal found only after the base is replaced | UPD-6 | Medium | confirmed-by-code | LUKS check in the boot step after Recipe (`boot.rs:394-402`, `apply.rs:410-419`); `encrypted.rs` never runs apply; no scenario uses `--allow-initramfs-without-unlock` | Review 03 says "bricks" is a little strong |

#### Confinement, agent and web

| Canon | Title | Merged raw IDs | Sev | Status | Evidence | Disagree |
|---|---|---|---|---|---|---|
| M-01 | No MAC policy and little/no systemd sandboxing for sshd, auditd, own root units | MAC-1 | Medium (raw High) | confirmed | `etc/selinux/` holds only `semanage.conf`; sshd units have no sandbox directives (artifact); auditd has three; recguest/recupdate/recboot none. The `no-mac` text claims "systemd limits" | Raw High; I adjudicate Medium (defense in depth, disclosed no-mac) |
| M-03 | Passwordless wheel Recipe guard, shared host uid 65534, no per-user caps | MAC-3 | Medium | confirmed-by-code | `etc/sudoers.d/recipe-ginux` scoped NOPASSWD; `runtime-limits.md:167-230`; `--work-overcommit` forwarded; wheel already has password sudo | Review 08: R13/R14 already fixed in the pinned Ginux; only tests unrun |
| M-05 | A/B rollback does not undo shared `/etc`/`/var` writes | MAC-5, CHAIN-2 (part) | Medium | confirmed-by-code | `grant.rs:877-891`; `instructions.rs:37-41`; `system.rs:1102-1126,1540+` writes running accounts and shared /var; units in spare root wait for boot-other | Review 08 narrows unit immediacy |
| M-07 | LSM/MAC posture unpinned (SELinux comes only from defconfig) | MAC-7, KERN-7 | Medium (LSM pin) | confirmed-by-artifact | no SELINUX/LSM lines in `_shared/kconfig` or `ember/kconfig`; built config `SECURITY_SELINUX_DEVELOP=y`, `DEFAULT_SECURITY_SELINUX=y`; `CONFIG_LSM` lists uncompiled modules; no policy | Review 08 supplies the Ember `.config` evidence |
| M-11 | recweb has no installed-system gate exercise; recmcp limit/event suites are not run on Ember | WEB-2, GATE-7 | Medium | confirmed-by-code/artifact | no recweb cell in the 34; only config checks in `test-installed-boot.sh:95-97`; `recmcp-limits` desktop Levitate, `recmcp-events` Levitate base; Ember gets one mutable one-root cell | Review 15 corrects `recmcp-events` flavour |
| M-10 | System-recipe question is not digest-bound (narrow TOCTOU) | MCP-2 | Low | refuted as stated; residual confirmed | Helper uses `approvals: Vec::new()` (`helper.rs:504-511`), but Recipe refuses `--approve` with `--system` (`system_route.rs:2396-2397`); user installs with approvals never go through the helper | Review 11 refutes the "dropped digest" mechanism |
| K-01 | No shipped sysctl restricts io_uring, user namespaces, perf or kptr | KERN-3 | Medium | confirmed-by-artifact | `_shared/kconfig:81,634`; built config USER_NS/IO_URING on; base sysctls are stock; `installed-system.rhai` writes none | No material disagreement |

#### Recipe supply chain

| Canon | Title | Merged raw IDs | Sev | Status | Evidence | Disagree |
|---|---|---|---|---|---|---|
| P-03 | RPM/APK signatures never verified at install | RECIPE-3 | Medium | confirmed-by-code | `rpm_package.rs:1-5`; `target.rs:102,374-447`; only the SHA-256 pin authenticates | No material disagreement |
| P-04 | `recipe --system apply-release` does no signature verification | RECIPE-4 | Medium | confirmed-by-code | `cli.rs:425`; `release.rs:190-223` verifies against the folder's own manifest | No material disagreement |
| P-05 | Builder prebuilt downloads verify only against their own manifest; "signed = exact" unenforced | RECIPE-5 | Medium | confirmed-by-code; serial-3 exposure unknown | `prebuilt-fetch.rhai:31-37`; `prebuilt.rs:19-21,672-676`; only `--exact` sets exact identity | No material disagreement |
| P-06 | No approval/digest or NEEDS-expansion gate by default; `--approve` refused for `--system` | RECIPE-6 | Medium | confirmed-by-code | `approval.rs:26-42`; `system_route.rs:2396-2397`; NEEDS changes only reported by read-only `updates` | No material disagreement |
| P-07 | Sysusers can mint uid-0 aliases, duplicate ids and privileged memberships | RECIPE-8, AUTH-4 | Medium (latent) | confirmed-by-code/artifact | builder `rpm-effects.rhai:455-516` `free.call(users+groups)` and no explicit-id checks; Recipe `accounts.rs:155,226-260,292-310`; artifact `systemd-oom` 996/999 hides uid 996; current UIDs unique | Review 07/12 keep latent Medium/Low |
| P-09 | Release-root system-group refusal trusts unsigned index metadata / kept index | RECIPE-11 (missed by raw) | Medium | confirmed-by-code | `sources.rs:172-196` uses `about.kind`/`needs.outputs`; `commands.rs:2202-2228` uses kept index, then install fetches fresh index without re-check; `catalog.rs:506-560` validates only shape | New finding by review 12 |

#### Audit

| Canon | Title | Merged raw IDs | Sev | Status | Evidence | Disagree |
|---|---|---|---|---|---|---|
| D-01 | Audit rules mutable at runtime, `-f 1`, no `-e 2`, local-only logs | AUDIT-1 | Medium (raw High) | confirmed | `audit-rules.rhai:11-34` (no `-e 2`, `-f 1`); artifact `auditd.conf` stock (verified from RPM: ROTATE 8×5, SUSPEND); plugins.d empty; root can `auditctl -D` | Review 09: High→Medium; I agree |
| D-02 | `root_exec` blind to non-interactive privileged execution; `execveat` bypass | AUDIT-2, missed 09-1 | Medium | confirmed-by-code; setuid subclaim needs-runtime | `audit-rules.rhai:32-33` requires `auid>=1000` and `-S execve` only; systemd/timer/service children are `auid=unset` | Review 09 keeps the setuid qualification |
| D-03 | Baseline omits persistence/time/mount/tamper classes it claims | AUDIT-3 | Medium | confirmed; impact corrected | watches `audit-rules.rhai:18-33`; chrony.conf, nsswitch, login.defs, modprobe.d, sysctl, hosts unwatched; no time/mount/hostname/delete/perm keys | Yes: review 09 notes module loads *are* audited and `/etc/systemd/system` is watched |
| D-04 | Stock `auditd.conf`: 40 MB rotating local log, then SUSPEND | AUDIT-4 | Medium | confirmed-by-artifact | RPM payload values verified by extraction; builder never edits it; `--backlog_wait_time 60000` | No material disagreement |
| D-05 | Audit failure degrades silently (`Wants`, stale rules load) | AUDIT-5 | Medium | confirmed-by-code | auditd `Wants=audit-rules`, `RestartPreventExitStatus=2 4 6`; only auditd enabled; augenrules loads stale file if write fails | No material disagreement |

#### Auth and network

| Canon | Title | Merged raw IDs | Sev | Status | Evidence | Disagree |
|---|---|---|---|---|---|---|
| H-01 | Installer-set passwords have no quality/length enforcement; 5-char root password proven; initial hashes yescrypt, PAM changes sha512 | AUTH-1, CRYPTO-5, AUTH-7 | Medium | confirmed | TUI/recsetup accept any non-empty; artifact `chpasswd` links libpam but imports no `pam_*` symbols, so it does not call PAM; `login.defs ENCRYPT_METHOD YESCRYPT`; gate root password "ember"; `pam_unix.so sha512` governs later PAM changes; no pwhistory/expiry | Yes: raw AUTH-1 said non-root passwords get PAM quality; review 07 says all bypass. The non-PAM runtime path is confirmed; raw AUTH-7's "initial sha512crypt" is wrong |
| H-03 | Network-reachable lockout of the admin account (password-auth), not pubkey SSH | AUTH-3, WEB-1 | Medium | confirmed; pubkey subclaim refuted | shared faillock via system-auth for sshd password/login/sudo/su/recweb; `MaxAuthTries 4` per connection; sshd password auth on when enabled; root exempt; Web README claims no locking | Yes: review 07 refutes pubkey lockout (UsePAM yes, PAM account does not deny) |
| H-04 | Auth behaviour tested by grep, not behaviour | AUTH-5, AUDIT-6 (part), GATE-1 (part) | Medium | confirmed-by-code | `test-installed-boot.sh:58-63` greps; nine `sshd -T` values parsed; no installed SSH login, lockout, weak password or sudo behaviour | No material disagreement |
| N-01 | Firewall docs tell users to open recweb in `trusted`, which does nothing or opens everything | NET-1, DOCS-9 | Medium | confirmed-by-code | `07-post-installation.ts:29`; `05-emberos.ts:51`; shipped `trusted.xml` is `target="ACCEPT"`; default zone public; no interface/source assigned | Review 10: one finding, and the DOCS-9 fix to bind the interface is unsafe |
| N-02 | Post-update firewall state never asserted; stock-1.1 persistence mechanism corrected | NET-3, GATE-3 (part) | Low/Medium | confirmed gap; raw mechanism overstated | no firewall assertion in update cells; 1.1 recipe really opened 9090 (`git -C recipes show 7d74565^:firewall.rhai`), and apply-release replaces changed groups; admin-edited public.xml persists in the shared upper | Yes: review 10 corrects the stock-1.1 claim |

#### Hardware, rootfs, backup and gate

| Canon | Title | Merged raw IDs | Sev | Status | Evidence | Disagree |
|---|---|---|---|---|---|---|
| Q-02 | Hardware records missing, and the gate would accept a hollow record | HW-2 | Medium | confirmed-by-code | `gate.rs:3140-3165` validates only lines present; no template diff; bare `[n/a]` accepted; `RELOCK_SECTION` is generic "Boot and login" (line 94) | Review 19 adds provenance-unvalidated (machine header/collector) |
| Q-03 | Checklist/collector do not cover the server platform | HW-3 | Medium | confirmed-by-code | Ember section 15 lines; no controller identity criterion, BMC/SEL, watchdog, EDAC, serial, NUMA, Secure Boot efivar | Review 19 notes collector does record PCI vendor:device:driver |
| Q-04 | Installed initramfs has no md/LVM assembly, so root on RAID/LVM cannot boot | HW-4, BOOT-9 (LVM part) | Medium | confirmed-by-code/artifact | `modules.rs:44-92` says no LVM/xfs/btrfs; installed initramfs has exactly 9 keyboard `.ko` and only blkid/e2fsck/cryptsetup (my cpio parse); server set ships mdadm/lvm2; kernel has MD RAID and DM_RAID | No material disagreement |
| Q-05 | No BMC/IPMI userspace | HW-5 | Medium | confirmed-by-artifact | IPMI modules ship, but no ipmitool/freeipmi in locks/recipes/rootfs; modules-load.d empty; udev may autoload by modalias (review 19) | Yes: raw implied modules never load; review corrects |
| Q-06 | Watchdog never armed; lockup detectors do not panic | HW-6 | Medium | confirmed-by-artifact | `#RuntimeWatchdogSec=off`; no drop-in; PANIC_TIMEOUT=0; soft/hardlockup panic unset; platform watchdog modules exist | Review 19 notes udev may autoload them but nothing opens/pets |
| Q-07 | Intel EDAC absent; no RAS daemon; GHES memory failure not enabled | HW-7 | Medium | confirmed-by-artifact | `.config`: EDAC_SKX/I10NM/PND2 unset; `ACPI_APEI_MEMORY_FAILURE` unset; EDAC_GHES=y; only AMD EDAC modules; no rasdaemon | Review 19 narrows "no mc device" |
| Q-08 | Every gate cell uses one virtio device profile; hardware waiver is mechanical | HW-8, GATE-9 | Medium | confirmed-by-code/artifact | all 34 cells from one q35/virtio-blk/virtio-net/ttyS0 profile; `gate.rs:2697-2700,2883-2904`; checklist is the only spec for several VM-testable behaviours | No material disagreement |
| Q-09 | LUKS preselected on a headless server with no TPM/network unlock | HW-9 | Medium | confirmed-by-code | `machine.ts:29,79`; no cryptenroll/tang/clevis wiring in installer/initramfs; console prompt after every reboot | Overlaps B-01 disclosure |
| Q-19 | Server NIC families absent from the kernel (new) | missed by raw 19 | Medium | confirmed-by-artifact | `.config`: NFP, QLCNIC, NETXEN_NIC, QED, SFC all unset; no modules; qed firmware ships unusable | New finding by review 19 |
| Q-20 | Built-in Intel `ice` probes before rootfs with no DDP firmware in the initramfs (new) | missed by raw 19 | Medium | confirmed-by-artifact/code | `CONFIG_ICE=y`; installed initramfs has no `/usr/lib/firmware` (my cpio parse); rootfs has DDP files; no user-helper fallback; driver enters Safe Mode | New finding by review 19 |
| F-01 | No polkit daemon while polkit-mediated tools and policies ship | ROOTFS-1 | Low/Medium | confirmed-by-artifact | no polkit in either lock or artifact; policy XMLs present; firewall recipe assumes it; no auth agent on headless either | Review 17 notes the daemon alone is not enough |
| W-01 | Only raw restic ships: no wrapper, timer, status or reminder | BACKUP-1, DOCS-12 | Medium (raw High) | confirmed-by-code | `recipes/backup.rhai:8-11,72`; docs are manual commands; design 27 planned `recbackup`+timer+status | Review 13: High→Medium; I agree |
| W-02 | Documented headless mount fails on default A/B; no format/label; no unmount | BACKUP-2 | Medium | confirmed-by-code | `10-backup.ts:57-60` `mkdir -p /mnt/backup` on a read-only root; no `/mnt/backup` in the image; `:83` unplug with no sync/umount | Review 13 keeps High defensible; I adjudicate Medium (docs defect, data-corruption risk) |
| W-04 | Documented `restic check` is structural only; reinstall flow omits mount; no single-file restore | BACKUP-4 | Medium | confirmed-by-code | `10-backup.ts:104-105`; restic help needs `--read-data`; reinstall section reuses `/mnt/backup` without mounting | Review 13 strikes the "password omitted" subclaim |
| W-05 | No backup scenario; automated coverage proves almost none of the documented flow | BACKUP-5, GATE-8 (part) | Medium | confirmed-by-code | only nmcli-gated root `/var/tmp` roundtrip in `test-installed-boot.sh:89-110`; no backup cell; release note claims coverage | Duplicate with G-08 |
| G-01 | Installed-boot security checks are conditional and mostly grep-only; a pass cannot show which ran | GATE-1 | Medium (raw High) | confirmed-by-code | `test-installed-boot.sh:56,84,89` conditional wrappers; `lib/common.sh:54-64` passes with zero failures however many skipped; harness discards transcript; faillock/pwquality/audit-rules are greps | Review 15: High→Medium; I agree |
| G-02 | No end-to-end SSH login to an installed EmberOS | GATE-2 | Medium (raw High) | confirmed-by-code | only live-medium SSH in the gate; installed cells start/stop sshd locally on serial; no TCP auth, no persistence across copy/update | Review 15: High→Medium |
| G-03 | Updated systems' security/server posture never verified | GATE-3 | Medium | confirmed-by-code | update checks never run the installed-boot script or assert audit/lockdown/sshd/NM/firewalld/recweb/restic/default groups | Review 15 corrects the "groups survive" rationale |
| G-07 | recmcp coverage on Ember is one mutable cell | GATE-7 | Medium | confirmed-by-code | A/B prepare/start_root path and events untested on Ember; release note claims broader | Review 15 corrects the events flavour |
| G-10 | Update cells prove the mechanism with a throwaway key and skipped revocation | GATE-10 | Medium | confirmed-by-code | `release_channel.rs:205-212` sets `RECUPDATE_KEYS_DIR` and `RECUPDATE_SKIP_REVOCATION_CHECK=1`; from-set dynamic and unasserted | No material disagreement |
| G-13 | Ember's interactive install-screen path is not in the gate (new) | missed by raw 15 | Medium | confirmed-by-code | `gate.toml:44-46` Ember install cells use driver tools; only levitate/acorn get `driver="ui"`; release notes tell users to follow the install screen | New finding by review 15 |
| G-14 | The shipped release ISO's installed system never runs the installed-boot checks (new) | missed by raw 15 | Medium | confirmed-by-code | Ember installed-boot cells consume test-install-base/test-release? install runs; the release product is only used live by release-media, or post-publish by cold-fetch, which does not run the script | New finding by review 15 |
| S-01 | "First production release" label unqualified where repeated | DOCS-1 | Medium (raw High) | confirmed core | `emberos-1.2.json:10`, `SECURITY.md:5`, `support-policy.md:9`, `05-emberos.ts:10`, `DownloadPage.astro:103`, `variants.ts:73`; the Ember home page *is* qualified ("tested in virtual machines so far") | Yes: review 16 corrects the home-page claim; audit said home page unqualified |
| S-03 | Updating page and agent page still say EmberOS updates/recmcp are untested | DOCS-3 | Medium | confirmed-by-code | `docs/content/src/pages.ts:31-32`; `07-post-installation.ts:16`; contradicted by gate update runs and the `update-untested` limit's `fixed_in.emberos=1.2` | Review 16 confirms |
| S-04 | Channel-help URL sends EmberOS users to the LevitateOS channel page | DOCS-6 | Medium | confirmed-by-code | `trust.rs:30` constant; root page renders `ChannelPage distro="levitate"` and builds `channels/levitateos/stable.json`; Ember page exists at `/ember/security/channel/` | Review 16 drops the ":88 present tense" subclaim |

### 2.3 Low/Info findings grouped by theme

These are real but not individually material to a production decision. Grouping is the canonical
form. The raw corpus has exactly **101 Low/Info IDs** (91 Low + 10 Info); the themes below name
them, with cross-references where an ID is discussed in a table above.

1. **Release hygiene and copy:** RELEASE-TRUST-9 (self-referential ISO verify),
   RELEASE-TRUST-10 (parser looseness), RELEASE-8 (stale publication copy), RELEASE-9 (see T-18),
   RELEASE-10 (submodule existence only), RELEASE-11 (extra assets accepted), RELEASE-14 (minor
   inconsistencies), CRYPTO-10 (12-char future passphrase), CRYPTO-11 (cloned identity),
   DOCS-8 (tested list omits headline runs), DOCS-10 (group lists omit backup), DOCS-11 (Secure
   Boot troubleshooting path that does not exist), RELEASE-13 (plain-key warning ephemeral, in
   T-01).
2. **Boot/initramfs edge cases:** BOOT-8 (live init lacks uname check), BOOT-9
   (boot-menu editor only on fresh loader.conf; 30 s deadline), INSTALL-6 (scratch reuse),
   INSTALL-9 (mutable passphrase change), INSTALL-11 (`--expect` missing in docs),
   INSTALL-13 (fresh Ember console-only).
3. **A/B and update edge cases:** AB-5 (encrypted A/B update), AB-6 (corrupt
   `.previous`), AB-8 (snapshot not crash-faithful), AB-9 (ESP orphans), AB-10 (held-back docs),
   AB-12 (lock wait), UPD-7 (fetch concurrency), UPD-8 (boot-step swallowing), UPD-9 (offline
   resume, in T-06), UPD-11 (docs); plus review-found: safe-entry promotion, hardcoded trial,
   fetch cleanup deleting an in-flight apply, headless update notice, nonexistent Updater app in
   docs, previous-kernel fallback limits.
4. **Auth, NSS and sudo:** AUTH-2 (refuted; residual config hygiene),
   AUTH-6/NET-4 (ssh defaults), AUTH-8/NET-5 (mDNS module), AUTH-9/ROOTFS-6 (sudoers drift),
   AUTH-10 (refuted), plus review-found missing `pam.d/chpasswd` and empty base gshadow fields.
5. **Network and time:** NET-5 (mDNS), NET-6/ROOTFS-9 (chrony), NET-7 (inherited
   sysctls), NET-8 (docs/test drift), plus the clock/NTP→freshness/TLS composition.
6. **Kernel hardening:** KERN-4 (pin the security subset; see M-07), KERN-5/HW-12/HW-18 (desktop
   kernel inherited by the server), KERN-6 (debug surface), KERN-8 (no IKCONFIG), KERN-10 (System.map),
   KERN-9 (refuted), plus RANDOMIZE_KSTACK_OFFSET_DEFAULT off.
7. **Rootfs contract:** ROOTFS-2 (dracut), ROOTFS-3 (build residue), ROOTFS-4
   (presets; sysext socket correction), ROOTFS-5 (system-release), ROOTFS-7 (cross-distro
   residue), ROOTFS-8 (oom/smartd), ROOTFS-9 (chrony), plus systemd-firstboot enabled.
8. **Backup:** BACKUP-6 (home-only scope), BACKUP-7 (password ergonomics), BACKUP-8
   (SFTP/cloud claims), BACKUP-9 (pins), BACKUP-10 (ordering), plus remount, repeated restore and
   plaintext rclone issues.
9. **Hardware:** HW-11 (AER/IOV/team), HW-12 (suspend, grouped with the desktop kernel), HW-13
   (crash capture), HW-14 (serial, split with B-04), HW-15 (NR_CPUS), HW-16 (microcode), HW-17
   (server tools), HW-18 (desktop kernel), plus PCIe/memory hotplug.
10. **Gate/provenance:** GATE-11 (silent sub-check skips), GATE-12 (published-level
    gate after publish, in T-18), plus cold-fetch unbound to ISO digest and base cells skipping
    the server block.
11. **Chains (composites, 10):** CHAIN-1…10 are not independent findings. Their component root
    causes are in the tables above (CHAIN-7/8/9/10 = compositions of M-01, D-01/D-04, W-01/W-02,
    B-01/B-10/Q-04/Q-05).

---

## 3. Adjudication of the DeepSeek review

The review was strong on mechanism and weak on consistency. Its most valuable calls were
refutations backed by source reading: AB-2, AUTH-2, AUTH-10, KERN-9, MCP-2, TRUST-8,
CRYPTO-9's workflow, CRYPTO-7's mechanism, RELEASE-12's receipt. Its main failure is that the 20
reviews were not cross-applied: review 20 still marked CHAIN-6 confirmed while repeating the
AB-2 reboot-loop claim that review 02 had refuted, and several severity conflicts it itself
identified were left unresolved in the consolidated counts.

Required adjudications (review verdict → my verdict):

| Raw finding | Review verdict | My adjudication | Evidence |
|---|---|---|---|
| **AB-2** (make-default crash leaves default with `rd.emergency=reboot`) | Refuted | **Refuted; the review is right.** The inverted state cannot occur from the normal pre-state | `tools/recab/src/boot.rs:410-433`: `set_trial(booted,false)` runs first; the old default is already plain. A crash leaves stale trial state that `started`/`reconcile_trial` repairs. The audit §11 and CHAIN-6 repeat the error and must be corrected |
| **AUTH-2** (faillock threshold mismatch / 3-try lockout) | Refuted | **Refuted; the review is right.** Residual is config hygiene, not behaviour | Disassembly of Rocky `pam_faillock.so` `pam_sm_acct_mgmt`: `check_tally` return is ignored and `reset_tally` follows; only a pre-auth failure or a missing-user error propagates. All auth lines carry `deny=5 unlock_time=900` (`rpm-effects.rhai:137-142`); `faillock.conf` is commented. The man page says the account call is for reset and must be paired with preauth |
| **AUTH-10** (locked root defeats key SSH) | Refuted | **Refuted; the review is right.** needs-runtime for the exact binary, but the mechanism is sound | Shipped `50-redhat.conf` has `UsePAM yes`; OpenSSH `allowed_user`/`auth.c` checks `platform_locked_account()` only when PAM is not used; PAM account (`pam_unix`) checks expiry, not the `!` marker |
| **KERN-9** (no kernel freshness gate) | Refuted | **Refuted; the review is right** | `xtask/src/tasks/latest.rs:171` `kernel_problems` queries kernel.org; `fresh_problems` requires a <24 h stamp and no problems; `fresh::require_current` is called by `build.rs:17,20,39` and `gate.rs:1332` |
| **MCP-2** (approval digests dropped) | Refuted as stated | **Refuted as stated; narrow residual confirmed Low.** Not a general digest drop | `helper.rs:504-511` uses empty approvals, but `system_route.rs:2396-2397` refuses `--approve` with `--system`; user installs that carry approvals (`tools.rs:1726,1801`) do not use the helper |
| **TRUST-8** (`fetch-parts` `.done` skip) | Code confirmed, impact refuted | **Agreed:** Low/Info resilience-only. Recipe re-hashes cache bytes against the pin and falls back to network (`helpers/acquire/download.rs:236-290`) | The raw report itself said this was outside its audit |
| **CRYPTO-9** (freshness warn-only; workflow alerts) | Core confirmed; monitor claim refuted | **Agreed:** merge with TRUST-3; the deployed workflow does not exist (reviewer-live; `docs/release-keys.md:222-224` is stale, the local template exists) | `stable.json` expiry, `trust.rs:521,573-663` |
| **CRYPTO-7** (recpart secret race) | Mechanism overstated | **Agreed:** normal `/run/recpart` is chmod 0700 before writes; the residual is the ignored chmod error plus the `/run/recab` temp path (`passphrase.rs:251-255`, `luks.rs:136-145`, `target-root/src/lib.rs:503-519`). Low | Verified in source |
| **RELEASE-1** (non-draft) | Confirmed, High→Medium | **Agreed on the fact; Medium agreed** | `remote.rs:255-266`; no channel poisoning occurred |
| **RELEASE-4** (tested runs labelled desktop) | Confirmed, Medium→Low | **Agreed: Low** (metadata error) | `emberos-1.2.json:60-110`; hard-coded `Flavour::Desktop` in harness |
| **RELEASE-6** (reproducibility) | Core confirmed, evidence corrected | **Agreed:** ISO non-reproducibility confirmed; "no SOURCE_DATE_EPOCH anywhere" is false (`busybox-static.rhai:75`, `rpm-effects.rhai:371`, fixed-time EROFS) | Also owner accepted ISO non-determinism in `release-readiness.md:44` |
| **RELEASE-12** (delta manifest) | Confirmed, diagnosis corrected | **Agreed:** receipt exists; `packages.base.files` is a 21,621-row list while `write_base_manifest` expects an object; xtask has no consumer/uploader at all | Verified from the shipped receipt |
| **GATE-1** (conditional security checks) | Confirmed, High→Medium | **Agreed: Medium** (test-coverage gap) | `test-installed-boot.sh:56,84,89` |
| **GATE-2** (no installed SSH login) | Confirmed, High→Medium | **Agreed: Medium** | Gate cells and test script |
| **GATE-6** (`cached` counts as pass) | Confirmed, Medium→Low, duplicate RELEASE-9 | **Agreed: Low**, but the wording "shape only" is wrong: the matrix-at-commit cell set, products, ISO and commit relation are rechecked; only manifests/fingerprints/evidence are not | `gate.rs:2911-3034` |
| **DOCS-1** (production label) | Confirmed core; home page correction | **Agreed:** the home page is qualified; unqualified spots are `DownloadPage.astro:103` and `variants.ts:73`. I adjudicate Medium, not High | Verified in docs source |
| **DOCS-5** (privacy page) | Overstated, only revocation sentence cleanly false | **Agreed:** Low/Medium; the revocation sentence applies to all 1.2 systems, and the `check=off` "two opposite answers" reading was wrong | `trust.rs:376-381`; `PrivacyPage.astro` sections |
| **ROOTFS-4** (presets) | Overstated; sysext socket is enabled | **Agreed:** Low. `sockets.target.wants/systemd-sysext.socket` is present; the `.service` is not enabled. `systemd-firstboot.service` is also enabled | Tar listing |
| **INSTALL-1** (MBR ESP) | Overstated; mechanism wrong | **Agreed:** for a normal MBR disk blkid gives a synthetic PARTUUID, so the failure moves to `firmware::encode` after ESP writes; with unwritable efivars a fallback-only install can succeed. The plan/install inconsistency stands. Low/Medium | `recboot/src/esp.rs:93`; `recab/src/boot.rs:686-703`; `firmware.rs:80` |
| **INSTALL-2** (template ESP size) | Confirmed, impact corrected | **Agreed:** the ~200 MiB claim is wrong (two slots ≈ 83.5 MiB of boot files), and mkfs failure is sector-size dependent. The missing template minimum stands. Medium | Boot tar sizes 17,823,232 + 25,794,804 per slot |
| **INSTALL-5** (ESP scenarios not gated) | Duplicate GATE-4; count 34 | **Agreed:** one finding with GATE-4; 34 Ember cells (33 pass + 1 cached) | Gate report |
| **HW-1** (storage controllers) | Confirmed, PERC correction | **Agreed:** H700-H730 are `megaraid_sas` (built in), and the symbol is `SCSI_LPFC`. High stands for aacraid/hpsa-class and SAN boot | Built `.config` |
| **HW-5 / HW-6 / HW-7** (BMC, watchdog, EDAC) | Confirmed, autoload nuance | **Agreed:** udev modalias can autoload some drivers, but no userspace tool exists, no watchdog is armed and no Intel SKX/I10NM EDAC driver ships. Medium each | Built `.config`; modules.alias via review |
| **AUDIT-1** (tamper-evident audit) | High→Medium | **Agreed: Medium.** Facts confirmed; `-e 2` alone would not stop root deletion, remote forwarding is the real fix | `audit-rules.rhai`; stock auditd.conf |
| **AUDIT-3** (coverage) | Confirmed, impact correction | **Agreed:** module loads are audited by the syscall rule and `/etc/systemd/system` is watched; the gap is other unit paths and unwatched config classes | `audit-rules.rhai:18-33` |
| **AUDIT-9** (Rhai augenrules) | Confirmed, subclaims corrected | **Agreed:** the guard throws on drift; `ls` ignores dotfiles; `printf '%s\n'` preserves spaces. Low | `audit-rules.rhai:39-82`; `rpm-effects.rhai:287-296` |
| **NET-3** (9090 after update) | Overstated; missing test confirmed | **Agreed:** stock 1.1 does not necessarily stay open (the 1.1 recipe opened it, apply-release replaces it); admin-edited public.xml persists; the post-update assertion is genuinely missing. Low/Medium | `git -C recipes show 7d74565^:firewall.rhai` |
| **NET-4** (sshd defaults) | Overstated; duplicate AUTH-6 | **Agreed:** Low. GSSAPI fails safe with no KDC; forwarding defaults are stock; password auth is disclosed | `50-redhat.conf`; `10-hardening.conf` |
| **BOOT-5** (tailoring) | Confirmed core; keymap subclaim misattributed | **Agreed**, plus the new token/keymap mismatch finding (Low/Medium for encrypted non-US) | `microcode.rs`; `recupdate/boot.rs:407-436` |
| **BOOT-6** (repair-modes) | Overstated → Low/Medium | **Agreed: Low/Medium.** The booted root's init runs as root anyway; the distinct deltas are pre-lock timing, unrestricted devices and repeat delay | `init_installed.template:350-413` |
| **MAC-1** (no MAC/sandboxing) | Confirmed, citation correction | **Agreed on facts; I adjudicate Medium**, not High: `no-mac` is disclosed and most distros also run sshd unsandboxed; the undisclosed part is the "systemd limits" floor claim | Tar-extracted units |
| **BACKUP-1** (no backup system) | High→Medium | **Agreed: Medium.** Design 27 planned much more, but the release notes only promise docs |
| **BACKUP-4** (check structural) | Confirmed; password subclaim struck | **Agreed:** Medium; restic prompts automatically |
| **BACKUP-6 / BACKUP-7** | Medium→Low | **Agreed: Low.** Both are disclosed/deferred design limits (system settings) or ergonomics |

**Review errors and overcorrections I found:**
1. **Review 20 vs review 02 (material).** CHAIN-6 is marked confirmed while its AB-2 crash-window
   step is repeated; AB-2 was refuted. The chain stands without that step, but the report text is
   inconsistent.
2. **Review 20's CHAIN-4 row is not an error in the review itself.** Its verdict column explicitly
   corrects both "permanent admin lockout" (repeatable 10–15 min) and uniform `deny=5/900`; the
   stale claims are in the raw column it quotes. The lens review corrected this attribution.
3. **Raw WEB-1's faillock citation** says `system-auth:14` carries `deny=5 unlock_time=900`; line
   14 is the bare account line (verified from the shipped PAM stack and `rpm-effects.rhai:145`).
   Review 11 correctly corrected this; the error is in raw WEB-1, not review 11.
4. **Review 07's "no `pam_*` dynamic imports"** in `chpasswd` is imprecise: the binary links
   `libpam.so.0`/`libpam_misc.so.0`, but its dynamic symbol table contains no `pam_*` functions, so
   it does not call PAM. The conclusion (no PAM quality check at install; yescrypt initial hashes)
   is right and is confirmed by the artifact.
5. **Review 08's "zero world-writable repeated at consolidated line 448"** is stale: the
   consolidated verified-correct text says "only the standard sticky world-writable /tmp and
   /var/tmp", which is correct; the literal "zero" error is in the raw MAC report.
6. **Review 09's restored AUDIT-6 title** is right. The committed audit appendix row is already
   correct; the malformed heading is in the raw report `09-audit-subsystem.md:41` and in
   `docs/emberos-audit-2026-12-21/raw/09-audit-subsystem.md:41` and in
   `docs/emberos-audit-2026-12-21/all-findings.json` (the committed audit
   appendix row is correct).
7. **Raw CRYPTO-9 and the release-keys doc vs review 18 on the expiry workflow:** review 18 is
   right (not deployed); `docs/release-keys.md:222-224` still cites it.

I found no additional High or material Medium that the 20 reviews collectively missed. The
reviews' own misses were: console ordering (caught by review 19), ICE DDP (19), server NICs (19),
firstboot (17), headless update notice (03), `execveat` (09), and the key cut-off/trust-path bug
(01). What remains unexamined is mostly runtime/hardware behaviour, listed in §8.

---

## 4. Contradiction matrix

| # | Source A | Source B | Resolution | Suggested correction |
|---|---|---|---|---|
| 1 | Audit method: 92 Medium | Audit §Medium intro: "all 94 Medium findings" | Already applied in consolidated audit: both say 92 (1+27+92+91+10=221); no open contradiction | None — resolved |
| 2 | Audit §11/CHAIN-6: make-default crash leaves default with `rd.emergency=reboot` | `recab/src/boot.rs:410-433`; review 02 | Already applied in consolidated audit §11/CHAIN-6; AB-2 remains refuted | None — resolved |
| 3 | Release notes/docs: "five tries and fifteen minutes" | `pam_faillock.so` account-phase disassembly; review 07 | The auth stack enforces 5/900; the account line resets and does not deny. Docs effectively right | Move values into faillock.conf; correct raw AUTH-2 |
| 4 | AUTH-10: locked root defeats key SSH | `50-redhat.conf` `UsePAM yes`; OpenSSH check guarded by `!use_pam` | B is right | Drop AUTH-10 or make it Info |
| 5 | KERN-9: no freshness gate | `xtask/src/tasks/latest.rs`; `fresh.rs`; `build.rs`/`gate.rs` callers | Already applied in consolidated audit: Medium themes omit it; verified-correct records KERN-9 refuted | None — resolved |
| 6 | MCP-2: helper drops approval digests | `system_route.rs:2396-2397` refuses `--approve` for system; user installs with approvals do not use the helper | B is right as stated; narrow one-root TOCTOU remains | Rewrite as a design limitation, not a dropped-digest bug |
| 7 | CRYPTO-9: releases workflow alerts below 10 days | `LevitateOS/releases` live tree has no workflows (reviewer-live); only a local template exists | B is right | Fix `docs/release-keys.md:222-224` or deploy the template |
| 8 | NET-3: stock 1.1 keeps 9090 open via settings upper | `recipes` history: 1.1 wrote open port, 1.2 removed it; apply-release reinstalls changed groups | B is right for stock; admin-edited zone persists | Add post-update firewall assertion; keep only the admin-edit residual |
| 9 | NET-4: "marketed" GSSAPI/forwarding hardening | Release notes only claim root-password refusal, empty passwords, no X11, MaxAuthTries, idle limits | A overstates | Merge NET-4 into AUTH-6 at Low |
| 10 | Audit §9/DOCS-1: Ember home page label unqualified | `EmberHomePage.astro:33` appends ", tested in virtual machines so far" | Already applied in consolidated audit §9 (names `DownloadPage.astro:103` and `variants.ts:73`) | None — resolved |
| 11 | BOOT-6: repair-modes defeats rollback isolation | A tampered root's `/sbin/init` runs as root with the same `/dev` after switch_root; review 05 | A overstates the boundary; pre-lock timing and repeat delay are real | Reframe Low/Medium |
| 12 | HW-1: Dell PERC H700 on aacraid | H700-H730 are LSI `megaraid_sas` (built in); review 19 | B is right | Use an aacraid Adaptec/older PERC example; fix `LPFCDV`→`SCSI_LPFC` |
| 13 | HW-14: helper-path ttyS0 installs are fine | `console=ttyS0 console=tty0` makes tty0 `/dev/console`; init shell binds there (`release.rs:60-61`; `init_installed.template:69,193`) | B is right for diagnostics/emergency shell; login/LUKS work on serial | Add console-order fix; weaken BOOT-3's serial premise |
| 14 | ROOTFS-4: sysext enabled nowhere | `sockets.target.wants/systemd-sysext.socket` present in the artifact | B is right | Say only the service is not auto-started |
| 15 | INSTALL-1: MBR ESP refused at `Esp::partition` before boot writes | `recboot/src/esp.rs:93` reads blkid; MBR disks get synthetic PARTUUIDs; failure is `firmware::encode` after writes; unwritable efivars can allow fallback-only | B is right for normal MBR; zero-id disks hit the earlier path | Fix failure site and impact |
| 16 | INSTALL-2: ~200 MiB ESP fails at recab room check | Two slots' measured boot files ≈ 83.5 MiB | B is right | Correct the threshold; keep the missing template minimum |
| 17 | AUDIT-3: modprobe loads and systemd units unaudited | module-load syscall rule exists; `/etc/systemd/system` is watched | B is right for those two classes | Keep only the other unit paths/configs |
| 18 | AUDIT-9: hidden files suppress seeding; whitespace names break ordering | `ls` ignores dotfiles; `printf '%s\n'` preserves spaces/tabs | B is right | Correct the raw claims |
| 19 | RELEASE-12: no receipt, write no-ops | Receipt exists; `packages.base.files` is an array, code expects an object; xtask never uses the fields | B is right | Fix diagnosis and remove the dead fields |
| 20 | RELEASE-6: no SOURCE_DATE_EPOCH anywhere | `busybox-static.rhai:75`, `rpm-effects.rhai:371`, fixed-time EROFS | B is right | Scope to the ISO container |
| 21 | RELEASE-1: `created_at 2026-12-20T01:52:09Z` as public start | `published_at 2026-12-21T12:16:42Z`; `created_at` equals the tagged commit date | B is right | Use published_at |
| 22 | CRYPTO-7: live user races recpart secrets | `/run/recpart` is chmod 0700 before writes; only an ignored chmod failure or `/run/recab` temp is exposed | B is right | Reframe |
| 23 | TRUST-8: silent tamper of installer cache | Recipe re-hashes against pins and falls back to network | B is right | Rewrite impact |
| 24 | CHAIN-4: permanent admin lockout | Faillock unlocks after 600–900 s once attempts stop | B is right | "Repeatable 15-minute lockout" |
| 25 | MAC-1: chronyd is a full sandbox counterexample | Shipped chronyd sets `NoNewPrivileges=no` after `yes` | B is right | Use another unit or state the exception |
| 26 | Audit verified-correct: no C-sudo NOPASSWD wheel rule | `sudoers.d/recipe-ginux` is a scoped wheel NOPASSWD rule | Already applied in consolidated verified-correct: "no general NOPASSWD wheel rule (only the command-scoped recipe-ginux-guard rule)" | None — resolved |
| 27 | AUTH-9: `/etc/sudoers` mode 0640 | Installed artifact is 0440 (staging tree 0640) | B is right | Cite the artifact |
| 28 | CHAIN-6 High | Raw CHAIN-6 is High (mutable) / Medium (A/B) | A flattens | Preserve the split |
| 29 | "Updates from 1.0/1.1 pass" | 1.0 passes only with the harness GSettings workaround | A omits the caveat | Say "1.1 fully; 1.0 with the documented workaround" |
| 30 | `no-revocation` only for EmberOS | LevitateOS/AcornOS 1.2 bases also carry no root key | Outside Ember scope but inconsistent | Extend the limit to all three (owner decision) |

---

## 5. Assumption hunt

The implicit premises of the audit, review, product docs and release claims, attacked one by one.

| # | Premise | Counterexample / evidence | Impact | Existing mitigation | Residual risk | Owner decision or code fix |
|---|---|---|---|---|---|---|
| 1 | "The LLM writes the recipes itself, so Recipe has no supply-chain attack surface." | Unsigned index on mutable `master` (`sources.rs:459-473`; `runtime.rs:19`); no approval gate (`approval.rs:26-42`); Ginux egress is port-only (`net.rs:6-9`); RPM signatures skipped (`rpm_package.rs:1-5`); sysusers can mint uid 0 (`accounts.rs:155,226-260`). The LLM is exactly the component that can be prompt-injected by web/recipe text. | An agent-written or updated recipe is attacker-influenceable software installed with root. | SHA-256 pins, Ginux ptrace, host seccomp/openat2, release-carried system groups. | High for user packages and non-release system installs; the pin is only as trustworthy as the index. | Code fix (sign index, pin egress, verify RPM signatures, approval gate); owner decision on catalog trust. |
| 2 | "Agent-with-root is mitigated by A/B rollback." | Shared `/etc` upper and `/var` survive rollback (`grant.rs:877-891`; `init_installed.template:421,455,725`); the grant is per-UID (`helper.rs:15-20`); disk.key opens both roots forever (`passphrase.rs:120-168`); audit is mutable (`audit-rules.rhai:11-34`). | Rollback undoes the root image, not accounts, units' state, settings, keys or audit. | Two roots, trial boot, held-back services, settings restore, shipped-settings entry. | Medium-High: rollback is a real net for boot failures, not a security boundary. | Mostly code fix (token-bound grant, disk-key rotation, audit remote); docs must be exact (product-handoff §1a already says so). |
| 3 | "The VM-only gate is enough." | All 34 cells use one q35/virtio profile (`gate-release.json` cells; `libvirt.rs`); storage controllers, NIC families, BMC, watchdog, EDAC absent (built `.config`); serial console ordering untested; hardware records missing and a hollow record would pass (`gate.rs:3140-3165`). | Real servers may not install or boot; recovery paths differ on real firmware. | VM coverage is broad for the disk/install/update logic; hardware-unverified is disclosed. | High for "production server" wording; driver gaps are install blockers on affected machines. | Owner decision to publish an explicit supported-hardware list; code fixes for drivers/console; hardware evidence to close. |
| 4 | "No root key is acceptable (disclosed `no-revocation`)." | The rescue release that carries a root key must be signed by the very key it would distrust (`SECURITY.md:36,49`; `trust.rs:376-381`); the sole key is a plain file (`SECURITY.md:31`). | A leak is fleet-wide and irreversible; `check` says "checked". | `--allow-plain-key` is explicit; the runbook documents rotation; no CI key. | High. The disclosure names the mechanism but not the bootstrap deadlock. | Owner decision on ceremony timing, but the deadlock and plain-key fact should be fixed/disclosed now. |
| 5 | "Firewall closure is enough for recweb." | Wildcard socket enabled at boot (`recweb.socket:6`); `web-console` does not depend on firewall (`deps=[]`); stopping/removing firewalld exposes it; docs recommend the trusted zone, whose target is ACCEPT; self-signed TLS trains click-through; recweb brokers passwords; faillock locks the admin. | Remote admin compromise or lockout once any barrier fails. | Public zone leaves 9090 closed on fresh installs. | Medium-High; defense in depth is absent by design. | Code fix (loopback bind, sandbox split, faillock scoping); docs fix. |
| 6 | "The chat question is consent." | Helper ignores `by`/`confirmed_by` (`helper.rs:15-20,492-503`); any process as the account can call; grants last 8 h–10 y; system path is not digest-bound. The grant ceremony does disclose this (`grant.rs:894-900`). | Prompt injection → unasked root persistence. | Sudo UID check, op table, kept-service blocklist, detached unit, grant re-read. | High for the product's own threat model. | Code fix (token binding, shorter caps); docs already partly honest. |
| 7 | "Manual backup is fine for a server." | Headless mount fails on ro A/B (`10-backup.ts:57-60`); no format/label; unplug without umount; no timer/status; home-only; structural check. | The likeliest failure is that no backup exists when needed. | restic is in the default set; docs state some limits. | Medium-High. | Code/docs fix; owner decision whether a scheduler is in scope. |
| 8 | "Boot options on update are acceptable because release notes say so." | Updates keep old options (`recab/boot.rs:653-682`; `recupdate/boot.rs:432-437`); audit=1 and lockdown=integrity absent on every updated system; up to six entry files; the Updating guide is silent; `emberos-1.2.json:14` says "Installed systems boot with lockdown=integrity by default", false after update. | Updated servers run without the advertised baseline. | Release-notes sentence; manual edit. | Medium. | Code fix (apply profile defaults on update with explicit opt-outs) or docs fix; owner decision. |
| 9 | "The production-release label is justified by the gate." | No real hardware, no root key, no MAC, Secure Boot off, plain key, backup manual, 9 limits remain; the label repeats unqualified (`emberos-1.2.json:10`, `SECURITY.md:5`, `support-policy.md:9`, `DownloadPage.astro:103`, `variants.ts:73`). | Users over-trust the release; auditors cannot reconcile label and limits. | Limits panel; before-install list (only 3 limits have `before` blocks). | Medium-High reputational/expectation risk. | Owner decision on wording; docs fix. |
| 10 | "The gate proves what the release notes claim." | `tested[]` lists 7 of 34 runs, labelled desktop; security checks conditional; no installed SSH login or recweb E2E; release ISO installed system never runs the script. | Claims outrun evidence, though the underlying cells mostly pass. | Prose and limits; gate report local. | Medium. | Code/test fix; docs fix. |
| 11 | "The release is signed, therefore its provenance is established." | One plain key; gate binds only the ISO; release non-draft before assets; releases-repo tag one serial behind; gate report unsigned/local. | A wrong or hostile artifact swap between gate and publish would not be caught except via ISO. | Publish re-hashes, signs, verifies, reads back; serial checks. | Medium. | Code fix (bind all files, draft publish, tag). |
| 12 | "Disk encryption protects the data at rest." | Encryption preselected, but the boot chain and initramfs are unsigned on the ESP and the passphrase is typed there; disk.key is permanent; no TPM unlock; no header backup. | Evil-maid or ESP-writing malware captures the key; a headless server deadlocks on reboot. | LUKS2/Argon2id, recovery key, ro root, Secure Boot off disclosed. | High for physical-access threat; Medium for headless recovery. | Code fix (UKI/signing, TPM/network unlock, key rotation); docs fix. |
| 13 | "Kernel hardening is present because mitigations are compiled." | Many security values come only from `x86_64_defconfig` and are unpinned (KERN-4: 25+ symbols absent from kconfig); no sysctl restrictions; SELinux permissive-develop without policy; broad debug surface. | A kernel bump can silently flip a security default; local attack surface is large. | Pin-survival check for listed lines only; stack/CPU mitigations strong. | Medium. | Code fix (pin subset, sysctls); owner decision on debug/suspend. |
| 14 | "Audit provides tamper evidence." | No `-e 2`, `-f 1`, local-only, root can delete, 40 MB ROTATE, root_exec blind, gate greps files. | Root-capable agent can erase the trail; forensic claims weak. | auditd enabled, baseline rules, loginuid. | Medium. | Code fix (`-e 2`, remote, server auditd.conf, coverage). |
| 15 | "The hardware waiver means only hardware is unverified." | The waived checklist is the only specification of several VM-testable behaviours (audit records, faillock, SSH root refusal, recweb login, restic second disk, power loss); the gate accepts hollow records. | Behavioural gaps hide behind a hardware label. | Checklist exists; hardware-unverified disclosed. | Medium. | Test fix; owner decision on release policy. |
| 16 | "Landlock confines Recipe's sandboxed programs." | No Landlock use in Recipe source; confinement is openat2/seccomp/ptrace; Ginux filesystem denial is path-string-based; host runs do not filter sockets/io_uring. | Published security claim is false; users over-trust the sandbox. | Real confinement layers exist and are non-trivial. | Medium as a claim error; sandbox itself is decent. | Docs fix first; optional code fix. |
| 17 | "sshd off by default means no SSH exposure." | Once enabled (documented path), password auth is on permanently, forwarding/GSSAPI inherited, faillock gives a lockout oracle, and there is no key-only migration. | A normal admin action opens a weaker-than-marketed surface. | Root password login prohibited; empty passwords no; X11 off; faillock bounds guessing. | Low-Medium. | Code fix (hardening defaults, key-only path) or docs. |
| 18 | "A/B makes updates safe on the default install; mutable is an explicit edge case." | A/B has untested power-cut windows and a shared ESP; mutable has no trial boot, no space preflight, no power-loss test; updates preserve old boot options; encrypted updates untested. | The default A/B path is safer but not proven under the failure mode it exists for; mutable can silently downgrade. | Trial boot/held-back A/B logic is sound in clean cases; gate updates pass. | Medium-High for mutable, Medium for A/B. | Code/test fix. |
| 19 | "Published limits are complete." | Missing: plain-key custody, boot-files-unencrypted for Ember, preselected encryption sentence, backup-manual-only, disk-key irrevocability, unauthenticated emergency shell, console-order recovery gap. | Readers cannot make an informed risk decision. | Nine limits do exist and are accurate where they apply. | Medium. | Docs fix (owner approves limit text). |

---

## 6. Untangle-style map of the audit

**Hidden links (one root cause split across areas).** These are the clusters that inflate the raw count:
- Trust root: RELEASE-TRUST-1 = CRYPTO-1 = DOCS-2 = CHAIN-1; RELEASE-TRUST-2 = CRYPTO-8; RELEASE-TRUST-3 = CRYPTO-9; RELEASE-TRUST-4 = RELEASE-7.
- ESP/LUKS: BOOT-4 = CRYPTO-3 = DOCS-7 = CHAIN-5 (and HW-10 repeats half).
- Module enforcement: BOOT-1/BOOT-2 = KERN-1 = CRYPTO-6.
- Module key: BOOT-7 = CRYPTO-2 = KERN-2.
- recweb: MAC-2 = WEB-4 (High vs Low), with NET-2, WEB-5, WEB-6 and CHAIN-4.
- Agent grant: MAC-4 = MCP-1 = CHAIN-3; MCP-5 is the duration facet.
- Landlock: MAC-6 = RECIPE-7.
- Effects root view: MAC-8 = RECIPE-9.
- LSM/sysctl: MAC-7 ≈ KERN-3/4/7.
- Auth/net: AUTH-6 = NET-4; AUTH-3 = WEB-1; NET-5 = AUTH-8; AUTH-9 = ROOTFS-6; NET-1 = DOCS-9.
- Update: AB-7 = UPD-10 = RELEASE-12; AB-11 = INSTALL-12 = DOCS-4 (and AUDIT-8 half); INSTALL-5 = GATE-4; INSTALL-7 = CRYPTO-4; TRUST-6 ↔ UPD-9.
- Hardware: KERN-5 = HW-12 = HW-18; HW-8 = GATE-9; HW-14 ↔ BOOT-3; HW-4 ↔ BOOT-9; HW-9 ↔ DOCS-7/CHAIN-10.

**Needless links (findings tied to transient implementation detail, not a durable root cause):**
- AB-7/UPD-10/RELEASE-12: the dead segment path is dormant; the durable issue is "do not advertise unimplemented fields".
- MCP-4 (limits checker bind/mount gap): speculative with no offending unit.
- RELEASE-TRUST-10, KERN-10, ROOTFS-8/9, HW-18: Info-level observations tied to packaging choices.
- BOOT-7/KERN-2's "prebuilt kernel not reproducible": a generic reproducibility issue, already RELEASE-6.
- M-16's stale REQUIREMENTS text: docs drift, not a security mechanism.

**Surplus (duplicates, composites, Info):**
- 6 of the 27 raw Highs are red-team chains (CHAIN-1…6); all 10 chains are composites with no independent root cause.
- Exact duplicate clusters listed above account for roughly 30 raw IDs.
- 10 Info findings and several Mediums downgraded here (MAC-1, AUDIT-1, BACKUP-1/2/6/7, GATE-1/2, RELEASE-1/4, DOCS-1).
- The audit's own 221 count is "with overlap allowed", so it is not a measure of distinct defects.

**Special cases (waivers, workarounds, Ember-specific branches):**
- `--allow-missing-hardware` (signed manifest records it) and the hollow-record gate.
- `--allow-plain-key` for this release.
- `RECUPDATE_KEYS_DIR` / `RECUPDATE_SKIP_REVOCATION_CHECK` (test cells and documented recovery).
- The 1.0 GSettings-schema harness workaround in the update scenario.
- The `channel-trust` cached cell.
- `--esp-type-any`, `--take-fallback`, `--slot-b-erase`, `--boot-unfinished`, `--allow-kconfig-drift`, `--skip-mirror-check`, `--allow-serial-gap`, `--break-trust-of`.
- Ember-specific code: `desktop="none"` branches (lockdown default, no updater GUI, no desktop apps), Rocky-vs-Fedora RPM layout branches (`/usr/sbin` vs `bin`), `HOST_OS_ID == "emberos"` in the firewall recipe, Fedora restic on glibc Ember.
- The one-virtio-profile gate and the single ttyS0 serial.

**Minimal canonical backlog structure (suggested):**
1. **Trust and release** (T-01…T-04, T-11…T-13, T-15, T-16, T-18, T-21, T-23).
2. **Boot, encryption and modules** (B-01…B-06, B-10).
3. **Agent, confinement and web** (M-01…M-05, M-07, M-11, K-01).
4. **Update resilience and installers** (A-01…A-10, U-01…U-06).
5. **Supply chain** (P-01…P-07, P-09).
6. **Operability: audit, backup, hardware, rootfs** (D-01…D-05, W-01…W-05, Q-01…Q-07, Q-19, Q-20, F-01).
7. **Claims and verification** (G-01…G-03, G-07, G-10, G-13, G-14, S-01, S-03, S-04).
This is the structure of the companion `canonical-backlog.md`.

---

## 7. Cross-area attack graph / leverage points

Prerequisites in parentheses; "breaker" = an existing control that stops or delays the chain.

| Chain | Steps (canonical IDs) | Prerequisites | Existing breakers | Residual | Leverage control |
|---|---|---|---|---|---|
| X-1 Release-key → fleet root | Read plain key (T-01) → sign hostile release.json+base → every system accepts → no withdrawal (T-01/T-02), freeze (T-03), unverified apply-release (P-04) | Shell as owner user or stolen builder | Signer is root-owned and non-dumpable; publish verifies; serial checks | Fleet-wide, irrecoverable on 1.2 | Root key + encrypted key + honest revocation (T-01/T-02) |
| X-2 Recipe → persistence surviving rollback | Unsigned index (P-01) → no approval (P-06) → Ginux exfil by port (P-02) → payload with skipped RPM sig (P-03) → shared /etc /var (M-05) | Catalog/index compromise or added source | SHA-256 pins, Ginux ptrace, release-root refusal for system groups (bypassable, P-09) | High | Sign index + pin egress + verify RPM sigs + approval gate |
| X-3 Agent user → root | Any process as agent UID → direct root-helper (M-04) → recipes.put/boot-other/restart → persistence; erase audit (D-01) | Active grant (8 h–10 y) and change level for the strongest ops | Sudo UID, op table, kept-service blocklist, grant re-read | High within the grant window | Token-bound grant + capped duration + audit remote |
| X-4 Network → admin | Reach 9090 or 22 (M-02/N-01) → phish self-signed TLS or guess password → su/sudo → root; or lock admin via faillock (H-03) | sshd enabled or 9090 opened | Public zone closed by default; 4 s delay; per-source limits; faillock | Medium-High | Loopback bind + sandbox split + key-only SSH + faillock scoping |
| X-5 ESP write → permanent decryption | Write ESP initramfs (B-01) → victim types LUKS passphrase → read disk.key (B-10) → decrypt /var + other root forever | Physical access or any root/code-exec | LUKS2, ro root, umask 0077; nothing verifies the ESP | High for physical access | Signed UKI/hash-pinned entries + disk-key rotation |
| X-6 Power loss / bad kernel → brick or silent downgrade | Torn FAT/trial state (A-01/AB-1) → corrupt `.previous` (AB-6) → ESP full of orphans (AB-9) → mutable no trial (U-01) → power loss mid-apply (U-02) → no space (U-03) | Power loss or hardware failure | A/B trial logic in clean cases; held-back services; journal resume | Medium-High | Power-cut cells + mutable trial + space preflight + orphan sweep |
| X-7 Local → root | Any local process → no MAC/sandbox (M-01/M-02) → userns/io_uring/perf unrestricted (K-01) → wheel guard (M-03) | Local code execution | Seccomp/openat2 for Recipe workers; password sudo; kernel mitigations | Medium | Sysctl profile + sandbox drop-ins + per-user guard caps |
| X-8 DoS / evidence destruction | Audit flood (D-04) → rotate away → fill /var → SUSPEND → no watchdog/BMC (Q-05/Q-06) | Local user or network noise; disk pressure | journald caps; audit backlog wait | Medium | Server auditd.conf + remote forwarding + watchdog/BMC tooling |
| X-9 Backup failure → unrecoverable | No timer (W-01) → mount fails (W-02) → check passes structurally (W-04) → home-only (W-05) | Operator follows docs | restic encryption, dedup | Medium | recbackup/timer + docs + real scenario |
| X-10 Recovery deadlock | Encrypted headless with no TPM/network unlock (Q-09) → reboot prompt unseen → no BMC (Q-05) → no header backup (B-11) → disk.key not rotatable (B-10) → backup lacks /etc (W-05) | Power event, disk fault, or lost passphrase | Recovery key on paper; emergency shell (but console order, B-04) | Medium-High | TPM/network unlock + header backup + disk-key rotation + console fix |

**Smallest set of controls that breaks the most chains:** (1) signed boot chain / hash-pinned entries (breaks X-5 and shrinks X-6/X-10); (2) root key + honest revocation (breaks X-1's irrecoverability); (3) signed Recipe index with pinned-IP egress and RPM signature checks (breaks X-2); (4) token-bound, short-lived agent grant (breaks X-3); (5) loopback recweb + key-only SSH + faillock scoping (breaks X-4); (6) remote audit forwarding with `-e 2` (shrinks X-8). Items 1–4 are the minimum for the product's own "agent with root" model; items 5–6 are the minimum for a server exposed to a network.

---

## 8. Coverage gaps

What the 40 agents (20 auditors + 20 reviewers) missed, verified where the repo allows:

| Gap | Evidence | Severity | Status |
|---|---|---|---|
| Server NIC families absent (`QED/QEDE/SFC/NFP/QLCNIC/NETXEN_NIC`) | Built `.config` unset; no modules; qed firmware shipped unusable | Medium | Confirmed-by-artifact (review 19 missed-finding; I re-verified) |
| Built-in `ice` DDP firmware missing from the initramfs → Safe Mode | `CONFIG_ICE=y`; installed initramfs has no `/usr/lib/firmware` (my cpio parse); DDP files exist in rootfs | Medium | Confirmed-by-artifact/code |
| Console ordering hides initramfs errors and emergency shell on headless serial | `release.rs:60-76`; `init_installed.template:69,193`; only LUKS prompts all consoles | Medium | Confirmed-by-code |
| `systemd-firstboot.service` enabled in sysinit.target.wants; interactive wizard possible on a manual mutable install without machine-id | Tar listing; unit has `ConditionFirstBoot`/`ConditionPathIsReadWrite=/etc` | Low | Confirmed-by-artifact |
| Headless update notice never surfaced as the Updating page says | `recupdate notice` writes JSON only; motd/issue static; only desktop notifier | Low/Medium | Confirmed-by-code (review 03) |
| `execveat` not audited | `audit-rules.rhai:32-33` only `-S execve` | Low | Confirmed-by-code |
| `audit_backlog_limit=8192` on live but not installed entries | `release.rs:73-74` vs `plan.rs:924-928` | Low | Confirmed-by-code |
| Live auditd.conf (`space_left=75`) vs 64 MiB tmpfs `/var/log` | `auditd.conf` extracted; `live-overlay.rhai` tmpfs | Low | Confirmed-by-artifact/code |
| Key cut-off breaks `trust-path` | `release-keys.md:245`; `trust_path.rs:102-114`; `release_cache.rs:166-208` | Low/Medium | Confirmed-by-code |
| GH publish token exposed to same-user processes via child env | `xtask/src/tasks/release/remote.rs` token handling (review 18) | Low/Medium | Confirmed-by-code (not re-checked here) |
| `recinit.keymap=` token vs tailored keymaps | `recupdate/boot.rs:407-436`; `microcode.rs:253-277,423-434` | Low/Medium (encrypted non-US) | Confirmed-by-code |
| Ember UI-driver install path not gated | `gate.toml:44-46`; only levitate/acorn get `driver="ui"` | Medium | Confirmed-by-code |
| Release ISO's installed system never runs installed-boot checks | Gate scenario inputs; cold-fetch checks receipts only | Medium | Confirmed-by-code |
| Cold-fetch fingerprints not bound to ISO/serial digest | `gate-published.json` fingerprints | Low | Confirmed-by-artifact |
| Two of three Ember installed-boot cells skip the server block | `test-installed-boot.sh:89` nmcli gate; base flavour has no NM | Low | Confirmed-by-code/artifact |
| Stale `update-untested` limit text ("1.0 to 1.1") | `limits.json` text vs `fixed_in.emberos=1.2` | Low | My addition; docs |
| `emberos-1.2.json:14` says installed systems boot with lockdown by default, false for updated systems | Release notes vs A-07 | Low | My addition (same root as A-07) |

Surfaces still not covered by any evidence at all: real server storage/NIC/BMC/watchdog/EDAC hardware; recweb end-to-end on installed Ember; backup restore after reinstall/update; installed SSH login and faillock behaviour; mutable power-loss and ENOSPC; ESP/firmware edge scenarios in the gate; TPM/network unlock; suspend on servers; PCIe/memory hotplug; multi-user run visibility; NTP/DHCP time trust; and the rescue/rollback plan after a release-key compromise.

---

## 9. Recommended fix order

Effort: **S** hours, **M** days, **L** weeks/build. "Evidence" is what closes the item.

### Before the next release — backlog P0 first, then P1 quick wins

Backlog P0 is the ten canonical High rows: **T-01, B-01, B-07, M-02, M-04, U-01, U-02, P-01,
P-02, Q-01**. Items marked **(P1)** below are recommended quick wins, not P0; this table is a fix
order, not a second release-blocking set. T-02 is the cheapest P1 promotion if the P0 set is
expanded (it makes `check` honest about T-01).

| # | Item | Effort | Needs | Closing evidence |
|---|---|---|---|---|
| 1 | **P0** T-01 root key + encrypt key + honest revocation + plain-key limit; destroy/recreate the offline plaintext backup | M (ceremony) + S (code) | Owner ceremony | `*.root.pub` in base; `revoked.json` published; `check` says `no-root-key`; limit text; offline backup re-encrypted |
| 2 | **P0** B-01 document the ESP/LUKS consequence now; add `boot-files-unencrypted` for Ember; plan UKI/signing | S now, L later | Owner decision on Secure Boot signing | Limit text + install-page warning; later signed UKI entries |
| 3 | **P0** B-07 refuse staged kernel private keys and delete the module-signing key after publish | S | — | Publish guard + deletion; rerun message |
| 4 | **(P1)** T-02/T-23 revocation reporting and key cut-off fix | S | — | `channel-trust` test updated; trust-path dry-run with a retired key |
| 5 | **(P1)** A-07 boot options on update (or exact docs) | S/M | Owner decision | Updated entry carries `audit=1 lockdown=integrity` unless opted out; gate assertion |
| 6 | **P0** U-01/U-02 mutable trial + power-loss/space preflight cells | M/L | Gate time | A scenario that fails the new kernel and recovers; ENOSPC cell |
| 7 | **P0** M-02 recweb loopback bind + compatible sandbox subset + docs fix | M | Owner decision on broker split | Unit diff + gate scenario starting recweb |
| 8 | **P0** M-04 grant duration cap and state the per-UID scope in limits | S | Owner decision | Grant text/limit; code cap |
| 9 | **P0** P-01/P-02 sign index and pin egress (or correct the boundary doc) | M/L | Recipe design | Index signature verify path; Ginux config with addresses/caps or doc corrected |
| 10 | **(P1)** W-01/W-02 backup docs mount fix + unmount + exclude Restored; add a backup scenario | S/M | Gate time | Docs diff; scenario passes |
| 11 | **(P1)** G-01/G-02 make security sections unconditional and add installed SSH login | M | Gate time | Report evidence with check counts and an SSH auth cell |
| 12 | **P0/P1** Q-01 storage drivers (P0) / Q-19/Q-20 NIC drivers (P1) or a supported-hardware list | M | Owner decision | Kconfig diff or documented matrix |
| 13 | **(P1)** D-01/D-04 `-e 2`, server auditd.conf, remote forwarding option | S/M | Owner decision | Rules diff + config + a flood test |

### Next (not blocking, but cheap and high-value)
- S-01/S-03/S-04 docs truth pass; limits additions for plain key, boot files, backup manual, disk-key permanence, emergency shell.
- T-12/T-11 bind all published files to the gate; draft publish; tag after channel.
- T-13/T-15/T-16 sources-check, licence text, ISO reproducibility decision.
- A-09/A-10/A-11 template ESP minimum, plan-time boot validation, payload hashing (bind the existing `release-set.json`).
- B-02/B-03/B-04 fail-closed init writes, authenticated/timed shell, console ordering.
- Q-05/Q-06/Q-07 ipmitool, watchdog drop-in, Intel EDAC + rasdaemon + APEI memory failure.
- F-01 polkit (with an auth agent) or document sudo-only administration.
- P-03 verify RPM signatures at install.

### Longer (needs design/build)
- SELinux policy, Secure Boot/UKI chain, TPM/network unlock, per-agent grant tokens, recweb broker split, recipe index signing with a root of trust, real hardware records, recbackup.

### Needs runtime / hardware / owner decision
- Hardware records and real-server gate profile (hardware).
- Power-cut and ENOSPC outcomes (runtime).
- Whether the "production" label stays, whether MODULE_SIG_FORCE/forced lockdown are revisited, whether a scheduler is in backup scope, whether mutable is a supported server mode, and the key ceremonies (owner).

---

## Bottom line

The audit's core architecture findings hold. Its severity count does not: after deduplication there are 10 canonical High root causes, not 27, and none is a demonstrated Critical. The DeepSeek review materially improved the corpus by refuting five raw claims and correcting a dozen mechanisms, but it did not resolve its own cross-area inconsistencies. EmberOS 1.2 is a well-built, honestly limited VM-tested server base whose "first production release" label is ahead of its trust root, boot chain, confinement, operability and hardware evidence.


---

## Lens reconciliation (post-pilot)

Three concurrent full-context lens reviewers checked this adjudication and the
DeepSeek review; their full reports are committed as
`docs/production-readiness-audit-emberos-2026-12-21-lens-attack-graph.md`,
`docs/production-readiness-audit-emberos-2026-12-21-lens-release-truth.md` and
`docs/production-readiness-audit-emberos-2026-12-21-lens-meta-review.md`.
Corrections applied to this file:

- **Severity arithmetic fixed** (§1): 20 raw Critical/High IDs appear in the 10
  canonical High rows; 8 are adjudicated down to Medium.
- **Review misattributions fixed** (§3): raw WEB-1 (not review 11) mis-cited
  `system-auth:14`; review 20's verdict column (not its raw-quote column)
  correctly narrows CHAIN-4; the AUDIT-6 malformed title is in the raw report and
  `docs/emberos-audit-2026-12-21/raw/09-audit-subsystem.md` and
  `docs/emberos-audit-2026-12-21/all-findings.json`, not the committed appendix.
- **Stale contradiction rows marked resolved** (§4 rows 1, 2, 5, 10, 26).
- **§9 reconciled with the backlog**: backlog P0 is the ten canonical High rows
  (T-01, B-01, B-07, M-02, M-04, U-01, U-02, P-01, P-02, Q-01); B-07 was added,
  P1 quick wins are labelled `(P1)`, and T-01's acceptance now includes
  destroying/re-encrypting the pre-2026-12-07 offline plaintext key backup
  (`docs/release-readiness.md:16`).
- **Review report table fixed**: area 01's 4 cross-area duplicates are secondary
  (not primary), so the primary duplicate column sums to 28 and 161+27+5+28=221.
- **Missing traceability added to the backlog**: `RELEASE-TRUST-5` (T-24),
  `RELEASE-4` (T-27), `DOCS-5` (S-05), `BACKUP-3` (W-03), plus lens rows for
  T-25..T-28, S-06..S-10, P-05, P-07, U-05, A-19, A-23, D-06, M-12, M-13, B-12,
  Q-21, Q-22. The P0 set is unchanged at ten rows.

**Release-truth lens.** Artifacts are authentic and consistent: all six
manifest-named files match hash/size, both Ed25519 signatures verify against the
committed and shipped `2026-11` key, live channel and all 8 GitHub assets match
byte-for-byte, 25/25 submodule pins equal gitlinks at `c0f734b9`, and the release
gate is exactly the 34-cell Ember matrix (33 pass + 1 cached). No
manifest-vs-published mismatch was found. The failures are claim-vs-evidence:
unqualified "first production release", no public plain-key limit, notes
claiming automated coverage for web console/backup and updates through the
production channel, "every release asset is cryptographically signed" (only
`release.json` has a `.sig`), tested runs labelled desktop on a headless OS
(8 gate cells mix cell `flavour:base` with fingerprint `desktop`),
non-draft publish before assets/channel, releases-repo tag on the previous
serial, gate→publish binding only the ISO, published-gate commit/digest binding,
sources-check omitting EmberOS, and licence/source copy overclaims. The
`ssh infra` copy remains an unaudited needs-host gap (the local runbook copy was
created and verified by the lead, but no record is in the repo).

**Meta-review lens.** All 10 P0 anchors were independently re-verified and hold.
The five headline DeepSeek refutations (AB-2, KERN-9, MCP-2 as stated, AUTH-2,
AUTH-10 by mechanism) are sound. The review report's aggregate count statement
(161/27/5/28) is the only partition that sums to 221; the per-area table's
duplicate column had counted secondary duplicates and was corrected. The
"other 14" severity arithmetic and the two misattributions above were corrected.
One raw Medium (`RELEASE-TRUST-5`) and several Medium/Low findings lacked
canonical/backlog owners; they are now in the backlog additions. The only
material omission in T-01's acceptance was the offline plaintext key backup,
now included. Q-19 (missing server NIC families) is rated Medium while Q-01
(storage) is High; both block classes of servers; Q-19 is kept Medium because a
NIC-less install can still use `--parts-from`, but the distinction should be
stated when the hardware support matrix is published.

**Attack-graph lens.** All ten X chains are real compositions and none relies on
a formally refuted finding, but the chain text needs corrections: X-1 separates
P-04 (needs root) and T-02 (amplifier); X-2's SHA-256 pins are not a breaker
under index compromise; X-3 requires a current grant and (for recipes.put/
boot-other/restart) the change level; X-4 is a repeatable 10–15 minute lockout
for password-auth only, not permanent/pubkey/brute-force; X-5 drops the refuted
CRYPTO-7 link; X-6 must delete AB-2 and add the half-written safe-entry
promotion; X-7 uses `user.max_user_namespaces` (not Debian's
`kernel.unprivileged_userns_clone`) and notes wheel already has password sudo;
X-8 splits audit-flood from disk-fill (rotation is bounded at 40 MB); X-9 is
backup absence/misuse, not attacker-written repo; X-10 says no cryptenroll
*wiring* and cites BACKUP-6 (not W-05) for home-only scope. Ten new cross-area
chains (Y-1..Y-10) were added, highest value: plain release key + publish token
→ forged fleet release; unverified installer payload; console/live or initramfs
root → ESP rewrite → permanent decryption; agent persistence via `repair-modes`
before the A/B lock. Leverage: T-01 dominates all chains; after it, the minimum
cut is signed boot chain + token-bound grant + honest/staged shared state, then
loopback recweb/key-only SSH and remote audit (detection only).
