# Review — Area 13: Backup and restore (EMBER-BACKUP-1…10)

Reviewer: DeepSeek V4.1 Flash 1214 (reviewer 13). Date: 2026-12-21.
Reviewed: `/tmp/opencode/ember-audit/13-backup-restore.md` and the consolidated
`docs/production-readiness-audit-emberos-2026-12-21.md` at `71d8ea57`, against
checkout `/home/vince/Projects/lev-wt/final` (source `c0f734b9`) and the
published release artifacts. Read-only; no repository files modified.

## Verdict summary

| Verdict | Count | Findings |
|---|---|---|
| Confirmed (facts and stated evidence) | 7 | BACKUP-2, -3, -4, -5, -8, -9, -10 |
| Confirmed facts but severity overstated | 3 | BACKUP-1, -6, -7 |
| Wrong / refuted | 0 | — |
| Unverifiable | 0 | (one non-material artifact detail in BACKUP-9 not re-extracted) |
| Duplicate (fully) | 0 | (partial overlaps listed below: BACKUP-5↔EMBER-GATE-8, BACKUP-1↔EMBER-DOCS-12, BACKUP-3/4/6↔EMBER-CHAIN-9) |

The consolidated report's backup section, highest-priority item 7, Medium
theme bullets and Appendix rows reproduce the raw findings accurately. No
misread code or fabricated evidence found. Minor wording and severity issues
below.

## Corrections table

| Finding ID | Audit claim / severity | Verdict | Evidence | Suggested correction |
|---|---|---|---|---|
| EMBER-BACKUP-1 | High: no wrapper/timer/status/reminders; recipe/index/release wording overstates | Overstated severity | `recipes/backup.rhai:8-11` verbatim confirms no recbackup, schedule, autostart or timer; `:58`, `recipes/index.json:221`, `emberos-1.2.json:15` confirmed; `rg recbackup\|RESTIC_PASSWORD` over `recipes/ distro/ tools/ docs/content` matches only the recipe comment. Docs page (`10-backup.ts:72-73,90`) is manual only. However `emberos-1.2.json:15` “gives the setup, daily command and restore steps” does not explicitly promise a scheduler, and limits at `:47-57` have no backup-manual entry. | Keep the product/design gap (design 27 phase 1 included CLI+agent+timer) but downgrade High→Medium, or say plainly it is an undisclosed product-scope gap rather than a false release claim. The “daily command” wording is ambiguous, not clearly false. Overlaps EMBER-DOCS-12. |
| EMBER-BACKUP-2 | High: headless `mkdir -p /mnt/backup` fails on ro A/B root; no format/label step; no unmount | Confirmed | `10-backup.ts:58-59` commands verified; `init_installed.template:415` mounts root `ro`, only `/var` (`:455`), `/run` and `/tmp` (`:469-470`) and `/home` bind (`:466`) are writable; `/mnt` has no tmpfs and no `/mnt/backup` in `distro/`; `test-installed-boot.sh:35` asserts root `ro`; no format/label instructions; `:83` says “Unplug the disk” with no sync/umount. Ember `distro.toml:38` has `desktop = "none"`, so `BACKUP=/mnt/backup`. | Confirmed; High is defensible because the documented first step fails on the default layout and unplugging a mounted ext4 risks corruption (Medium is also defensible). Drop the desktop-branch subclaim as evidence for Ember (see raw-report issues). |
| EMBER-BACKUP-3 | Medium: backup includes `~/Restored`; next backup re-ingests it | Confirmed | Backup commands `10-backup.ts:73,90` exclude only `$HOME/.cache`; restore target `:104` is `$HOME/Restored`; design `27-…md` excludes `~/Restored`. Scratch-run evidence is consistent with restic semantics (no exclude for Restored, dedup only bounds bytes). | No change; optionally note Trash is also unexcluded as the design had. |
| EMBER-BACKUP-4 | Medium: `restic check` structural only; reinstall flow omits mount/password; no single-file restore | Confirmed (one overstatement) | `10-backup.ts:104-105` runs plain `restic check`; `checklist.md:72` relies on it. Restic 0.19.1 help requires `--read-data`/`--read-data-subset` to verify data. Reinstall commands `:126-127` use `/mnt/backup` without repeating headless mount; only whole-home restore is shown. Password prompt is NOT omitted in practice — restic prompts automatically on the shown commands. | Confirmed at Medium. Strike “password” from the omission claim; keep mount and single-file/older-snapshot restore omissions. |
| EMBER-BACKUP-5 | Medium: coverage proves almost none of documented flow; no backup scenario; release claims coverage | Confirmed; partial duplicate | `test-installed-boot.sh:89` gates the restic checks on `/usr/bin/nmcli`; `:98-110` is a root `/var/tmp` roundtrip with `RESTIC_PASSWORD=test-only` and `--no-cache`, asserts file content only. `gate.toml` has no backup cell; release/published reports show only cold-fetch receipt presence and generic `test-installed-boot` pass details. `emberos-1.2.json:24` claims coverage. | Confirmed. Note duplication with EMBER-GATE-8 (same claim outrunning tests) and part of EMBER-DOCS-12/CHAIN-9; do not count as independent Mediums. |
| EMBER-BACKUP-6 | Medium: home-only backup; `/etc`/`/var` server state no documented path | Overstated severity | `10-backup.ts:21` explicitly discloses “does not hold the computer's own settings … note those separately”; design `27-…md` D8 defers system-settings backup; release notes say home folder. `/var/lib/recab/etc/upper`, `/var/roothome`, `/etc/ssh` etc. genuinely unbacked; no checklist. | Facts confirmed, but this is a disclosed design-deferred limit, not a hidden defect. Downgrade Medium→Low (or Low-Medium) and frame as missing Ember-specific checklist/recovery advice. |
| EMBER-BACKUP-7 | Medium: interactive typing every run; no strength/file/second-key guidance | Overstated severity | Every command `10-backup.ts:72-73,90,104-105,126-127` relies on interactive prompt; only advice `:79` and closing link `:162` (“no reset and no second key”, restic docs cover passwords in files). No passphrase length, `RESTIC_PASSWORD_FILE`, env-warning, or `restic key add` guidance. | Confirmed as documentation/UX gap; downgrade Medium→Low. Overlaps BACKUP-1 (automation impossible without password file) and BACKUP-4. |
| EMBER-BACKUP-8 | Low: SFTP/cloud claims exceed docs and default set | Confirmed | `backup.rhai:58`, `index.json:221`, `emberos-1.2.json:15` promise SFTP/rclone; `10-backup.ts:64-73` is local disk only; rclone is only the unencrypted 1.0 stop-gap `:141-150` and `recipe backup` `deps = []`; rclone recipe exists separately. | Low correct. |
| EMBER-BACKUP-9 | Low: pins hand-moved; no cross-version/post-update test; glibc comment omits DT_RELR | Confirmed (minor duplicate/nit) | Pins `backup.rhai:78-86` match Fedora 0.19.1 / Alpine 0.20.0; format-2 cross-read claim `:33-35` only a comment; test is same-version same-machine. `SOURCES.txt:22` has the mirror URL and hash; artifact CAS blob `sha256/b229a486…` hashes to the pin and is an RPM `restic-0.19.1-1.fc45`. DT_RELR detail not re-extracted (non-material; base glibc 2.39 satisfies it). | Low correct. Testing half overlaps BACKUP-5; the DT_RELR remark is a comment nit, not a defect. |
| EMBER-BACKUP-10 | Low: A/B install-then-update ordering trap; no finish/unmount before update | Confirmed | `recab/src/update.rs:18-20` states step 2 `copy` replaces the other root with a copy of the booted root, so installing backup into the other root (`10-backup.ts:36`) then running `recab update` without `boot-other` discards it. Release notes `:40` already say “Back up /home first” before updating; mutable update replaces `/usr/bin/restic`. | Low correct. Note the release notes' own ordering already mitigates the common case; trap is specifically install-backup-then-update-without-reboot. |

## Raw-report issues (do not repeat as established)

- **Desktop-branch claim in BACKUP-2**: “the mkdir/chown block is skipped … leaving
  a root-owned ext4 top folder unwritable.” EmberOS has `desktop = "none"`; the
  desktop branch is for LevitateOS/AcornOS. Whether udisks2 mounts the ext4 top
  folder root-owned is environment-dependent and was not tested. Do not use it
  as Ember evidence.
- **“release wording overstates” in BACKUP-1**: “gives the setup, daily command
  and restore steps” can be read as a manual daily command, which is literally
  what the page gives. The recipe comment itself discloses no scheduler. Keep
  the design-incompleteness point, weaken the “overstated claim” framing.
- **BACKUP-4 “omits password prompt”**: restic prompts automatically on these
  commands; only the mount step (and folder ownership/UID on a changed account)
  is genuinely missing.
- **BACKUP-7 “no … second-key guidance”** should be phrased as no `restic key
  add` instructions; the page does say “there is no reset and no second key”.
- **BACKUP-9 DT_RELR**: a real RPM dependency marker, but satisfied by the base
  glibc and only a comment nit; do not imply a compatibility problem.

## Missed findings in this area

1. **Low — No remount step for later headless backups after reboot/unplug.**
   `10-backup.ts:58-59` mounts once inside the first-backup flow; the “Back up
   again” (`:89-92`) and “After a Reinstall” (`:126-127`) blocks reuse
   `/mnt/backup` with no `mount LABEL=BACKUP` and no fstab entry. After the
   documented “Unplug the disk” (`:83`) or any reboot, every later backup fails
   with “repository does not exist” until the user remembers the earlier
   mount. Related to BACKUP-2/4 but distinct for routine runs.
2. **Low — Repeated restores into `~/Restored` without `--delete` leave stale
   files.** `restic restore` does not remove files present in the target that
   are absent from the snapshot; restoring `latest` into an existing
   `~/Restored` (after an earlier restore or later snapshot) can mix snapshots
   and resurrect deleted files that the user then copies back. The page offers
   neither a clean target (`rm -rf ~/Restored` / dated directory) nor a
   single-file restore; design 27 used `~/Restored/<snapshot date>`.
3. **Low — rclone fallback shares the broken headless mount path and adds
   plaintext copies of `~/Restored`/`~/.ssh`.** The 1.0 stop-gap (`:141-150`)
   uses the same `BACKUP=/mnt/backup` (EROFS on A/B, no unmount/sync, no
   remount) and syncs the whole home, including the encrypted method's
   `~/Restored` tree and private keys, with no `--one-file-system`. Partly
   covered by BACKUP-2/8; worth naming explicitly in the page's warning.

## Verified-correct highlights

- **Default set and provenance:** `distro/variants/ember/distro.toml:180-190`
  lists `backup`; `parts-server.tar.zst` contains CAS blob
  `sha256/b229a486…fd447`, which hashes to the recipe pin
  (`backup.rhai:79`) and is `restic-0.19.1-1.fc45`; `SOURCES.txt:22` records
  the same hash and mirror URL. Recipe comment and index details match the
  raw quotes (`index.json:221`).
- **Read-only A/B root:** template lines `:415`, `:455`, `:466`, `:469-470` and
  `test-installed-boot.sh:35` confirm `/mnt/backup` creation fails on Ember's
  default A/B layout.
- **Coverage:** the only restic test is the `nmcli`-gated root `/var/tmp`
  roundtrip (`test-installed-boot.sh:89,98-110`); `gate.toml` has no backup
  scenario/cell; release/published reports show only receipt presence and a
  generic `test-installed-boot` pass.
- **Release limits:** `emberos-1.2.json:47-57` has no manual-backup limit;
  `limits.json` `backup-unavailable` (`fixed_in.emberos = "1.2"`) applies only
  to 1.1.
- **Disclosed docs limits:** same-disk risk, password total loss / no second
  key, system settings excluded, half-written open databases and A/B other-root
  install are all honestly stated in `10-backup.ts`.
- **Ordering:** `tools/recab/src/update.rs:18-20` confirms `update` step 2
  copies the booted root over the other root, validating BACKUP-10.
- **Consolidated audit:** Section 6, highest-priority item 7, Medium theme
  bullets and all 10 Appendix rows agree with the raw report; no section
  contradiction or fabricated citation found.
