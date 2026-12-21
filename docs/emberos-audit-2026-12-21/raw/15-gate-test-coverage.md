# EmberOS 1.2 serial 3 — release-gate and test-coverage audit (auditor 15)

Scope: `testing/gate.toml` Ember cells at `4daac15f` (release built from `c0f734b9`), the two
gate reports `20261221T092554Z-c0f734b9508b` (release, 34 cells: 33 pass + 1 cached) and
`20261221T123018Z-6a57d389524d` (published, 2 cold-fetch cells), scenario code under
`testing/install-tests/src/scenarios/`, guest scripts under `test-scripts/`, and gate/publish
validation in `xtask/src/tasks/gate.rs`. Read-only inspection, 2026-12-21.

## Findings

### EMBER-GATE-1 — Security-baseline checks in the installed-boot script are conditional and grep-only; a pass cannot show which ran
- Severity: High · Confidence: confirmed-by-code
- Evidence: `testing/install-tests/test-scripts/test-installed-boot.sh:56` wraps the whole
  "Security baseline" section in `if [ -f /etc/pam.d/system-auth ]`; `:84` wraps the EmberOS
  lockdown/recmcp block in `ID=emberos`; `:89` wraps the server block (NetworkManager, firewalld,
  9090, recweb, restic) in `[ -x /usr/bin/nmcli ]`. `lib/common.sh:54-64` (`report_results`)
  passes when zero checks failed, however many were skipped. The harness discards the transcript
  on success: `guest.rs:122-132` returns only `"<script> passed"`, so the gate report evidence
  for all three Ember `test-installed-boot` cells (ab/base line 26, mutable/base line 31,
  ab/desktop line 45) is identically "test-installed-boot.sh passed" with no check count.
  Within the section, faillock/pwquality/audit-rules are presence greps (`:60-62`: e.g.
  `grep -q '/etc/passwd' /etc/audit/audit.rules`), `audit=1` is a cmdline grep plus auditd
  active (`:58-59`), module-sig/kexec are proc-value reads (`:80-81`); `sshd -T` values are
  genuinely parsed (`:64-79`) — the strongest part.
- Impact: if a future Rocky base drops/renames `/etc/pam.d/system-auth`, or os-release ID/NM
  regresses, the security claims in `docs/website/src/releases/emberos-1.2.json:13-14` silently
  leave the test while the cell still passes. Even today, no behavioural proof exists that
  faillock locks after 5 tries, pwquality rejects weak passwords, or audit rules generate
  records — those behaviours exist only as manual hardware-checklist lines
  (`testing/hardware/checklist.md:73-76`), waived for this release (see EMBER-GATE-9).
- Fix: make the sections unconditional asserts for systemd/glibc variants (`test -f` as a
  `test_command`), record per-script passed-check counts (and section names) into the run
  manifest evidence, and add behavioural checks: 5 bad logins lock the account, `ausearch`
  finds an event after a passwd change, unsigned module load is refused.

### EMBER-GATE-2 — No end-to-end SSH login to an *installed* EmberOS is ever tested
- Severity: High · Confidence: confirmed-by-code
- Evidence: the gate's only SSH-to-guest paths are to the *live* medium
  (`scenarios/mod.rs:1025` `verify_live_boot_ssh_login`, used by install/test-install-base/
  install-guards). For the installed system, `test-installed-boot.sh:52-54` starts and stops
  sshd locally on the serial console; `:94` only queries firewalld's service list. No scenario
  connects over TCP to an installed system, authenticates by password or key, or checks that
  root-password login is refused over the wire (`checklist.md:67,75` — manual only, waived).
  Persistence of a user-enabled sshd across reboot / `recab copy` / update on A/B is likewise
  unasserted (no `is-enabled` persistence check exists in the machine-state scenarios).
- Impact: SSH is the primary admin path of a headless server. Host-key generation, privilege
  separation dir, firewall zone behaviour, faillock interaction with SSH, and A/B `/etc`
  overlay persistence of the enable symlink could all be broken while every gate cell passes.
- Fix: add an installed-system SSH cell (host→guest over the VM network): enable sshd, reboot,
  connect with key, verify root-password refusal and non-root password handling, survive a
  `recab copy`+`boot-other` and an update.

### EMBER-GATE-3 — Updated systems' security and server posture is never verified; the gate cannot see the known audit/lockdown downgrade
- Severity: Medium · Confidence: confirmed-by-code (downgrade itself disclosed at `emberos-1.2.json:45`)
- Evidence: the `update` scenario's post-update checks (`scenarios/update.rs:711-913`) verify
  serial, os-release, kernel, base-program hashes, setuid bits, `/etc/profile`, `/home`, and
  `getty@tty1` — they never run `test-installed-boot.sh` and never assert audit=1,
  lockdown=integrity, sshd hardening, NetworkManager/firewalld/recweb/restic presence, or the
  default server groups' receipts. The "groups survive" claim (`emberos-1.2.json:18`) rests on
  the after-update broken-packages list being empty (`update.rs:807-819`). No encrypted-install
  update cell exists either (encrypted cells are fresh installs only, gate lines 69-70).
- Impact: every user updating 1.1→1.2 silently keeps pre-baseline boot options (known, manual
  entry edit per the notes) — but nothing in the gate would catch a regression that also drops
  the groups, or a broken encrypted update path. The manual workaround in the notes is untested.
- Fix: run the installed-boot script (or its security/server sections) on the updated system in
  both update cells; add at least one LUKS2 A/B update cell.

### EMBER-GATE-4 — ESP/firmware scenarios exist but are excluded from the release gate
- Severity: Medium · Confidence: confirmed-by-code
- Evidence: `testing/gate.toml:110-111` admits "Left out: loader-refresh* and the fresh-install
  ESP scenarios". For Ember the only ESP cell in the release report is
  `shared-esp-foreign-fallback` (ab, base flavour). Not gated for any distro/Ember:
  `firmware_entry_prepopulated.rs` (foreign `Boot0000` first in BootOrder — the common
  vendor-OS-on-server case), `boot_other_no_efivars.rs` (read-only efivarfs: `boot-other`/
  `update` menu fallback), `esp_checks.rs` (ESP partition-type/mount refusals),
  `esp_private.rs` (ESP mounted `fmask=0077` on fresh installs and after 1.0 updates — the
  privacy property `tools/recpart/src/exec.rs:862,879` tries to provide), and `loader_refresh.rs`
  (1.0→new loader migration). The `update` cells check loader entries but not firmware entries
  or ESP mount options.
- Impact: real server firmware (prepopulated entries, read-only efivars, vendor fallback
  loaders) is exactly the untested surface; a regression making `/boot` world-readable
  (kernels/initramfs readable by any local user) would pass the gate.
- Fix: add these five scenarios as Ember release cells (at least firmware-entry-prepopulated,
  boot-other-no-efivars, esp-private), or state in the notes why VM firmware makes them moot.

### EMBER-GATE-5 — No power-loss-during-update, disk-full, or mid-update network-failure cells
- Severity: Medium · Confidence: confirmed-by-code
- Evidence: power loss is genuinely simulated only for a mutable Recipe install
  (`interrupted_change.rs:22-25`, `virsh destroy` at three journal points). `other-root-guard`
  kills guest *processes* (page cache intact), not the machine. There is no cell cutting power
  during `recab update`/`recupdate apply`/`recab copy` — the exact event
  `checklist.md:79` ("A power loss during an update leaves a bootable system") reserves for the
  waived hardware check. No ENOSPC cell exists (nearest: the encrypted cell's 32 GB success
  anecdote). Network failure: update cells run against an online host-local channel; offline
  resume lives only in `update_bridge.rs` (not a gate cell) and host-side `channel-trust` cases;
  no cell drops the network mid-fetch or kills DNS/GitHub during an update or install.
- Impact: the A/B "if it does not start, you return to the previous root" promise
  (`emberos-1.2.json:42`) is unproven under the failure mode that matters most (power cut
  mid-copy/update, full disk mid-Recipe), and a GitHub/mirror outage during first install is
  only discovered post-publish by cold-fetch.
- Fix: virsh-destroy cells during recab update and recab copy (both roots must boot after);
  an ENOSPC-during-update cell asserting the booted root is untouched; a mid-fetch network-drop
  cell asserting clean refusal/resume.

### EMBER-GATE-6 — `cached` counts as pass at publish time, and publish revalidates only the report's shape
- Severity: Medium · Confidence: confirmed-by-code / confirmed-by-artifact
- Evidence: `xtask/src/tasks/gate.rs:149` `PASSED = ["pass", "cached"]`. In the actual release
  report, `channel-trust` is `cached` with `detail: null`; its run manifest
  (`…/scenarios/channel-trust/A2clcSY3pSEEV673/run-manifest.json`) finished 07:26Z, ~2 h before
  the gate started 09:25Z, with the same fingerprint. `report_passed` (`gate.rs:2911-3034`)
  re-checks the exact cell set, product statuses and finished/dirty/cut flags, but does not
  re-open any run manifest, fingerprint, evidence or log; `read_report` (`:744-748`) merely
  JSON-parses the unsigned report under `~/.local/state/levitate-gate/reports/`. `gate record`
  (`:3177-3222`) copies `passed` into the ledger without calling `report_passed` at all. Two
  steps are skipped-by-design in both reports ("host checks", "desktop-apps stories",
  `ALLOWED_SKIPS :117`) and still count as a pass.
- Impact: within a genuine gate run this is well-defended (see Verified correct), but at publish
  time the binding to run manifests is trust in a mutable local JSON file; a stale or edited
  report whose cell list matches the matrix publishes. Ordinary risk is operator error (wrong/
  pruned/older report selected), not forgery.
- Fix: in `publish_check`, re-run the `passing_run` manifest check per cell (or embed manifest
  hashes in the report and verify them); make `gate record` call `report_passed`.

### EMBER-GATE-7 — recmcp coverage on Ember is one mutable-mode cell; the A/B agent path and agent events are untested there
- Severity: Medium · Confidence: confirmed-by-code
- Evidence: gate line 104 is the only Ember recmcp cell: `recmcp-one-root` on a mutable base
  install (install jq with `change`, restart refused during Recipe, remove jq —
  `recmcp_one_root.rs:1-17`). The positive A/B path (`prepare` → `prepare_root`/`start_root`,
  the safer flow and Ember's default install mode) is exercised only as refusals here.
  `recmcp-limits` (gate:107) and `recmcp-events` (`service_failed`/`root_fell_back` event
  stream, gate:109) are restricted to LevitateOS desktop. The notes claim recmcp is "covered by
  automated tests on EmberOS: an agent connects, reads the system, installs and removes
  software … and restarts the server" (`emberos-1.2.json:17`) — true only for the mutable cell.
- Impact: on the default A/B server install, an agent's prepared change, grant expiry, service
  stop/start refusals and failure events are unproven; a headless-specific grant bug (no
  polkit/login screen) would pass the gate.
- Fix: add an Ember A/B recmcp cell exercising `prepare`/`start_root` end-to-end, and run
  `recmcp-events` for Ember (it needs no desktop).

### EMBER-GATE-8 — Backup and web-console claims outrun their tests
- Severity: Medium · Confidence: confirmed-by-code
- Evidence: restic is tested only inside the nmcli-gated block of `test-installed-boot.sh:99-110`:
  init/backup/restore of one file in a same-disk temp repo with `RESTIC_PASSWORD=test-only`.
  The recipe advertises separate-disk/SFTP/cloud repositories (`recipes/backup.rhai:58`); the
  separate-disk restore + `restic check` item is `checklist.md:72` (manual, waived). recweb is
  tested by service-definition existence, socket enabled-and-service-not-running, and a
  firewalld `query-port` (`:95-97`); the service is never started, never connected to, and no
  login/tunnel is attempted (`checklist.md:70` manual, waived). Cold-fetch verifies the backup
  *receipt*, not a restore.
- Impact: "restic backups in the default server set" and the closed-9090 story are verified only
  to the level of config presence; a recweb that crash-loops on socket activation, or a backup
  that cannot restore after reinstall, passes.
- Fix: start recweb via its socket and fetch a login page (and assert the firewall drops a
  real connection attempt from another namespace); restic round-trip to a second disk image
  with `restic check` and a restore after re-login as a different user.

### EMBER-GATE-9 — `--allow-missing-hardware` is mechanically narrow but effectively waives VM-testable behaviour, not just hardware
- Severity: Medium · Confidence: confirmed-by-code / confirmed-by-artifact (hardware absence itself is disclosed)
- Evidence: the narrowness is real and verified: `publish_check` waives only
  `HardwareStatus::Missing` (`gate.rs:2697-2700, 2883-2904`); a present-but-failing record
  still refuses (`:3148-3165`); the reason and both machine ids (`intel-server`, `amd-server`,
  `testing/hardware/machines.toml:20-28`) are recorded in the signed `release.json`
  `verification.hardware` block of the built release. However, the waived checklist
  (`testing/hardware/checklist.md:63-79`) is the *only* specification of several behaviours
  that need no physical hardware: audit log receives records (73), faillock actually locks
  (74), SSH root-password refusal over the wire (75), recweb browser login (70), restic to a
  separate disk (72), power loss during update (79). VM false-confidence specifics: virtio-scsi/
  virtio devices only (`tools/recqemu/src/libvirt.rs:161-241`), one QEMU serial
  (`console=ttyS0`, `scenarios/install.rs:28`) — no NVMe/AHCI storage, no physical NIC drivers,
  no second/third serial (BMC SOL on ttyS1/ttyS2), no vendor firmware efivars.
- Impact: readers of the "hardware-unverified" limit reasonably infer only device-driver risk;
  in fact a slice of security/data behaviour has no automated or manual evidence at all for 1.2.
- Fix: split the checklist into "needs hardware" vs "VM-testable"; the latter should be gate
  cells (see EMBER-GATE-1/2/5/8) regardless of hardware records.

### EMBER-GATE-10 — Update cells prove the mechanism with a throwaway key and revocation-check skipped; the from-serial set is dynamic and unasserted
- Severity: Medium · Confidence: confirmed-by-code / confirmed-by-artifact
- Evidence: (a) `release_channel.rs:205-212` points the guest at a per-run throwaway key with
  `RECUPDATE_SKIP_REVOCATION_CHECK=1`; production-key verification of the *target* release in a
  guest update is never exercised (production keys are used to fetch the *source* 1.0/1.1
  releases — see Verified correct — and cold-fetch exercises production keys for install
  fetch-parts only). With Ember carrying no root key (`no-revocation` limit), the revocation
  path in a real guest update has no end-to-end evidence. (b) The from-set is `[1, public-channel
  serial]` (`update.rs:206-232`); the report fingerprint records `channel:Some(2)`, but
  `report_passed` never parses evidence to require both the 1.0 and 1.1 legs ran. If the channel
  moves to serial 3, a serial-3 rebuild silently narrows to `[1]`. (c) The 1.0 leg installs a
  harness-patched system: a minimal GSettings schema is injected before setup
  (`update.rs:284-287`); stock published 1.0 cannot finish its default set (disclosed limit,
  and the evidence string says so).
- Impact: "tested updates … through the signed release channel" (`emberos-1.2.json:18`) is
  accurate for the update machinery but not for the production trust path users will actually
  traverse; and the 1.1 leg's presence in a future gate pass is a matter of external channel
  state, not gate enforcement.
- Fix: assert in `report_passed` (or the scenario) that evidence contains both from-legs for
  the claimed serials; add one guest update against the production channel keys (cold-fetch
  style) or explicitly scope the claim in the notes.

### EMBER-GATE-11 — Pass evidence can silently contain sub-checks that "did not run"
- Severity: Low · Confidence: confirmed-by-artifact
- Evidence: machine-state cells run on base installs and their evidence states "(not on this
  install: a NetworkManager connection, a CUPS queue, the login screen's guest switch)" was
  skipped — for Ember (whose real install carries NetworkManager from the server set),
  NetworkManager-connection preservation across recab copy/update is therefore untested.
  `machine_state_update.rs:889`: "the BusyBox account race did not run" on Ember (legitimate —
  glibc shadow-utils — but the same prose pattern). busybox-reproducible's third build took
  planned/unpublished sources from the builder's local store (`busybox_reproducible.rs:17-20`,
  evidence: "from the store, not yet published"), proving local-bundle completeness rather than
  public recoverability at gate time.
- Impact: a reader scanning statuses (or the website "tested" list) cannot see that named
  sub-behaviours were skipped; only careful evidence reading reveals it.
- Fix: structured per-cell sub-results (ran/skipped with reason) in the report, and a
  server-set (desktop-flavour) machine-state cell for Ember so NM connections are covered.

### EMBER-GATE-12 — The published-level gate runs after publishing and is not a publish precondition; the full evidence trail is local and prunable
- Severity: Low · Confidence: confirmed-by-code / confirmed-by-artifact
- Evidence: `testing/gate.toml:116-124` defines `published` (cold-fetch ab+mutable), run "right
  after publishing" (runbook step 10); `publish_check` requires only a release-level report.
  The published report (`20261221T123018Z-…`, commit `6a57d389`, not the release source
  `c0f734b9`) did pass for emberos-3 with empty caches and no overrides — but nothing would have
  stopped publication had it failed. Retention: the gate keeps the newest 14 reports plus
  ledger-named ones (`gate.rs:92, 2469-2482`); no `testing/verification/gate/emberos-1.2.json`
  ledger entry exists in this checkout (only `testing/verification/README.md`), so the
  release-level report cited in the signed `verification` block is a local file subject to
  pruning. The website `tested` list (`emberos-1.2.json:60-110`) contains only 7 of the 34
  cells — those whose inputs reach the release build (`release/mod.rs:603-670`) — and publish
  validation checks only that the list is non-empty (`release/publish.rs:891-896`).
- Impact: post-hoc auditability of "what was proven for 1.2" depends on one operator's
  `~/.local/state`; a broken public fetch is discovered after, not before, the release is live.
- Fix: `gate record` the release report into the ledger at publish time; consider requiring
  the published-level cold-fetch for the *previous* serial as a release precondition, and
  publish the full cell list (not only release-input runs) in the notes.

## Verified correct

- Publish binding is strong where it counts: exact matrix-now cell set at the report's commit
  is required (`gate.rs:2960-3011`), every product must pass, ISO SHA-256 is matched to the
  report (`:2731-2743, 2783-2789`), source-commit/test-only-code reuse is re-derived from git
  (`:2841-2865`, `TEST_ONLY :127-133`), dirty/cut/unfinished reports refuse.
- In-run pass integrity: `run_cell` downgrades a pass whose named run manifest is not a
  passing run of that exact scenario/mode/flavour (`gate.rs:2209-2239`); fingerprints are
  content-addressed over harness sources, contract, ISO *payload* digest (not container
  timestamps), and install-disk identity (`scenarios/mod.rs:1638-1802`); a newer failure
  supersedes older passes (`:267-323`). The one cached cell (channel-trust) shares its
  fingerprint with the 07:26Z run including the recupdate binary digest.
- Channel-trust itself is substantive: 17 cases including a fail-before against the published
  1.0 recupdate, withdrawn-key/stale-date handling (`src/bin/channel-trust.rs:497-821`).
- Update negatives are real: an undamaged-fetch control precedes the one-byte-damaged
  `base.tar.zst` refusal with boot-state comparison (`update.rs:628-649`), lower-serial
  refusals before and after update, setuid-receipt verification (`:512-551`). Source releases
  are fetched from the public cache only after signature verification against the committed
  production keys (`release_cache.rs:1-15, 165-205`).
- `interrupted-change` is a genuine power cut (`virsh destroy`) at three Recipe journal points
  with a rescue boot from install media; ab-held-back/ab-bad-boot-files/ab-unhealthy-other/
  ab-lock and the encrypted cells (wrong-passphrase retry, recovery key, DE-key slot checks)
  are thorough for their scope.
- Cold-fetch (published level) is forced-rerun (`mod.rs:621`), asserts empty caches and no
  overrides (`cold_fetch.rs:20-27`), and checks every part URL over HTTPS before installing;
  its 1.2 evidence includes the `backup` receipt, matching the shipped default set.
- The hardware waiver, where used, is recorded in the signed manifest with machines and
  reason, and the user-facing limits (`vm-only`, `hardware-unverified`, `ember-1.0-installer`)
  in `emberos-1.2.json:47-57` accurately describe the gaps they name. No material finding in
  the busybox-reproducible *build* logic itself (three-build byte-identity is properly
  enforced); the caveat is only about the unpublished-store fallback in EMBER-GATE-11.
