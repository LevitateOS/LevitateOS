# User data backup

Findings covered: X-02 (medium).

Design only. Nothing here was built, booted or run.

## Problem

What the code does today:

- Home folders live on `/var`. The image's `/home` is a symlink to `var/home` (`distro/builder/os-recipes/installed-system.rhai:335-346`). recsetup creates `/var/home` on the target (`tools/recstrap/src/bin/recsetup/plan.rs:167-180`). On A/B installs `/var` is the shared STATE partition (`tools/recpart/src/policy.rs:12`, `:46`, `:60`; template `:87-92`). The installed initramfs mounts it read-write, creates `var/home` and binds `/var/roothome` to `/root` (`tools/recinit/templates/init_installed.template:166-183`). On mutable installs `/var/home` is on the one root.
- The A/B scheme protects the system, not the data. `recab copy` and `recab update` replace the other root and never touch `/var` (`tools/recab/src/update.rs:1-20`; topic 01 keeps it that way). Rolling back to the previous root keeps the current `/var`. So a deleted file, a failed disk, a bad app migration of `~/.config`, or ransomware in the user's account all hit the only copy.
- Every filesystem recpart makes is ext4, vfat or swap (`tools/recpart/src/types.rs:71-97`). There is no btrfs, no LVM and no snapshot facility of any kind.
- No backup program ships in either image or in the desktop default set (`distro/variants/levitate/distro.toml:206-213`; same list shape for AcornOS). The base locks have no restic, borg or rsync.
- A reinstall erases the data. "Erase the disk" formats STATE. The partition editor refuses to keep a STATE or root partition (`tools/recpart/src/manual.rs:656-663`). The installer lists disks but shows nothing about what is on them (`tools/recpart/src/preflight.rs:451-469`). Recipe's own refusal text for a pre-release root already tells users to reinstall "with a backup" (`tools/recipe/src/bin/recipe/release_route.rs:299`), but nothing provides one.
- The known-gaps list already records this (`docs/daily-driver-audit.md:209-211`).

Corrections to the audit:

- "No backup tool ships" is true for the images. But the Recipe catalog has an `rclone` recipe (`recipes/rclone.rhai`, a static binary, so it runs on both OSes). It syncs files; it is not a versioned backup. It is still usable today as a stop-gap (see Installed 1.0 systems).
- A `home` partition role exists (`policy.rs:47`, `:61`), and the editor's keep-refusal at `manual.rs:657` does not list it. So a user could, in theory, keep a separate home partition across a reinstall. On A/B the image's `/home` is a symlink to `var/home` and the initramfs binds only when `/home` is not a link (`init_installed.template:180-182`). Whether a `home` partition works at all on A/B was never tested. This design does not rely on it.

## Constraints and prior decisions

- Recipe is the package manager. The backup program arrives as a Recipe recipe, not an app store or Flatpak.
- No feature calls an AI model. Failure text gives facts and the next command.
- AcornOS is musl and small. Anything shipped must be a static binary or built for musl. No glibc-only program.
- LevitateOS 1.0 and AcornOS 1.0 are installed. Say how each part reaches them.
- `recipe --system apply-release` reinstalls only the groups the root's receipt already holds (`tools/recipe/src/bin/recipe/release_route.rs:14-17`, loop `:398-425`). A recipe newly added to `[desktop] recipes` does not reach an updated 1.0 system by itself. A new dependency of a held group probably does (`seen.extend(w.expects...)` at `:421` suggests the dependency closure is written), but that was never run.
- Gates have an override. Text names what happened and the way forward.
- CI runs quick checks only. Proof comes from local install-tests scenarios.
- recab and its two desktop apps ship outside `base.tar.zst` and outside every group recipe. The installer copies `recab-gui` from recsetup's A/B-only tree into the target (`distro/contract/src/schema.rs:285-295`; `recipes/rec-apps.rhai:4-11` leaves it out), and the Updater from the mutable-only tree. `apply-release` replaces only the `base` entry and the held groups (`docs/release-engineering.md:261-266`). So nothing in a release update changes `recab` or `recab-gui` on a 1.0 system. This design therefore puts nothing that 1.0 systems need into recab or its app.
- Topic 01 puts the shared `/etc` upper directory on `/var/lib/recab/etc/upper`. After it lands, `/var` holds the computer's settings too, which matters for a later system-settings backup.

## Options considered

1. **Switch STATE (or a new home partition) to btrfs and take snapshots.** Gives instant local snapshots. Rejected for 1.x. recpart, recinit (`init_installed.template:166-170` checks for ext4 and runs `e2fsck`), recstrap and recab all assume ext4. It needs btrfs-progs on both OSes and a reinstall for every 1.0 system. A snapshot on the same disk also does not survive a disk failure or a reinstall, which are the main losses here.
2. **LVM thin snapshots.** Same reinstall problem, more boot code, same single-disk weakness. Rejected.
3. **Ship rsync and document `rsync -a ~ /media/disk`.** Simple, but not versioned. A deletion or encryption by malware is copied to the backup on the next run. No integrity check. Rejected as the main answer.
4. **Borg.** Good dedup and encryption, but Python. On AcornOS it means Python plus C extensions built for musl. Rejected for size and build cost.
5. **Kopia.** Static Go binary, like restic. Fewer distributions document it and its repository format changed more over time. Not chosen; restic is the more conservative pick (see D1).
6. **KDE's Kup or Déjà Dup.** Desktop-specific (Plasma only, or GTK), and they wrap the same engines. AcornOS runs LXQt. Rejected; one tool must serve both desktops and headless systems.
7. **A hook in `recab update` that blocks until a backup exists.** Updates do not touch `/var`, so a blocking hook protects little and adds a gate. Rejected. The update screens show the backup age instead (soft, no block).

## Design

### Engine: restic

restic is one static Go binary (upstream `linux_amd64` release, no cgo), so the same file runs on glibc and musl. It gives versioned, deduplicated, encrypted snapshots, crash-safe writes (the snapshot record is written last), integrity checks, and local-folder, SFTP and rclone targets. Licence BSD-2-Clause. The repository format is documented, so a user can restore with plain restic from any Linux system.

### Front end: `recbackup`

A small Rust program, built as a static musl binary like the other rec tools. It holds no backup logic of its own. It chooses paths, finds the target, runs restic, records status and tells the user. It runs as the user, for that user's home. It never needs root.

Commands:

| Command | What it does |
|---|---|
| `recbackup setup --to TARGET [--every 1d] [--password-file F \| --no-password]` | Creates a new repository at TARGET, writes the config, enables the schedule, runs the first backup. |
| `recbackup attach --to TARGET` | Uses an existing repository (after a reinstall or on a second login). Asks for its password. |
| `recbackup now [--json]` | Backs up now. |
| `recbackup status [--json]` | Last success, last attempt, last error, target present or not, next run. |
| `recbackup list [--json]` | Snapshots, newest first. |
| `recbackup restore [SNAPSHOT] [PATH...] [--to DIR] [--in-place]` | Restores. Default SNAPSHOT is `latest`, default PATH is the whole home, default DIR is `~/Restored/<snapshot date>`. `--in-place` writes over the live files and is never the default. |
| `recbackup check [--read-data PERCENT]` | Runs `restic check`; with a percentage it also reads that share of the data. |
| `recbackup forget` | Applies the keep policy now and prunes. |
| `recbackup off` | Stops the schedule. Keeps the config and the repository. |
| `recbackup agent` | The background job (started by autostart, see below). |

TARGET forms:

- `disk:LABEL` or `disk:UUID=...`: a removable disk, found in `/dev/disk/by-uuid`. setup records the UUID. If the disk is not mounted, `recbackup` mounts it with `udisksctl mount -b ... --no-user-interaction` and unmounts it afterwards. udisks2 ships on both desktops (`recipes/plasma.rhai:53`, `recipes/lxqt.rhai:47`). Any filesystem the kernel can write works, including exFAT. See "A disk the user cannot write to" below.
- `/some/path`: any folder. If it is on the same disk as `/var`, setup prints: "This backup is on the same disk as your files. It protects against deleted or changed files, not against a failed disk or a reinstall." It is allowed (D5). "Same disk" means the same parent disk, not the same filesystem. On A/B a folder on the root partition has a different `st_dev` from `/var` yet sits on the same disk. recbackup finds each filesystem's device from `/proc/self/mountinfo` (major:minor), follows `/sys/dev/block/M:m` to its parent disk, and through `slaves/` for device-mapper (topic 13's encrypted STATE), then compares the disks.
- `sftp:user@host:/path`: restic's SFTP backend, using the system `ssh`. Both bases ship an ssh client (`distro/variants/levitate/distro.toml:135-137`, `distro/variants/acorn/distro.toml:119-120`). setup still checks for `ssh` in `PATH` and, if it is missing, says: "sftp targets need the ssh program, which the base system normally has and this one lacks. Use a disk or rclone target instead."
- `rclone:remote:path`: needs the `rclone` recipe; setup says so if it is missing.

### Layout on the target

```
<target>/LevitateOS-backups/README.txt          plain text: what this is, how to restore with plain restic
<target>/LevitateOS-backups/<hostname>-<user>/  one restic repository per user and computer
```

AcornOS uses `AcornOS-backups`. `LevitateOS-backups` is mode 1777 (sticky, like `/tmp`), so every user of the computer can add a folder and no user can delete another's. Each `<hostname>-<user>` folder is mode 0700 and owned by its user. This lets `attach` list what it finds: "Found 2 backups on disk BACKUP: levitate-alice (last 2026-12-01), levitate-bob (last 2026-11-20). Pick one with `recbackup attach --to disk:BACKUP --repo levitate-alice`."

### A disk the user cannot write to

recbackup runs as the user and never needs root. A vfat or exFAT disk is mounted by udisks with the user's uid, so it is writable. A freshly made ext4 disk is not: its top folder is owned by root, mode 0755. Setup handles this in order:

1. If `<mount>/LevitateOS-backups` exists and is writable (or 1777), use it.
2. If the top folder is writable, create `LevitateOS-backups` with mode 1777.
3. Otherwise refuse, exit 15, with: "Disk BACKUP is ext4 and owned by root, so you cannot write to it. Either let recbackup format it for you (this erases the disk): `recbackup setup --to disk:BACKUP --format`. Or keep its contents and make the backup folder once as root: `sudo install -d -m 1777 /run/media/alice/BACKUP/LevitateOS-backups`." Both are the override.

`--format` (and the GUI's "Format this disk for backups" button, phase 2) calls udisks `Format` with type ext4, the label the user chose and the `take-ownership` option, so the new filesystem's top folder belongs to the user. udisks asks for a password through polkit if its policy wants one; both desktops run a polkit agent (`recipes/plasma.rhai:52`, `recipes/lxqt.rhai:30`). setup lists what is on the disk (used size, top folder names) and asks for "yes" first. Without a desktop, `--format` needs `udisksctl` and an active session, or the root command above.

### Files on the computer

```
~/.config/recbackup/config.toml      target, schedule, keep policy, excludes
~/.config/recbackup/password         0600, the repository password (absent with --no-password)
~/.local/state/recbackup/status.json last_success, last_attempt, last_error, snapshot, bytes_added
~/.local/state/recbackup/log         restic's output of the last 10 runs
/etc/xdg/autostart/recbackup-agent.desktop   installed by the recipe; the agent exits at once without a config
```

Example `config.toml`:

```toml
target = "disk:UUID=7c1e-..."
repo = "levitate-alice"
source = "/var/home/alice"   # the real path of the home, written by setup
every = "1d"            # back up when the last success is older than this
remind_after = "7d"     # notify when no success for this long
[keep]
daily = 7
weekly = 4
monthly = 12
[paths]
exclude = ["~/.cache", "~/.local/share/Trash", "~/.local/share/Steam/steamapps", "~/Restored"]
```

recbackup backs up the real path of the home (`/var/home/alice`, not the `/home` symlink path), and records it as `source`. Every restore uses restic's subfolder form `<snapshot>:<source>`, so the files land under the target folder without the `/var/home/alice` prefix, whatever the user is called on the new system.

restic also gets `--exclude-caches` (skips folders with `CACHEDIR.TAG`) and `--one-file-system` (does not walk into other mounts in the home). Restic's own cache is in `~/.cache/restic`, which is excluded.

### Password

restic always encrypts, so the password is the key to the backup. The copy in `~/.config/recbackup/password` is inside the home it backs up, so after a disk loss it is gone too. At setup `recbackup` therefore:

1. Uses the password the user gives (`--password-file`, or typed twice), or generates a passphrase of six words.
2. Prints it once with: "Write this down or store it in a password manager. Without it this backup cannot be read. It is also saved in ~/.config/recbackup/password for automatic backups."
3. Writes `~/recbackup-recovery.txt` (target, repository name, the restore commands, no password) and tells the user to print it or keep it elsewhere.

`--no-password` passes restic's `--insecure-no-password`. Setup then warns that anyone with the disk can read every file. This is the user's choice (D3).

### Schedule: one session agent on both OSes

`recbackup agent` starts with the desktop session through the autostart file, on Plasma and LXQt alike. It is the same mechanism recupdate uses for its notice (`tools/recupdate/dist/recupdate-notify.desktop`, installed by `distro/builder/os-recipes/install-tools.rhai:176`). No systemd user units and no per-user crontabs, so both inits behave the same.

The agent:

1. Waits 10 minutes after login, then checks every hour.
2. Runs a backup when the last success is older than `every`, the target is reachable, and the machine is on AC power or above 20% battery (read from `/sys/class/power_supply`).
3. Sets its own priority with the `setpriority` (nice 19) and `ioprio_set` (idle class) system calls before it starts restic. The child inherits both. No `nice` or `ionice` program is needed; `ionice` is an optional busybox applet on AcornOS.
4. Runs `forget --prune` once a week and `check --read-data 2%` once a month, after a backup.
5. Holds a lock file in `$XDG_RUNTIME_DIR` so two sessions of the same user do not run twice.

Headless systems have no session. The `backup` recipe ships both inits' files, off until root turns them on:

- LevitateOS (systemd, no cron daemon): `recbackup@.service` (`User=%i`, runs `recbackup now`) and `recbackup@.timer` (daily, `Persistent=true`, random delay 1 h) in `/usr/lib/systemd/system`. A system unit, so no `loginctl enable-linger` is needed. Root turns it on with `systemctl enable --now recbackup@alice.timer`.
- AcornOS (OpenRC): `/etc/periodic/daily/recbackup`, the same shape as `recupdate-notice.periodic` (`tools/recupdate/dist/recupdate-notice.periodic`). BusyBox crond already runs `/etc/periodic` on installed AcornOS (`distro/builder/os-recipes/installed-system.rhai:91-97`). The script runs `su -s /bin/sh USER -c 'recbackup now'` for each user named in `/etc/recbackup/headless-users`, which is empty by default. Root adds a name to turn it on.

Each file is inert on the other OS: there is no crond on LevitateOS and no systemd on AcornOS. `recbackup setup` without a session prints the one root line for this OS. Status and reminders work the same.

### Messages and failures

Success is silent, except a single notification after the first backup ("First backup done: 14.2 GB on disk BACKUP. Later backups copy only changes.").

| Situation | Exit | Behaviour |
|---|---|---|
| Target disk not plugged in, host not reachable | 10 | Skipped, recorded. No notification until `remind_after` is passed; then one per day: "Last backup was 9 days ago. Plug in disk BACKUP, or run `recbackup now`." |
| Wrong or missing password | 11 | Notification: "The backup on disk BACKUP did not accept the saved password. Run `recbackup attach --to disk:BACKUP` to enter it again." |
| Target full | 12 | "Disk BACKUP is full (0.2 GB free). Run `recbackup forget` to drop old snapshots, or use a bigger disk." |
| Repository locked by a live run | 13 | Skipped. restic itself removes stale locks from dead processes on the same host. |
| Interrupted (power off, unplug) | 1 | No snapshot is recorded. The next run continues; unused data is removed by the next prune. Nothing in the existing snapshots changes. |
| restic missing | 1 | "restic is not installed. Run `recipe install --system backup`." |
| In-place restore while the user has a graphical session | 14 | Refused, see Restore. `--even-in-session` overrides. |
| Target not writable | 15 | Refused at setup, see "A disk the user cannot write to". |

Notifications use recupdate's order: `notify-send`, then `gdbus` (`tools/recupdate/src/notify.rs:70-104`). If neither exists, the message goes only into `status.json` and `recbackup status`.

All codes and messages are in `--json` output too, for the GUI.

### Restore

- One file or folder: `recbackup restore latest ~/Documents/report.odt` writes to `~/Restored/2026-12-06/...`. The user moves it back. This is safe inside a desktop session.
- Whole home after a reinstall: this must not run inside the user's desktop session. Plasma and LXQt keep their settings in memory and write them back at logout, so a restored `~/.config` (and an open browser profile or wallet) would be overwritten by the new install's defaults. So `recbackup restore --in-place` asks logind (`loginctl list-sessions`, then `show-session -p Type -p Name`; systemd-logind on LevitateOS, elogind on AcornOS, `distro/variants/acorn/distro.toml:166`) whether this user has an `x11` or `wayland` session. If one exists it refuses, exit 14: "Your desktop is running and will write its settings back over the restored ones when you log out. Log out, press Ctrl+Alt+F3, log in there as alice and run this again. To restore anyway: add `--even-in-session`." The steps are: install, log in once on the desktop to plug in the disk if needed, log out, Ctrl+Alt+F3, `recbackup attach --to disk:BACKUP`, `recbackup restore latest --in-place`, log out, log in to the desktop.
- Into a home with another user name: the subfolder form (`latest:/var/home/alice`) with `--target ~` handles it; `recbackup restore --in-place --from-user alice` picks the repository folder `<hostname>-alice`.
- Without LevitateOS at all: `README.txt` on the disk gives the plain restic command: `restic -r <folder> restore latest:/var/home/<user> --target ~/restored`.

Open databases. restic reads files one by one, without a filesystem snapshot. A database that is being written during the run (Firefox and Thunderbird profiles, kwallet, other SQLite files) can be stored half-written. Most of these programs repair or rebuild on start, but not all. The docs page says this plainly and advises closing the browser and mail before `recbackup now` when it matters. The agent waits 10 minutes after login, before most users have much open. We accept the remaining risk; local snapshots that would remove it are out of scope (D10).

### GUI: a small "Backup" app

A fourth Qt app in `tools/gui/backup`, using the existing kit, shipped in `rec-apps`. Three pages:

1. **Set up**: pick a plugged-in disk (or type a folder or sftp address), see the password once, start.
2. **Status**: last backup, size, next run, target present or not, "Back up now", the last error with its command for the user's own agent or terminal.
3. **Restore**: list snapshots, browse one (from `restic ls --json`), restore the selection to `~/Restored`.

It drives only `recbackup ... --json`, as the other apps drive recab and recipe. No pkexec.

The Recab app's update page and the Updater show one line from `recbackup status --json`: "Last backup: 3 days ago" or "No backup is set up", with a button that opens the Backup app. No block. Both apps reach only new installs (see Constraints: no update delivers them). On 1.0 systems the agent's reminder notification and the Backup app carry the same facts. The Recipe app, which ships in `rec-apps` and so does reach 1.0 desktops, shows the same line on its home page.

### Installer: say what an erase deletes

`recpart list-disks` gains a read-only probe per disk. Exact paths: on a partition labelled `STATE` the homes are at `home/*` (STATE is mounted as `/var`); on a mutable root they are at `var/home/*`. It mounts read-only (`-o ro,noload,nosuid,nodev,noexec`) under `/run/recpart/probe`, and reports the home folder names, the used bytes of the filesystem and, per user, `last_success` from `<home>/.local/state/recbackup/status.json`. The homes are user-controlled and the probe runs as root on the live system, so every file is opened with `openat2` and `RESOLVE_IN_ROOT | RESOLVE_NO_SYMLINKS` relative to the mount, read at most 64 KiB, and ignored if it does not parse. An encrypted STATE (topic 13) is reported as "encrypted, contents unknown". Then it unmounts.

The disk-plan TUI shows this on the erase confirmation:

> This disk holds a LevitateOS installation with home folders: alice (last backup 2026-12-01), bob (never backed up). 41 GB used. Erasing deletes them.

The existing confirmation remains the override. A probe failure is shown as "Could not read this disk's contents" and does not block.

### What this design does not do

- No local filesystem snapshots (D10), so no protection against half-written open databases beyond the advice above.
- No backup of system settings (`/var/lib/recab/etc/upper`, NetworkManager connections, `/var/roothome`). That needs root and depends on topic 01's layout. Deferred to a second step (D8). Mitigation: `/etc` changes are small and topic 01 makes them listable; docs say to note them.

## Changes by component

The work comes in three phases. Phase 1 alone closes X-02.

**Phase 1: CLI, agent, recipe, docs (closes X-02).**

- **`tools/recbackup/`** (new crate in the superproject, like `tools/recupdate`): CLI, agent, config and status files, target discovery, the parent-disk check, `--format` through udisks, the logind session check, restic invocation, priority by system call, notifications with recupdate's `notify-send`/`gdbus` order (`tools/recupdate/src/notify.rs:70-104`). `dist/recbackup-agent.desktop`, `dist/recbackup@.service`, `dist/recbackup@.timer`, `dist/recbackup.periodic`. Static musl build.
- **`prebuilt`**: new family `recbackup`, published with `prebuilt publish recbackup` (one static archive serves both OSes).
- **`recipes/backup.rhai`** (new, kind `system`, `libc: ["glibc","musl"]`): downloads the pinned restic release and the pinned `recbackup` prebuilt, checks SHA-256, installs `usr/bin/restic`, `usr/bin/recbackup`, licences, man page, `etc/xdg/autostart/recbackup-agent.desktop`, the two systemd units (not enabled), `etc/periodic/daily/recbackup` and an empty `etc/recbackup/headless-users`. Includes `backup.pins` like other system recipes.
- **`recipes/rec-apps.rhai`**: add `"backup"` to `deps`.
- **`distro/variants/*/distro.toml`**: nothing. `rec-apps` pulls `backup` on desktops. Base installs get it with `recipe install --system backup`.
- **`docs/content`**: new page "Back up your files" (setup, an ext4 disk, restore one file, restore after reinstall from a text console, headless lines, open databases, plain restic). The 1.0 stop-gap section (below) until the recipe exists. Remove "no backup" from `docs/daily-driver-audit.md` once shipped.
- **Scenario `backup`** (Verification).

**Phase 2: GUI.**

- **`tools/gui/backup/`** (new): the Backup app, with a stand-in fixture for stories like the other apps. Shipped in `rec-apps` (program, `.desktop` file, icon); move the pins to the new desktop-apps key.
- **`tools/gui/recipe`**: the one status line on its home page (reaches 1.0 desktops through `rec-apps`).
- **`tools/gui/recab`, `tools/gui/updater`**: the same line and button (new installs only).

**Phase 3: installer probe, together with topic 16.**

- **`tools/recpart/src/preflight.rs`** and the list-disks schema in `contract.rs`: read-only home probe, new optional `existing_install` field, schema version bump.
- **`tools/tui/apps/install/disk-plan`**: show the probe on the erase confirmation.

## Installed 1.0 systems

- **Now, before anything is built:** the docs page gives a stop-gap with what 1.0 already has: `recipe install rclone`, then `rclone sync ~ /run/media/$USER/BACKUP/home-$USER --backup-dir /run/media/$USER/BACKUP/old-$(date +%F) --exclude '.cache/**'`. The `--backup-dir` keeps changed and deleted files, so a deletion is not lost on the next sync. It is not encrypted; the page says so.
- **CLI and agent:** `recipe install --system backup` from the catalog, on any 1.0 system, without a release update. On an A/B system Recipe writes it to the other root and it takes effect after the next restart (`tools/recipe/src/bin/recipe/system_route.rs:1-8`). Catalog trust is topic 07's.
- **Desktop 1.0 with the next release update:** `apply-release` reinstalls `rec-apps` because the receipt holds it (`release_route.rs:398-425`). Its new `backup` dependency should be written with it. The `backup` scenario below checks that on an updated 1.0 root. If it does not happen, Recipe's apply-release must install new dependencies of held groups (a Recipe change, small); a fallback of "run this command" in the release notes is not enough for the default desktop.
- **Base (no desktop) 1.0 systems:** `recipe install --system backup`; the release notes say so.
- **recab and its app:** recbackup does not need either. No update delivers a new `recab` or `recab-gui` to a 1.0 system (see Constraints), so the phase 2 status line in the Recab app and the Updater appears only on new installs. 1.0 systems get the same facts from the agent's reminder and from the Recipe and Backup apps, which ride on `rec-apps`.
- **Headless 1.0 systems:** the timer and periodic files arrive with `recipe install --system backup`; root turns them on with one line.
- **Installer probe:** only on new ISOs. It matters at reinstall time, which uses a new ISO anyway.
- **Data:** nothing on 1.0 systems moves. Homes stay in `/var/home`.

## Verification

All local, through install-tests and recqemu. CI only builds and lints `recbackup` and the Backup app.

- **New scenario `backup`** (`ScenarioId::Backup` in `distro/contract/src/registry.rs`, both variants), on the latest install run's disk plus a second blank qcow2 disk with a fresh ext4 filesystem labelled `BACKUP` (top folder owned by root):
  1. `recipe install --system backup`, restart into the other root (A/B) or continue (mutable).
  2. As test user alice: create files with known checksums, including a large file and a file with odd characters in its name. `recbackup setup --to disk:BACKUP --password-file ...` must fail first with exit 15 and the text naming both overrides (the fail-before check for the root-owned disk). Then `recbackup setup --to disk:BACKUP --format --password-file ...` succeeds. Check status `last_success`, and that `LevitateOS-backups` is 1777 and alice's folder 0700.
  2b. As a second test user bob: `recbackup setup --to disk:BACKUP` succeeds without `--format`; bob cannot list or delete alice's folder.
  3. Change one file, delete another, `recbackup now`. `recbackup list` shows two snapshots.
  4. `recbackup restore latest <deleted file>` lands in `~/Restored/...` with the same checksum.
  5. Detach the disk, run `recbackup now`: exit 10, nothing else changes.
  6. Kill restic mid-backup (send SIGKILL after it starts writing). The next `recbackup now` succeeds; `recbackup check --read-data 100` passes.
  7. Put a symlink at `~/.local/state/recbackup/status.json` pointing to `/etc/shadow` in bob's home (phase 3 only).
  8. Reinstall to the first disk (erase) with the backup disk still attached. Phase 3: check the disk-plan probe output names alice with her last backup date, and that bob's entry shows no date and nothing from the live system's `/etc/shadow`. After install, create the user as carol, log in on a text console, `recbackup attach --to disk:BACKUP --repo <host>-alice`, `restore latest --in-place --from-user alice`, compare all checksums under carol's home.
  9. On LevitateOS, `systemctl enable --now recbackup@alice.timer` and `systemctl start recbackup@alice.service`: a new snapshot appears. On AcornOS, add alice to `/etc/recbackup/headless-users` and run `/etc/periodic/daily/recbackup` by hand (with the sleep skipped through an environment variable): a new snapshot appears.
- **Same scenario on an updated 1.0 root:** take a 1.0 desktop install run, apply the next release, check that `/usr/bin/recbackup` and `restic` exist without a manual install.
- **AcornOS:** the same scenario. It also proves restic and recbackup run on musl.
- **Desktop session:** extend `desktop-boot` to check that `recbackup agent` is running after login when a config exists, and not running when none exists. While the session is up, `recbackup restore latest --in-place` must refuse with exit 14; after logout, from a console login, it must succeed and the restored `~/.config` must still match its checksum after the next desktop login and logout.
- **Self-check at runtime:** after each backup the agent compares the snapshot's file count and size from restic's summary with the previous run and records a warning in `status.json` when the size drops by more than half (a sign of a wrong source path or a mass deletion). No block.
- **GUI:** stories for the Backup app against a stand-in `recbackup` that prints the `--json` shapes, as the other apps do.

## Owner decisions

- **D1** Engine. **Recommended:** restic (static, both libcs, encrypted, documented format). Alternatives: kopia, borg.
- **D2** Delivery. **Recommended:** a `backup` system recipe (restic + recbackup + autostart file), pulled in by `rec-apps` on desktops and installable on base systems. Not baked into the base image, so 1.0 systems get it without waiting for a release.
- **D3** Password. **Recommended:** user-typed or generated six-word passphrase, shown once, saved 0600 in the user's config, plus a recovery sheet without the password. `--no-password` allowed with a warning.
- **D4** Schedule. **Recommended:** one session autostart agent on both OSes, daily by default. Headless systems: see D12.
- **D5** Backup on the same disk. **Recommended:** allowed with the stated warning, never offered as the default in the GUI.
- **D5b** A root-owned ext4 target. **Recommended:** refuse with exit 15 and name two overrides: `--format` (udisks with `take-ownership`, after a typed "yes") and the one `sudo install -d -m 1777` line. Never format without asking.
- **D6** Default excludes. **Recommended:** caches, Trash, `~/Restored`, Steam game files. VM images in the home stay included (users can exclude them), because losing them is costly.
- **D7** GUI. **Recommended:** phase 2: a small fourth app "Backup" in `rec-apps`, built after the CLI. A status line in the Recipe app (reaches 1.0) and in the Recab app and the Updater (new installs only).
- **D8** System settings backup (root scope). **Recommended:** defer until topic 01 lands; then `recbackup system` backs up `/var/lib/recab/etc/upper` and `/var/roothome`, run as root through its own polkit action shipped in the `backup` recipe. Not through the Recab app: no update delivers a new Recab app to 1.0 systems.
- **D9** Installer probe of existing homes on the erase screen. **Recommended:** yes, in phase 3 with topic 16.
- **D10** Local filesystem snapshots (btrfs). **Recommended:** no for 1.x. Revisit only with a reinstall-level change (for example together with topic 13's disk encryption layout in a 2.0).
- **D11** Whole-home restore inside a desktop session. **Recommended:** refuse (exit 14) and send the user to a text console; `--even-in-session` overrides.
- **D12** Headless schedule. **Recommended:** ship a systemd timer pair and an OpenRC periodic script in the `backup` recipe, both off; root turns one on with one line.

## Dependencies and size

- **Needs:** 07-recipe-catalog-trust (installing `backup` from the catalog as root on 1.0 systems), 05-durable-pinned-inputs (restic and recbackup pins mirrored).
- **Works with:** 01-per-machine-state (D8's paths), 16-installer-flow-safety (erase screen text), 15-mutable-updates-and-updater (Updater status line), 13-disk-encryption (backups of encrypted homes stay encrypted because restic encrypts; the recovery sheet must not undo that), 20-i18n-and-accessibility (new strings, new app), 04-source-and-licence-compliance (restic BSD-2-Clause, source offer).
- **Unblocks:** the reinstall advice in Recipe's refusal text (`release_route.rs:299`) and any future "reinstall to move to a new base" path (X-01), which both assume a backup exists.
- **Size:** phase 1 M (recbackup CLI and agent M, recipe and prebuilt S, docs S, scenario M). Phase 2 M (Backup app). Phase 3 S (installer probe). All three together L.

## Review response

- [major] A fresh ext4 disk's top folder is root-owned, so a non-root user cannot create `LevitateOS-backups`, and a 0755 shared folder blocks a second user. **Accepted.** New section "A disk the user cannot write to": setup refuses with exit 15 naming `--format` (udisks Format with `take-ownership`) and a one-line `sudo install -d -m 1777` override; the shared folder is 1777 sticky, each user's folder 0700. The scenario now fails first on the root-owned disk, then formats, and adds a second user. New decision D5b.
- [major] Whole-home in-place restore inside a live desktop session is overwritten at logout. **Accepted.** `restore --in-place` asks logind for an x11/wayland session of the user and refuses with exit 14 (`--even-in-session` overrides); the steps use a text console. Backups now record the real home path as `source` and restore with `<snapshot>:<source> --target ~`, with `--from-user` for a different user name. desktop-boot checks the refusal. New decision D11.
- [minor] Headless schedule: no cron, no linger. **Accepted in part.** LevitateOS has no cron daemon, so the recipe ships a system-level `recbackup@.service`/`.timer` (no linger needed). AcornOS does run BusyBox crond on installed systems (`distro/builder/os-recipes/installed-system.rhai:91-97`), so a `/etc/periodic/daily/recbackup` script fits, as recupdate does. Both ship off. Scenario step 9. New decision D12.
- [minor] `ionice`, ssh and gdbus may be missing on AcornOS. **Accepted.** Priority is set by `setpriority` and `ioprio_set` and inherited by restic. ssh: both bases ship a client (`distro/variants/acorn/distro.toml:119-120`, `levitate/distro.toml:135-137`); setup still checks and names the other targets if ssh is missing. Notifications reuse recupdate's `notify-send` then `gdbus` order and fall back to `status.json`.
- [minor] The installer probe follows symlinks in user homes and names the wrong path on STATE. **Accepted.** Paths are `STATE:home/*` and `root:var/home/*`; files are opened with `openat2` `RESOLVE_IN_ROOT | RESOLVE_NO_SYMLINKS`, capped at 64 KiB; the mount adds `nosuid,nodev,noexec`. Scenario step 7 plants a symlink to `/etc/shadow`.
- [minor] The same-disk warning needs a parent-disk comparison, not `st_dev`. **Accepted.** recbackup compares parent disks through `/sys/dev/block` and `slaves/`.
- [minor] Live SQLite databases can be copied half-written. **Accepted.** The Restore section and the docs page say so plainly, advise closing browser and mail first, and the risk is accepted; snapshots stay out of scope (D10).
- [minor] Size L for a medium finding; split into phases. **Accepted.** Three phases; phase 1 (CLI, agent, recipe, rec-apps dependency, docs, scenario) closes X-02 and is size M.
- Brief fact, recab outside `base.tar.zst`: checked. `recab-gui` and the Updater are copied by the installer from recsetup trees (`distro/contract/src/schema.rs:285-295`) and no update replaces them. Nothing in phase 1 needs recab. The status line moved to the Recipe app as well, and D8 no longer goes through the Recab app.
- Brief fact, no unit tests: the plan has none. Proof is the `backup` scenario with fail-before steps, the desktop-boot extension, GUI stories against a stand-in, and a runtime size-drop warning in `status.json`.

