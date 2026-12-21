# EmberOS 1.2 serial 3 — Auditor 13: backup and restore

Scope: `recipes/backup.rhai` pins/provenance and default-set inclusion; restic
encryption/password handling; backup-disk mount steps; backup/restore/check
docs; A/B vs mutable and update persistence; `/home` vs `/etc`; backup during
updates; failure modes; restic version compatibility; repo security; test
coverage; release/docs claims. Date: 2026-12-21.

Method: read-only source/artifact inspection in
`/home/vince/Projects/lev-wt/final`, plus a scratch run in `/tmp/opencode`
using the restic 0.19.1 binary extracted from the released
`parts-server.tar.zst` CAS blob `b229a486…` (`restic version` =
0.19.1). No repository files were modified.

## Findings

### EMBER-BACKUP-1 — High — confirmed-by-code
**No backup system ships: no wrapper, schedule, status or reminders — only raw restic**

- Evidence: `recipes/backup.rhai:8-11` states the recipe “does not ship the
  `recbackup` wrapper … there is no recbackup program … and the recipe carries
  no schedule, autostart file, timer or periodic script”; `:72` `deps = []`;
  glibc path is FILES-only (`:98-104`), musl `build()` only copies the binary
  (`:106-115`). The design this claims to implement required much more:
  `docs/production-readiness-designs/27-user-data-backup.md:51-68` (`recbackup
  setup/now/status/restore/check/forget/agent`), `:136-153` (session agent and
  headless systemd timer / periodic script, off until enabled), `:214-222`
  (phase 1 = CLI + agent + recipe + docs + scenario). None exists (`rg
  recbackup|RESTIC_PASSWORD` over `recipes/`, `distro/`, `tools/`,
  `docs/content` returns only the recipe comment).
- Docs/release wording overstates what landed:
  `docs/website/src/releases/emberos-1.2.json:15` “The backup documentation
  gives the setup, daily command and restore steps”; recipe/index details
  (`recipes/backup.rhai:58`, `recipes/index.json:221`) repeat “the daily
  command”. The page itself (`docs/content/src/content/01-getting-started/10-backup.ts:72-73,90`)
  is a manual command to retype (with password prompt) every time; no
  timer/cron/systemd unit is offered anywhere on the page.
- Impact: on a headless server the operator/AI must SSH in, mount the disk and
  retype the password for every run, forever, with no “last backup 9 days ago”
  reminder and no status surface. The most likely failure mode — simply never
  running it — is silent, and the release carries no disclosed limit saying so
  (`emberos-1.2.json:47-57` limits list has no backup-manual limit). A binary
  in the default set is not a production backup system.
- Fix: ship the designed `recbackup` (or at minimum a systemd
  `recbackup@.timer`/`@.service` pair for Ember using a 0600 password file,
  plus a status/reminder line), or downgrade the claims in the recipe, index
  and release notes and add a disclosed `backup-manual-only` limit.

### EMBER-BACKUP-2 — High — confirmed-by-code
**Documented headless mount steps fail on the default A/B install; no unmount step**

- Evidence: for `desktop = "none"` (Ember) the page commands
  `sudo mkdir -p /mnt/backup && sudo mount LABEL=BACKUP /mnt/backup`
  (`10-backup.ts:57-60`). On A/B the booted root is read-only and locked:
  `testing/install-tests/test-scripts/test-installed-boot.sh:35` asserts root
  `ro`; `tools/recinit/templates/init_installed.template:415` mounts the root
  `ro`, and the only writable mounts added are `/var` (`:455`), `/run` and
  `/tmp` tmpfs (`:469-470`), the `/etc` overlay and the `/var/home` bind
  (`:466`). `/mnt` stays on the ro root and no `/mnt/backup` mountpoint ships
  (`rg "mnt/backup" distro/` = no matches), so `mkdir -p` fails with EROFS and
  plain `mount` (no `--mkdir`) then fails on the missing mountpoint. A/B is
  the default Ember layout (`emberos-1.2.json:36` “two A/B roots by default”).
- The same page never tells the user how to obtain the assumed disk: the text
  `10-backup.ts:64` requires “a filesystem that keeps owners, such as ext4,
  and the label BACKUP” but there is no partition/format/label step anywhere.
  On the desktop branch the mkdir/chown block is skipped entirely (`:49-50`
  `desktop ? [] : …`), leaving a root-owned ext4 top folder unwritable.
- After backing up, `:83` says only “Unplug the disk afterwards” — no
  `sync`/`umount`. Unplugging a mounted ext4 disk risks journal/filesystem
  damage and stale restic locks; the page has no `restic unlock`, disk-full,
  wrong-password or repository-locked troubleshooting at all.
- Impact: a user following the Ember docs verbatim on a default install cannot
  complete step 1; a user who improvises the mount can corrupt the only backup
  copy by unplugging as instructed.
- Fix: mount onto an existing directory (e.g. `sudo mount LABEL=BACKUP /mnt`)
  or a `/run/…` tmpfs path without creating a directory on the ro root;
  pre-create the mountpoint in the image if `/mnt/backup` is kept. Add
  format/label instructions with an explicit erase warning, put mkdir/chown
  in a command block for every profile, and end the flow with
  `sync && sudo umount …` before unplugging, plus lock/full/password recovery
  notes.

### EMBER-BACKUP-3 — Medium — confirmed-by-code + confirmed-by-artifact (scratch run)
**Docs backup command backs up its own restore destination (`~/Restored`)**

- Evidence: backup commands (`10-backup.ts:73,90`) exclude only
  `--exclude "$HOME/.cache"`; restore targets `"$HOME/Restored"` (`:104`).
  The design explicitly excluded `~/Restored` (`27-…md:119`). Empirical check
  with the artifact restic 0.19.1 (scratch symlink tree `home -> var/home`,
  docs-form backup/restore/backup): the second backup reported
  “Files: 1 new” and `restic ls latest` shows the snapshot now contains
  `…/alice/Restored/…/home/alice/Documents/file.txt` nested inside the home.
- Impact: every restore-then-backup cycle re-ingests the restored tree
  (deduplication bounds stored bytes, not traversal time or tree growth), and
  “restore latest” increasingly returns nested `Restored/Restored/…` trees.
- Fix: add `--exclude "$HOME/Restored"` to both documented backup commands
  (and consider Trash, as the design had), and tell users to delete `~/Restored`
  once copied back.

### EMBER-BACKUP-4 — Medium — confirmed-by-code
**`restic check` as documented does not verify the data; after-reinstall flow omits mount/password**

- Evidence: `10-backup.ts:104-105` restores then runs plain `restic check` as
  the verification step; `testing/hardware/checklist.md:72` likewise treats
  “`restic check` passes” as the hardware proof. The shipped binary’s own help:
  “By default, check verifies the structural consistency … To also verify the
  integrity of the actual backed-up data, use the --read-data or
  --read-data-subset flags” (`restic check --help` on the artifact binary).
  So the documented check can pass with unreadable/corrupt data packs.
- The “After a Reinstall” section (`10-backup.ts:119-128`) assumes the repo is
  already at `/mnt/backup/home-backup` but never repeats the (headless,
  non-automatic) mount, the folder ownership, or the password prompt on a
  fresh headless install — the commands fail with “repository does not exist”
  / permission errors until the earlier section is re-done.
- Only whole-home restore is documented; there is no single-file restore
  example, so recovering one deleted file means restoring the entire home.
- Fix: run `check` (ideally `--read-data-subset 5%` periodically, full for
  small repos) before relying on a restore; repeat mount + password steps in
  the reinstall section; add a single-file restore example
  (`restore <snapshot>:/home/<user>/<path> --target …`).

### EMBER-BACKUP-5 — Medium — confirmed-by-code
**Automated coverage proves almost none of the documented user flow; no backup scenario exists**

- Evidence: the only restic test is `test-installed-boot.sh:98-110`, and it is
  gated by an unrelated feature (`:89` `if [ -x /usr/bin/nmcli ]` — in
  base-flavour Ember cells NetworkManager is absent, so the restic checks are
  silently skipped; only the desktop-flavour cell exercises them). The test
  runs as root after root login (`:3`), not as the user the docs address;
  repo is in `/var/tmp` on the system disk (`:100`), not on a LABEL=BACKUP
  disk; password via `RESTIC_PASSWORD=test-only` env (`:103-105`), not the
  interactive prompt; `--no-cache` (docs use the cache); backs up a one-line
  file in `$d/src`, not `$HOME` through the `/home -> var/home` symlink, and
  without any of the documented flags (`--exclude-caches`,
  `--one-file-system`, `--exclude ~/.cache`). It asserts only file content
  via `find`/`cat` (`:106-108`): no `check`, no second snapshot,
  deleted-file recovery, wrong password, stale lock, disk-full, unmount,
  second user, cross-username restore, or restore-after-update/reinstall.
- `testing/gate.toml` has no backup cell (`:44-46` is only the generic
  test-installed-boot cell; release cells `:73-85` cover update but never
  touch a restic repo — `rg restic testing/install-tests/test-scripts/`
  matches only the one roundtrip above). The designed scenario
  (`27-…md:250-263`: second root-owned ext4 BACKUP disk, fail-before on
  permissions, second user bob, SIGKILL mid-backup, reinstall-and-restore as
  a new user, timer enable) was not built. The real-hardware item
  (`checklist.md:72`) remains unrecorded under the disclosed
  `--allow-missing-hardware` publication.
- Despite this, `emberos-1.2.json:24` claims 1.2 “adds automated coverage for
  all of [recmcp, web console, backup and updates]” and `:18` claims tested
  updates keep `/home` — the gate reports behind the release (release-level
  `20261221T092554Z-…`, published `20261221T123018Z-…`) show backup only as a
  receipt-presence check (`cold-fetch` cells) plus the generic
  test-installed-boot pass detail. Defects EMBER-BACKUP-2/3/4 are exactly the
  class this coverage cannot catch.
- Fix: add a `backup` scenario (adapted from design 27 to raw restic) run on
  Ember A/B + mutable: second disk labelled BACKUP, non-root user following
  the docs verbatim, init/backup ×2 with a deletion, single-file and whole
  restore, `check --read-data`, forget/prune, kill/unplug lock recovery,
  restore after an update with the repo attached, and restore after reinstall
  under a different username. Drop the nmcli gate around the restic checks.

### EMBER-BACKUP-6 — Medium — confirmed-by-code
**Backup covers only the caller’s home; Ember-critical `/etc`/`/var` state has no documented backup path**

- Evidence: `10-backup.ts:21` correctly says a backup “does not hold other
  people's homes, and it does not hold the computer's own settings (networks,
  printers, accounts): note those separately”. For headless Ember the
  excluded set is the server itself: account/password databases and service
  configuration in the shared `/etc` overlay (`/var/lib/recab/etc/upper` on
  A/B — `test-installed-boot.sh:37-38`), NetworkManager connections, sshd
  host keys (`/etc/ssh`), firewalld zones, `/var/roothome`, and service data
  under `/var/lib` (none of it in any user’s home). The design deferred
  system-settings backup to a later phase (`27-…md:205-208,277` D8) and no
  substitute checklist shipped; release notes stress only that `/etc` survives
  an *update* (`emberos-1.2.json:43`), which does nothing for the disk-failure
  / reinstall cases the backup page is about (`10-backup.ts:14,119`).
- Impact: an operator who backs up “home” per the docs and reinstalls loses
  SSH host identity (clients will refuse/warn), network and firewall config,
  and local accounts, with no list of what to note or copy first.
- Fix: add a disclosed limit and an Ember-specific checklist of `/etc` paths
  (and `/var/roothome`) to copy — ideally a separate root-run restic repo —
  in the backup page and release limits.

### EMBER-BACKUP-7 — Medium — confirmed-by-code
**Password handling forces interactive typing on every run; no strength, file, or second-key guidance**

- Evidence: every documented command relies on restic’s interactive prompt
  (`10-backup.ts:72,73,90,104-105,110,126-127`). The page’s only password
  advice is `:79` “Write it down or store it in a password manager” and a
  closing link (`:162`) noting restic docs cover “passwords in files”. There
  is no passphrase-length guidance (the repo on a stolen USB disk is
  offline-brute-forceable), no documented `RESTIC_PASSWORD_FILE` (0600, kept
  outside the backed-up home) pattern for scheduled/agent use, no warning
  against `RESTIC_PASSWORD=…` on the command line (visible in shell history
  and `/proc`), and no `restic key add` guidance for a second admin — on an
  OS whose docs say it is “built to be run by your AI” over SSH
  (`docs/content/src/content/04-architecture/05-emberos.ts:10`), where an
  agent cannot answer an interactive prompt.
- Impact: operators either skip automation (see EMBER-BACKUP-1), embed the
  password in env/history, or share one weak password across admins.
- Fix: document a generated multi-word passphrase, a 0600 password-file
  location outside `$HOME`, `key add` for a second administrator, and an
  explicit “never put the password in the command line” warning.

### EMBER-BACKUP-8 — Low — confirmed-by-code
**SFTP/cloud claims exceed the shipped docs and default set**

- Evidence: recipe/index details promise backups “on an SFTP server, or in
  cloud storage through rclone” (`recipes/backup.rhai:58`); release notes
  promise snapshots “to a separate disk, another folder or an SFTP server”
  (`emberos-1.2.json:15`). The docs page covers only a locally mounted folder
  (`10-backup.ts:64-73`); `rclone` appears solely as the *unencrypted sync*
  stop-gap (`:144-150`, user-installed), and the `backup` recipe depends on
  nothing (`recipes/backup.rhai:72` `deps = []`), so rclone is not in the
  default server set either.
- Impact: capability is true of the binary, but a user following the shipped
  material cannot set up an SFTP/rclone repository; the only rclone guidance
  given produces a plaintext copy of the home (including `~/.ssh`) on a
  removable disk, on the same page as the encrypted method.
- Fix: either document `sftp:`/`rclone:` repo creation (including installing
  rclone) or narrow the recipe/release claims to local disk/folder; move the
  rclone-sync fallback behind a clearer unencrypted warning.

### EMBER-BACKUP-9 — Low — confirmed-by-code / needs-runtime
**Version pins are hand-moved with no cross-version or post-update repo test; glibc comment understates requirements**

- Evidence: Ember/glibc pins Fedora `restic-0.19.1-1.fc45` while musl pins
  Alpine `0.20.0-r0` (`recipes/backup.rhai:78-86`); the claim “both write
  format 2, so a disk written on one OS reads on the other” (`:33-35`) is
  asserted only in a comment — the gate’s single roundtrip is same-version,
  same-machine (EMBER-BACKUP-5). Similarly, no test creates a repo under one
  serial’s restic and reads it after `recab update`/`recupdate apply` replaces
  the binary. The frozen-tree assumption (`:19-23`, “from the frozen
  releases/45 tree”) is the same class of upstream-URL risk the release’s own
  `dead-pin-workaround` limit describes for other groups
  (`docs/website/src/releases/limits.json:321-331`); the artifact’s
  `SOURCES.txt:22` mirror entry mitigates release-part installs but catalog
  installs on old systems were not exercised for this recipe.
- Minor inaccuracy: the comment (`:20-22`) says the binary needs “only libc
  and libresolv (GLIBC_2.34 at most)”; `rpm -qp --requires` on the artifact
  RPM also shows `GLIBC_ABI_DT_RELR`, which Rocky 10.3’s glibc 2.39 satisfies
  but the comment omits.
- Fix: add a cross-version fixture test (0.20.0-created repo read by 0.19.1
  binary and vice versa) and a read-after-update step to the backup scenario;
  correct the DT_RELR note.

### EMBER-BACKUP-10 — Low — confirmed-by-code
**Backup/update ordering traps on A/B; no “finish and unmount before updating” guidance**

- Evidence: release notes tell 1.1 users to `recipe --system install backup`
  (`emberos-1.2.json:15`), and on A/B that writes into the *other* root
  (`10-backup.ts:36` correctly requires `recab boot-other` + restart). A user
  who installs backup and then immediately runs `recab update` from the old
  root has the other root re-copied from the booted root, discarding the
  just-installed backup/receipt before the “Back up /home first” step
  (`emberos-1.2.json:40`). Neither the updating page nor the release notes
  state the safe order (boot-other first, or back up from the updated root),
  nor “complete the backup and unmount the disk before `recupdate apply`” on
  mutable installs, where the update replaces `/usr/bin/restic` in place.
- Fix: state the ordering explicitly in the release notes’ updating list and
  add a finish-and-unmount step before updates on both modes.

## Verified correct

- Ember default server set genuinely includes `backup`:
  `distro/variants/ember/distro.toml:180-190`; artifact `parts-server.tar.zst`
  contains CAS blob `b229a486…fd447`, byte-identical SHA-256 to the recipe pin
  (`recipes/backup.rhai:79`), and `SOURCES.txt:22` records the mirror URL and
  the same hash. Published-level gate `cold-fetch` cells pass on both modes
  with the `backup` receipt present.
- Provenance is hash-pinned end to end (not `latest()`): SHA-256 in the recipe
  for the Fedora RPM (`:79`), Alpine APK (`:86`) and musl licence (`:93`);
  extracted artifact RPM is `restic-0.19.1-1.fc45.x86_64`, requires only
  libc/libresolv (plus the DT_RELR ABI noted above), installs
  `/usr/bin/restic` mode 0755 with no setuid bits.
- Repository format: a repo created with the artifact binary reports
  `"version": 2` in its config, matching the recipe comment (`:33-35`) for the
  glibc build.
- `$HOME` path handling in docs is correct: in a scratch tree with
  `home -> var/home`, restic 0.19.1 records the snapshot path as given
  (`/…/home/alice`, not resolved to `/var/home/alice`), so the documented
  restore landing `~/Restored/home/alice/…` (`10-backup.ts:110`) is accurate,
  including the changed-username case (`:119`).
- Repo local permissions: `restic init` creates the repository directory
  0700 and config 0400 (verified on the scratch repo), so other local users
  cannot read a same-disk repo to brute-force it.
- Docs honestly state the main limits that do exist: same-disk backup does not
  survive disk failure (`10-backup.ts:21`), password loss is total (`:79,162`),
  system settings are excluded (`:21`), open databases may be stored
  half-written (`:160-161`), and A/B `recipe --system install` lands in the
  other root requiring `recab boot-other` (`:36`). Incremental behaviour
  (“later backups copy only what changed”, `:83`) matches restic’s parent-
  snapshot/dedup behaviour observed in the scratch run.
- The one automated roundtrip does pass in the release-level gate
  (`test-installed-boot` cells: ab/base, mutable/base, ab/desktop for ember),
  and the hardware checklist does contain the right real-disk item
  (`testing/hardware/checklist.md:72`) — it is simply unrecorded under the
  disclosed missing-hardware publication.
