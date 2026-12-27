# Per-machine state on A/B installs, and protecting the other root

Findings covered: LEV-01 (blocker), ACO-03 (blocker), RAB-01 (blocker), OS-23 (medium), LEV-08 (medium), OS-26 (medium), RAB-09 (medium), RAB-13 (low).

Design only. Nothing here was built, booted or run. Every "works" below is a claim to be proven by the scenarios in "Verification".

## Problem (what is true today)

### `/etc` is read-only on the default install (LEV-01, ACO-03, RAB-01, OS-23)

- The installed initramfs sets the booted root's device read-only and mounts it `ro` (`tools/recinit/templates/init_installed.template:140-144`). It then mounts the shared `/var`, binds `/var/home` to `/home` and `/var/roothome` to `/root`, and mounts tmpfs on `/run` and `/tmp` (`:170-185`). Nothing is mounted on `/etc`.
- recab's runtime policy only keeps a few writers away from `/etc`: `etc/mtab` and `etc/resolv.conf` links, a NetworkManager `rc-manager` drop-in, drop-ins that skip seven systemd units, and `clock_adjfile="NO"` for OpenRC (`tools/recab/src/runtime.rs:12-27`, `:56-124`).
- So on a running A/B system every write under `/etc` fails with EROFS: Wi-Fi (`/etc/NetworkManager/system-connections`), `passwd`, `useradd`/`adduser`, CUPS, firewalld, time zone, hostname, guest and autologin toggles. The user docs say to edit `/run/recab/other/etc` and reboot (`docs/content/src/content/01-getting-started/07-post-installation.ts:33`).
- The contract says this on purpose: "its fstab mounts it read-only (including /etc)" (`tools/recab/src/immutable.rs:1-4`) and REQ-1/REQ-2 (`tools/recab/REQUIREMENTS.md:14-19`).
- The audit's reading is correct. One addition on history: a per-root `/etc` overlay existed in an earlier recab lifecycle (upper at `var/<state>/<SLOT>/etc/upper`, with an "adopt" step). Its mount was already gone before 2026-11-15. On that day recinit commit `371a7ef` removed the last trace: a guard that failed the boot when such an older upper was not empty ("System configuration remains on the protected root"). The design below is a different thing (one upper, shared by both roots, no adopt step), but it does bring an overlay back, so it is owner decision D1.

### Why a list of bind mounts cannot fix it

- `passwd`, `useradd`, busybox `passwd`/`adduser`, hostnamed, timedated and localed all write a temporary file in `/etc` and rename it over the target. A bind mount or symlink on a single file (`/etc/shadow`, `/etc/hostname`, `/etc/localtime`) makes that rename fail. The directory `/etc` itself must be writable.
- AcornOS is musl: there is no NSS, accounts are read from `/etc/passwd` only. Accounts cannot be moved to another path there.

### What already treats `/etc` state as the machine's

- Recipe never lets a release replace the machine files: `MACHINE_FILES` (`tools/recipe/src/release.rs:57-79`: fstab, passwd, group, shadow, gshadow, subuid, subgid, machine-id, hostname, localtime, adjtime, ...). New system accounts of a release are added to the root's account files (`account_lines`, `release.rs:282-287`; written by `tools/recipe/src/system.rs:1529-1532`).
- `recab copy` treats every mount point inside a root as a boundary: the folder is kept, nothing below is read, copied or removed (`tools/recab/src/filesystem.rs:447-465`, `tools/recab/src/sync.rs:379-411`). This matters: once something is mounted on `/etc`, today's copy would skip `/etc` entirely.

### The other root is overwritten without a check (LEV-08, OS-26, RAB-09)

- `recab update` step 2 always runs `copy_locked` (`tools/recab/src/update.rs:368-369`). `copy_locked` reads, plans and overwrites (`tools/recab/src/ab.rs:136-245`). Nothing looks at what the other root holds.
- `recab update` never compares the fetched serial with the installed one (`update.rs:352-405`; `fetch` only reads `version` and `serial` from the `done` line, `:183-211`). The mutable path does compare (`tools/recupdate/src/apply.rs:253-262`). So `recab update` with nothing newer wipes the other root, which after a successful update is the previous system: the only rollback.
- **Changed since 1.3 (2026-12-25):** the other root is open and `recab copy` merges: it keeps what each root has of its own, both what Recipe installed and files changed by hand under `/run/recab/other`, and asks only about real clashes. `other-root.json` no longer exists. What follows describes 1.2, where changes made by hand in `/run/recab/other` were lost silently at the next copy; that was the documented way to change `/etc`, which is why LEV-08 hurt.

### A bad other root can block copy for good (RAB-13)

- When the other root cannot be read, copy creates its filesystem anew (`ab.rs:182-191`: an `observe` error gives `None`).
- When it can be read but `Synchronization::plan` refuses because of what it holds, the error is returned and nothing is recreated (`ab.rs:186`, the `?` inside the `Ok(Some(..))` arm). Destination-caused refusals in `plan`: "cannot replace a shared/runtime directory with a system entry" (`sync.rs:346`), "shared/runtime mount point has an incompatible type" (`:371`), "is a mount point in the booted root, but not a folder in the other root" (`:405`), and the free-space refusal (`:619`). Running `recab copy` again hits the same refusal every time.

### recab and its app are not in the base, so an update does not replace them

- recab is a live-medium tool (`distro/builder/src/pipeline/live_tools.rs:35-46`, `ToolLayer::Overlay`). The A/B boot step copies the binary into the target at install time (`tools/recstrap/src/bin/recsetup/plan.rs:630-638`) and then runs `recab install-unit` (`plan.rs:656-663`). The recab app comes the same way from the A/B-only tree (`plan.rs:639-655`, `distro/contract/src/schema.rs:286-296`).
- `base.tar.zst` therefore holds neither. An update leaves the 1.0 `recab` and the 1.0 `recab-gui` in the new root; `recab copy` carries them from root to root.
- The runtime policy is written only by `recab install-unit` and `recab init` (`tools/recab/src/package.rs:106`, `tools/recab/src/immutable.rs:156`). Nothing runs it during an update.
- `usr/lib/recab/` is left out of the base on purpose (`tools/recipe/src/release.rs:243-244`), so a release cannot put a file there either.
- The 1.0 app refuses every status schema other than 11 (audit RAB-19), so a new recab with a new schema next to the 1.0 app breaks the app.
- What does help: when the base carries a file that the root holds and no package owns, Recipe replaces it with the release's version, except under `etc/` (`tools/recipe/src/system.rs:809-822`; the comment names "the installer's recab"). That rule dates from 2026-11-15 (Recipe commit `7723639`), so the 1.0 Recipe should have it; the `machine-state-1.0` scenario proves it or not.

## Constraints and prior decisions

- recab's contract stays small: "Add nothing on top of that contract" (`tools/recab/CLAUDE.md`). Every addition here changes `REQUIREMENTS.md` and is listed as an owner decision.
- recab: nothing old stays. The read-only-`/etc` workarounds that the new design makes pointless are removed, not kept beside it.
- The intended scenario stays: a system change means copy A to B, change B, reboot into B. This design defines "system" as the root outside `/etc`; `/etc` becomes the computer's settings.
- No AI calls. No Flatpak. AcornOS stays musl and small: nothing here adds a package to either OS (overlayfs is already built into both kernels, `distro/variants/_shared/kconfig:213`). D8 does add the recab binary to mutable installs; its cost is stated there.
- LevitateOS 1.0 and AcornOS 1.0 are installed on real machines. The 1.0 `recab` and `recipe` binaries drive the first update, so nothing in this design may need new code to run during that update.
- The new initramfs and the new recab must arrive in the same root. A 1.0 recab under the new initramfs would see `/etc` as a mount point and skip it in every copy (`tools/recab/src/filesystem.rs:451-465`). So this design ships only together with D8.
- Refusals give the fact and the way forward, and have an override.
- CI is quick checks. The repository has no unit tests. The proof is local VM scenarios (libvirt session domains), fail-before steps inside them, and checks recab runs on itself.

## Options considered

1. **Bind-mount a list of paths from `/var`** (the audit's sketch: system-connections, passwd/shadow/group, cups, firewalld, localtime, hostname, reclogin.conf). Rejected. Single files replaced by rename cannot be bind-mounted (see above), so passwords, hostname and time zone would still fail. The list never ends (fstab, sudoers.d, sshd, udev rules, sysctl.d, modprobe.d), and every miss is a new EROFS bug report.
2. **Move accounts out of `/etc`** (nss-altfiles, systemd-userdb). Rejected. Not possible on musl, and it fixes accounts only.
3. **Per-root writable `/etc` (overlay upper per root, or a copy per root on `/var`), carried forward at copy and update.** This is the older design and the ostree model. Rejected. A setting saved after `recab update` but before the reboot is lost unless a merge runs at shutdown or first boot; a password changed in B is the old one again in A. It needs a three-way merge in early boot on two init systems.
4. **One real `/etc` directory on `/var`, filled from the root by a sync step at boot.** Rejected. It needs a merge program before any service starts, a manifest of what the root shipped last time, and recovery from a half-done sync. The kernel's overlay gives the same result with no boot-time work.
5. **Make mutable the default and leave A/B as it is.** Rejected as the fix; kept as the fallback if D1 is refused. It gives up the rollback the products advertise, and installed A/B systems stay broken.
6. **One shared overlay upper for the whole of `/etc`.** Chosen.

## Design

### 1. The split, in one sentence

`/etc` is the computer's settings and is writable; everything else in the root is the system and stays locked. The settings are one set, shared by root A and root B, stored on `/var`.

### 2. Data layout

```
/var/lib/recab/etc/upper/            what this computer changed in /etc (overlay upper)
/var/lib/recab/etc/work/             overlayfs work directory
/var/lib/recab/etc/set-aside/        things moved out of upper at boot, one folder per boot (see 4)
/var/lib/recab/etc/before-<serial>/  the upper as it was before the update to <serial> (see 9)
/var/lib/recab/etc/requests          what to move out of upper at the next boot (see 4, 9)
/var/lib/recab/other.json            what the other root holds (see 7)
<root>/etc/                          the settings the root ships; never written on a running system
/run/recab/booted/                   the booted root without anything mounted in it (see 5)
/run/recab/settings                  one word: shared | temporary | locked
```

The list of paths that always come from the root (section 4) is not a file in the root. It is part of the initramfs. `usr/lib/recab/` is not in the base (`tools/recipe/src/release.rs:243-244`), so a file there would never reach an updated root; the initramfs always comes with the release.

### 3. Boot (recinit, entries with `recab.immutable`)

After `/var` is mounted and `/run` exists (`init_installed.template:170-185`), the initramfs does these steps in this order:

1. Binds the bare booted root: `mount --bind NEWROOT NEWROOT/run/recab/booted` (not recursive, so `/var`, `/home`, `/etc` mounts do not show in it). It is read-only like the root. **If this bind fails, the overlay is not mounted**: the boot goes on with `locked` and the reason.
2. Creates `var/lib/recab/etc/upper` and `work` (0755 root) when missing.
3. Moves things out of `upper`: the paths that always come from the root, and what `requests` names (section 4).
4. Mounts `overlay` on `NEWROOT/etc` with exactly these options, and writes `shared` to `/run/recab/settings`:

   ```
   lowerdir=NEWROOT/etc,upperdir=…/upper,workdir=…/work,index=off,metacopy=off,redirect_dir=off,xino=off
   ```

Why the options are spelled out: the lower layer is a different filesystem at every switch between A and B, and it changes offline at every copy and update. The overlayfs documentation allows that only while `index`, `metacopy`, `redirect_dir` and `xino` were never used on the upper. Today they are off only because the kernel configuration sets nothing but `CONFIG_OVERLAY_FS=y` (`distro/variants/_shared/kconfig:213`), which leaves the defaults. The mount must not depend on that. `uuid=` is left at its default: the upper's filesystem (`/var`) never changes, and without `index` nothing checks the lower's identity.

Failure behaviour: a problem with the settings never stops the boot.

- If the bind or the overlay mount fails (damaged upper, missing kernel support), the initramfs prints a warning, leaves `/etc` read-only as in 1.0, and writes `locked` plus the reason to `/run/recab/settings`. The system starts with the settings the root ships. Those include the root's own account files, so passwords are the ones the root holds (section 6 keeps system accounts complete there; people's accounts made later are missing).
- With `recab.settings=temporary` on the kernel command line, the upper and work directories are on the `/run` tmpfs instead. The stored upper is not mounted, so it can be repaired in `/var/lib/recab/etc/upper`. Before mounting, the initramfs copies the **account files** (`passwd`, `group`, `shadow`, `gshadow`, `subuid`, `subgid`) from the stored upper into the tmpfs upper, each one only if it is a regular file, not empty, and (for `passwd`, `group`, `shadow`) has a `root:` line. So this boot knows today's accounts and passwords, not the ones from install day. A file that fails the check is left out with a warning, and the root's own file is used for it. The word is `temporary`.

`recab status` shows the word (`settings`), and for `locked` the reason and what to do.

### 4. Paths that always come from the root, and moving things out of the upper

The upper is never changed while the overlay is mounted (the kernel does not allow it). Everything that takes something out of the upper happens in the initramfs, before the mount. There are three sources.

**a. The root's own files.** Some files in `/etc` are derived from the root, name its partition, or are recab's policy for a locked root. A copy of one in the shared upper would hide the right file after an update. The initramfs carries the list (rendered into the template per OS). First list:

```
set aside when found in upper (may be someone's edit):
  fstab
  os-release
  systemd/system/{systemd-remount-fs,systemd-update-done,systemd-firstboot,ldconfig,systemd-hwdb-update}.service.d/90-recab-immutable.conf
  NetworkManager/conf.d/90-recab-immutable.conf

removed when found in upper (generated; can be made again):
  ld.so.cache
  mtab
  .updated
  udev/hwdb.bin
  pki/ca-trust/extracted          (LevitateOS: output of update-ca-trust)
  ssl/certs/ca-certificates.crt   (AcornOS: output of update-ca-certificates, with the
                                   ca-cert-*.pem, ca-local-*.pem and hash links in
                                   ssl/certs; other files there stay)
```

"Found in upper" means a file, a link, a folder, a whiteout or an opaque folder at that path. "Set aside" means moved to `set-aside/<boot id>/`, with one line on the console per path. The exact trust-store paths are to be read off the built images before the list is fixed.

**The certificate store.** If a tool rewrites the generated CA bundle on the running system, the copy in the upper would hide the bundle of every later release, including removals of distrusted CAs. So the generated output is never kept: each boot starts from the bundle the root ships.

- LevitateOS: the user's own CAs live in `/etc/pki/ca-trust/source/anchors` (a setting, kept). A boot unit shipped in the base runs `update-ca-trust` when that folder is not empty, so the user's CAs are in the store again after every boot, on top of the release's bundle.
- AcornOS: the user's own CAs live in `/etc/ca-certificates/local` (a setting, kept), which an `update-ca-certificates` hook reads; Alpine's `/usr/local/share/ca-certificates` is in the locked root. The `ca-anchors` service shipped in the base runs `update-ca-certificates` at boot when that folder holds a `.crt`.

**b. Reset requests.** `recab settings reset <path>…` writes lines to `requests`. At the next boot the named paths are set aside, and the root's version shows again. This is the way back for any setting that hides a shipped file. recab checks each path (relative, below `/etc`, no `..`) before it writes the line.

**c. A restore request** (section 9).

`recab status` says when the last boot set something aside and where it is. `recab started` keeps the five newest folders in `set-aside/` and removes older ones.

**fstab.** `/etc/fstab` on an A/B install names the root's own partition, so it stays the root's file. `recab copy` writes the other root's fstab from the booted root's with only the root line changed (`tools/recab/src/fstab.rs:5-28`, `tools/recab/src/immutable.rs:16`). An edit made on the running system lasts until the next boot and is then set aside. Because adding a data disk is a common action, a set-aside fstab is shown prominently: `recab status` prints "Your change to /etc/fstab was set aside at this boot: <path>. On an A/B system, mounts are part of the root. Put the line into /run/recab/other/etc/fstab and start that root (`recab boot-other`)", and the app shows the same as a notice with the two files. Making fstab a shared setting is D5.

### 5. recab copy, compare and update read the bare root

- `copy`, `compare` and the slot-file code read the booted root at `/run/recab/booted`, never `/`. The source then has no mount points in it, so `/etc` is copied as the root ships it, and the user's changes in the upper are never copied into a root.
- recab does not trust that the path exists. Before it reads, it checks in `/proc/self/mountinfo` that `/run/recab/booted` is a mount of the same device as `/`, with the root's own top folder, and with nothing mounted below it. If the mount is missing, recab makes it itself (the same non-recursive, read-only bind of `/`). If something else is mounted there, recab refuses and names it. There is no path on which recab reads `/` while `/etc` is a mount point, so a copy can never silently skip `/etc`.
- The other root is mounted at `/run/recab/other` without an overlay, as today. Its `/etc` is what that root ships.
- Result: copy and update never write `/var/lib/recab/etc/upper`. Settings need no carry-forward step. A setting saved one second before the reboot into the updated root is there after it.

### 6. Accounts and updates (Recipe)

- On an A/B system the account files in use are the running `/etc/passwd`, `group`, `shadow`, `gshadow`. When Recipe writes into the other root (a package install, or `apply-release`), it reads accounts from the running `/etc`. File owners in the other root get the ids those names have there.
- A new system account is written to **both** places with the same name and id: the running `/etc` and the other root's own `etc/` files. The id is one that is free in both. The root's own files therefore always hold every system account its files need, so the root also runs when the stored settings are not used (`locked`, and `temporary` with a damaged account file).
- Recipe changes the running account files the way the OS's own tools do: under the account lock (`lckpwdf`, `/etc/.pwd.lock`, on LevitateOS; the lock busybox `passwd` and `adduser` take on AcornOS, to be read from its source when this is built), and by temporary file and rename (as `write_account_file` already does, `tools/recipe/src/system.rs:1431-1447`). A `passwd` run by the user at the same moment cannot lose a line, with one exception: BusyBox's `passwd` and `adduser` (AcornOS) open the file, and later read that descriptor, before they take its `<file>+` lock, so a run that read the file just before Recipe renamed over it writes its own copy back without Recipe's new line; a later change that declares the account again (the package's install or update, or a release base that lists it) adds it back, and an unrelated change does not (`tools/recipe/src/system.rs:1480-1484`).
- Adding accounts is the only change an update makes to the running system. An extra system account does no harm to the root that is running. The message for a failed update (`other_left`, `tools/recab/src/update.rs:340-349`) today says "nothing on the booted root … changed". It changes to: "the booted root, its boot entry and the boot default did not change; system accounts the release needs may already be added to this computer's settings".
- Everything else in a release's `/etc` is written into the other root as shipped. Recipe's "keep the edited file, put the new one beside it" rule is not needed on A/B for files the user changed live: the user's version is in the upper and wins, and the shipped version is readable at `/run/recab/booted/etc/<path>`.
- `recab compare` gains one section, "settings that hide what this root ships". It lists three things: upper files whose path also exists in the root's `/etc` with other content; whiteouts over a shipped path; opaque folders over a shipped folder (they hide every file a later release adds there). Each line names the way back: `recab settings reset <path>`.
- `recab update` prints that list for the **new** root at the end of step 3 ("3 of your settings hide files release 1.2 ships: …"). This is how a user sees that a release changed a file they had edited.
- With `--root DIR` (installer, image build) and on mutable installs nothing changes.

### 7. What the other root holds, and guarding it (LEV-08, OS-26, RAB-09)

`/var/lib/recab/other.json` (written by recab only, under its lock, by rename):

```json
{ "schema_version": 1, "slot": "B", "holds": "copy|update|previous",
  "serial": 2, "written": "2026-12-20T10:00:00Z", "fingerprint": "sha256:…",
  "changed_by_hand": false }
```

- `holds`: `copy` after `recab copy`; `update` (with `serial`) after `recab update`; `previous` when `recab started` makes the booted root the default (the other root is then the system that ran before).
- `fingerprint`: a digest over every node's path, kind, size, inode number, change time (ctime), mode and owner in the other root (no file content, one `stat` pass). ctime is used, not mtime: `touch -r`, `cp -p` and `rsync -t` can set mtime, nothing short of raw disk access can set ctime. recab writes the fingerprint at the end of copy and update.
- Recipe's writes into the other root are bracketed by two recab calls. `recab other-check` before the first write compares the root with the record; if it differs, it sets `changed_by_hand` and prints one line ("Root B was changed by hand since <time>; that change stays, and `recab copy` will ask before it overwrites it"). It does not stop Recipe, because Recipe's write destroys nothing. `recab other-written` after the last write records the new fingerprint and **keeps** the flag. So a hand edit can never be washed out by a later Recipe write. Only a copy or update that overwrites the root clears the flag.
- Self-check: after recab writes the record it reads the root once more and compares. A difference is an error ("the other root changed while it was being recorded"), not a silent pass.

Rules, in the order recab applies them:

1. **`recab update`, nothing newer** (release serial <= the booted root's serial in `usr/lib/levitate/release.json`): stop before step 2, exit 0, "LevitateOS 1.1 is up to date. Root A (the previous system) was not touched." The serial comes from `recupdate check --json`, before any download. `--reinstall` goes on and applies the same serial again.
2. **`recab update`, the other root already holds that serial unbooted and unchanged** (`holds: update`, same serial, fingerprint equal, flag clear, both boot entries present): skip to step 5 (pick it for the next boot). This is also the retry after a failed step 5.
3. **`recab copy` and `recab update`, other root changed by hand** (flag set, or fingerprint differs, and `holds` is `copy` or `update`): refuse, exit 21. Text: "Root B was changed after recab or Recipe last wrote it (recorded <time>). `recab compare` lists the differences. `--discard-changes` overwrites root B." No record (first run after the 1.0 update, or after `/var` loss): no check, and the run writes the record. **This check comes before anything is planned, removed or recreated** (section 8).
4. **`recab copy` when `holds` is `previous`**: allowed (it is the purpose of copy), and the first line it prints says "root A holds the previous system; after this there is no previous system to start". The GUI already asks before copy and shows this line.

Guarding copy and update while the booted root is not yet the default (RAB-05) and sharing the lock with Recipe (RAB-08) belong to the update-path topic; `other-check` and `other-written` must take the same lock.

### 8. A stuck copy (RAB-13)

Order inside `copy_locked`: (1) the hand-change guard of section 7; (2) read and plan; (3) remove the other root's boot entries; (4) write. A new filesystem is never made before step 1 passed or was overridden, so `mkfs` can never wipe a hand-changed root without `--discard-changes`.

- A refusal from `plan` that is caused by the other root's contents is handled like an unreadable root: say why, create the filesystem anew, copy. Source-caused refusals ("source and destination identify the same root", anything from `prepare`) still stop.
- The same holds at write time. `apply` can also refuse because of what the other root holds, after part of it is written (`tools/recab/src/sync.rs:690-697` "write target is not a regular file", `:821-823` "directory target has an incompatible type"). The entries are already gone then and the root is half-written. recab says why, creates the filesystem anew and copies again, once, in the same run.
- Free space: when the in-place copy does not fit, recab checks whether the booted root fits a new filesystem on that partition (used bytes and inodes of the source against the partition size). If yes, it recreates. If no, it refuses as today and the other root is left as it was.
- `recab copy --fresh` always recreates. REQ-5's sentence "A new filesystem is made only when the other root cannot be mounted or read" changes to "… or what it holds stops the copy, or `--fresh` is given".

### 9. Ways back for settings

Settings are now shared, so two things that a trial boot used to cover need their own way back.

**a. A wrong file breaks both roots** (PAM, a unit, sudoers). recab writes one more boot entry per root: same kernel and root, plus `recab.settings=temporary`, titled "<OS> (root A, shipped settings)", sorted after the normal entries, never the default and never the one-time pick. The menu editor is off for the whole menu (`editor 0` in `loader.conf`, `tools/recab/src/entry.rs:204-215`), so the option cannot be typed at the menu; the entry is the only way to get it. In that boot the user repairs or removes the file under `/var/lib/recab/etc/upper`, or runs `recab settings reset <path>`, and restarts. This is D3.

- *Security.* Without the account copy of section 3, this entry would start the system with the passwords and accounts of install day, for anyone standing at the boot menu. With it, the entry accepts today's passwords. One case is left: when a stored account file is damaged, the root's own file is used, and that holds the passwords of the day the root was last written from a system without stored settings (for a 1.0 machine: install day). That is the case the entry exists for. The docs say so, and say that only disk encryption protects a machine from someone at the keyboard.
- *Entries and half-written roots.* A slot's two entries are one unit. `remove_entry(slot)` removes both (today it removes one file, `tools/recab/src/boot.rs:146-160`). `write_slot`, and so `copy_slot` and `install_boot_files`, write both as the last step. A half-copied or half-updated root therefore has no entry at all, as `other_left` promises. `recab started` writes the booted root's second entry when it is missing (the root was written by a 1.0 recab), and removes a second entry whose normal entry is gone.

**b. An update changes settings the previous root needs** (a tool of the new release rewrites a file in a new format on first boot). Before step 2, `recab update` saves a faithful copy of the upper (whiteouts and overlay attributes included, account files copied under the account lock) to `/var/lib/recab/etc/before-<serial>/`. It keeps the two newest. `recab status` names them. `recab settings restore before-<serial>` writes a restore request; at the next boot the initramfs moves the current upper to `set-aside/<boot id>/upper`, moves the saved one into place and makes a fresh work folder. Nothing is deleted: the newer settings can be read from `set-aside`. The command works from any boot, including the shipped-settings one. What the user gives up by restoring is what changed since the update (a password changed after it is the old one again); the command says so before it writes the request and asks, with `--yes` to skip the question.

### 10. What is removed

- `runtime.rs`: the systemd drop-ins for `systemd-sysusers.service` and `sshd-keygen@.service` (their output is machine state and now has a place), and the OpenRC `clock_adjfile="NO"` block. The drop-ins for `systemd-remount-fs`, `systemd-update-done`, `systemd-firstboot`, `ldconfig` and `systemd-hwdb-update` stay: the root is still locked and their output is derived from it.
- **Removing code does not remove files.** The two drop-ins and the hwclock block are already in the `/etc` of every installed root. No package owns them, a release does not delete them, and copy carries them on. So the runtime policy gains a "retired" list, and `recab copy` and `recab update` apply the policy to the **other root** as their last write (update: after step 3). The policy deletes a retired drop-in when its text is one recab wrote (`[Unit]\nConditionKernelCommandLine=!recab.immutable\n`), and cuts the block that starts with `# recab immutable clock` out of `etc/conf.d/hwclock`. A file with other text is left and named in one line; the copy does not fail over it. The same run writes any kept policy file that is missing.
- The first updated root is written by the 1.0 recab, which has no such step. That root keeps the three leftovers until the next `recab copy` or update. Their effect there: `systemd-sysusers` and `sshd-keygen@` stay skipped and the OpenRC clock file stays off, exactly as on 1.0. Nothing gets worse; the two services start working one cycle later. The release notes say so, and name the one-off for someone who needs host keys now (`ssh-keygen -A`). See D9 for the alternative.
- recsetup's step that copies the live medium's recab into the target (`plan.rs:630-638`): the binary is in the base (D8). `recab install-unit` stays.
- The user-doc text that sends people to `/run/recab/other/etc` for settings.
- `immutable.rs` module comment and REQ-1 wording "including /etc".

### 11. Mutable installs

`/etc` is on the one writable root; `recupdate apply` and Recipe's keep-edited rule work as today. With D8 a mutable install holds the recab binary, unused: it has no slot marker, no `recab-started` link and no `recab.immutable` on its command line. The same runtime checks (section "Verification") run on a mutable install to prove both modes behave alike for the user.

### 12. How the new recab reaches installed systems (D8)

- The base of both OSes carries `usr/bin/recab`, the `recab-started` service file, and the recab app's program, icon and polkit action (`live_tools.rs`: recab moves from the overlay layer to the rootfs layer; the app files leave the A/B-only tree). What makes a system A/B stays outside the base and is written at install time only: the slot marker in `usr/lib/recab/`, the link that enables `recab-started`, the runtime policy in `/etc`, and the app's menu entry (`.desktop`). A mutable install gets none of those, so there recab is an unused program and the app has no menu entry.
- On an installed 1.0 A/B system the 1.0 Recipe meets `usr/bin/recab` and `usr/bin/recab-gui` as files no package owns where the base now carries one, and replaces them (`system.rs:809-822`). So the first updated root holds the new recab, the new app and the new initramfs together.
- On OpenRC the service script is `etc/init.d/recab-started`. Under `etc/` the 1.0 Recipe keeps the machine's file and puts the release's beside it. That is harmless as long as the script only runs `recab started`; this design does not change the script.
- If D8 is refused, nothing in this note can reach an installed 1.0 A/B system by update. New installs would get it; installed systems would need a reinstall. The new initramfs must then not be published for A/B at all (see Constraints).

## Changes by component

| Component | Change |
|---|---|
| `tools/recinit/templates/init_installed.template` (A/B block, after `:185`) | bind `/run/recab/booted` first; create upper/work; set aside or remove the from-root paths; apply `requests` (reset, restore); mount the overlay with the pinned options, only after the bind; `recab.settings=temporary` with the account-file copy and its check; fall back to locked with a warning; write `/run/recab/settings`. |
| `tools/recinit/src/installed.rs`, `live.rs` | new template constants (settings dir, option name, the from-root lists per OS); the initramfs must hold `mv`, `mkdir`, `cp`, `grep` (busybox has them). |
| `tools/recab/src/runtime.rs` | remove the two drop-ins and the hwclock block from what is written; add the retired list and its removal; leave-and-report for foreign text. |
| `tools/recab/src/ab.rs` | source root = the verified (or self-made) bare bind; guard first, then plan; apply the policy to the other root after the copy; recreate on destination-caused refusals at plan and at write time; `--discard-changes`, `--fresh`; write and re-read `other.json`; `started` writes `holds: previous`, the missing second entry, prunes `set-aside`; `Status` gains `settings`, `settings_set_aside`, `settings_saved`, `other_holds`, `other_changed` (schema 12). |
| `tools/recab/src/sync.rs` | mark refusals as source- or destination-caused; capacity check against a new filesystem. |
| `tools/recab/src/update.rs` | serial check through `recupdate check --json` before step 1; `--reinstall`; skip to step 5 when the other root already holds the serial; save the upper before step 2; print hidden shipped files after step 3; new `other_left` text. |
| `tools/recab/src/compare.rs` | read the bare bind; the "settings that hide what this root ships" section with whiteouts and opaque folders. |
| `tools/recab/src/entry.rs`, `boot.rs` | two entries per slot, removed together and written together. |
| `tools/recab/src/main.rs` | `other-check`, `other-written`, `settings reset`, `settings restore`; new flags. |
| `tools/recab/REQUIREMENTS.md`, `README.md` | REQ-1 (root locked, `/etc` is settings), new REQ-7 (settings), REQ-5 wording, section 3 files, the new commands. |
| `tools/recipe/src/system.rs` (`account_files`, `:918-935`, `:1529-1532`), `bin/recipe/system_route.rs` | on the A/B route: read accounts from the running `/etc`; write new accounts to both places under the account lock; call `recab other-check` before and `recab other-written` after writing the other root. |
| `distro/builder/src/pipeline/live_tools.rs`, `desktop_apps.rs`, `distro/contract/src/schema.rs` | recab and the app's program, icon and policy move into the base (D8). |
| `tools/recstrap/src/bin/recsetup/plan.rs` | drop the "put the live medium's recab into the A/B system" step; the A/B-only tree holds only the menu entry. |
| `distro/builder/os-recipes/installed-system.rhai` (LevitateOS) | the boot unit that runs `update-ca-trust` when the user has anchors. |
| `tools/gui/recab` | accept status schema 12; show settings state, a set-aside fstab, saved settings and what the other root holds; the copy and update questions carry the new facts; offer "discard changes", "reinstall", "reset setting" and "restore settings" as explicit choices. |
| `docs/content` (`07-post-installation.ts`, variants page) | "change settings in `/etc` as on any Linux; software changes go to the other root"; the fstab fact; the shipped-settings entry and what it accepts; restore after going back; local CAs on AcornOS. |
| `recipes/look.rhai` polkit rules | no change; the actions they allow now succeed. |
| `distro/contract/src/registry.rs`, `testing/install-tests/src/scenarios/` | new scenarios (below). |

## Installed 1.0 systems

- **A/B 1.0:** reached by the ordinary update to the first release that carries this (1.1 or later), given D8. The 1.0 `recab update` copies, the 1.0 Recipe applies the release (new recab and app included, section 12), and the new kernel and initramfs go to the other root's entry. At the first boot of the new root the new initramfs creates the settings folder and mounts the overlay; the new `recab started` writes `other.json` and the root's shipped-settings entry. No step needs new code before that boot, and no reinstall is needed. The scenario `machine-state-1.0` is the proof, and it must run against the published 1.0 medium, because the claim rests on what the 1.0 Recipe does with an unowned `usr/bin/recab`.
- Settings a 1.0 user made by editing the other root's `/etc` are in the root's own `/etc`. Copy carries them, so they stay visible below the overlay.
- What the first updated root does **not** have yet: the retired policy files are still there (section 10), and the update that made it had the 1.0 defects (no serial check, no hand-change check, no saved settings: there were none to save). The release notes for that release say: "do not run `recab update` twice before restarting".
- **The previous root (1.0)** keeps its 1.0 initramfs and 1.0 recab. Started from the boot menu, it has a read-only `/etc`, does not see settings saved later, and **accepts the passwords it had on the day of the update**, not passwords changed since. The release notes say this in plain words, with the way to close it: `recab copy` on the new system replaces the previous root.
- If someone starts the 1.0 previous root and runs its `recab copy` or `recab update`, the 1.0 code removes and rewrites only the normal entry of the other slot. That slot's shipped-settings entry stays on the ESP during and after the run. It then starts the 1.0 initramfs, which ignores the option, so it behaves like the normal entry; during the run it can start a half-written root. The stored settings stay on `/var` unused and come back, as they were, with the next update. The release notes name this ("after going back to 1.0, pick only the entries without 'shipped settings' until the next update"). The new `recab started` removes or rewrites the stray entry the next time a new root runs.
- **Mutable 1.0:** `/etc` behaviour is not affected. The update adds the unused recab binary (D8).

## Verification

Nothing below exists yet. All are local VM scenarios run by `cargo xtask` on both OSes. There are no unit tests. Each scenario has a fail-before step where one is possible: it first shows the 1.0 behaviour failing, then the new behaviour passing, in the same run.

- **`machine-state` (new, A/B, LevitateOS and AcornOS):** on the installed system: save a NetworkManager connection (`nmcli connection add`), change the user's password, add a user, set the time zone and the hostname, add a CUPS queue (LevitateOS), toggle autologin in `reclogin.conf`. Restart: all still there, login with the new password works. `recab copy`, restart into the other root: all still there. Start the first root again: all still there. Check `/run/recab/other/etc` holds none of it. Check the upper has no `trusted.overlay.redirect` or `trusted.overlay.metacopy` attribute and `/proc/mounts` shows the four pinned options. Unmount `/run/recab/booted` by hand and run `recab copy`: recab makes the bind again and the other root's `/etc` equals the booted root's shipped `/etc`.
- **`machine-state-update` (new, A/B):** from release N with the settings above, apply a test release N+1 that adds a system account and changes a shipped `/etc` file the user did not touch and one the user did. After the restart: settings kept; the new account exists in the running `/etc` and in the root's own `etc/passwd` with the same id; files are owned by it; the untouched file is the new one; the edited one is the user's, `recab compare` lists it and `recab update` printed it. A setting saved between `recab update` and the restart is present afterwards. `before-<serial>` exists; change a setting, `recab settings restore`, restart: the setting is the old one and the newer upper is in `set-aside`. `recab settings reset` on the edited file: after a restart the shipped file shows. On the root made by this update, the retired drop-ins and the hwclock block are gone.
- **`machine-state-1.0` (new):** install the published 1.0 medium. Fail-before: `passwd` and `nmcli connection add` fail with a read-only error. Update to the candidate release with the 1.0 tools. Check the new root holds the new `recab` and app (version line), then run `machine-state`. Check that the retired policy files are still present on this first root and gone after one more `recab copy` and restart. This is the proof for installed systems and for D8.
- **`settings-fallback` (new):** write a broken `/etc/pam.d` file, confirm login fails on both roots, start the shipped-settings entry, log in **as a user created after install, with a password changed after install**, and confirm the install-time password is refused. Remove the file from the upper, restart normally. Then empty the stored `shadow`: the entry warns and falls back to the root's file. Also: corrupt the upper so the overlay mount fails and confirm the system starts with `settings: locked` and says why. Also: put `ld.so.cache`, `fstab` and a rewritten CA bundle in the upper and confirm the first and third are removed, fstab is set aside, and `recab status` shows the fstab notice. On LevitateOS add an anchor, restart, and confirm the store holds both the anchor and the shipped bundle.
- **`other-root` (extend `scenarios/other_root.rs`):** hand-edit a file in `/run/recab/other`, `recab copy` refuses with exit 21, `--discard-changes` works; `touch -r` on the edited file does not hide the edit; hand-edit, then a Recipe system install: the install works, and `recab copy` still refuses; a Recipe system install alone does not trigger the refusal; `recab update` with nothing newer exits 0 and the other root's fingerprint is unchanged; `--reinstall` applies; a file where a mount-point folder should be in the other root makes copy recreate it, but only after the guard (hand-edit plus that file: refusal, no `mkfs`); `--fresh`. Interrupt a copy and an update (kill recab mid-write): `loader/entries` holds **neither** entry of the other root.
- **Shutdown, both inits:** after each scenario's restart, the initramfs log shows that `e2fsck -p` on `/var` found a clean filesystem (no journal replay).
- **Runtime scenario on a mutable install:** the same setting changes, to show equal behaviour; `recab` is present and `recab status` says this is not an A/B system.
- **Checks recab runs on itself** (in place of host tests): the re-read of `other.json` after writing it (section 7); the mount check of `/run/recab/booted` before every read (section 5); after every copy and update, both entries of the written slot exist and name files that are on the ESP (`bootable`, `tools/recab/src/boot.rs:162-165`, extended to the second entry).

Points that only a boot can settle, to check first: systemd and OpenRC both start cleanly with an overlay on `/etc` mounted by the initramfs; both shut down cleanly with it, leaving `/var` (which the overlay pins) unmounted or read-only and marked clean; `systemd-sysusers` and `sshd-keygen` behave once un-skipped; busybox `mount` passes the four overlay options through on both kernels (6.18 and 7.3); the trust-store paths in section 4 match the built images; renaming a directory that exists only in the root's `/etc` returns EXDEV on overlayfs with `redirect_dir=off` (tools copy instead; none of the tested settings do this).

## Owner decisions

- **D1. Is `/etc` as a whole the computer's settings, writable and shared by both roots through one overlay?** Recommended: yes. It is the only option here that makes passwords, hostname and time zone work unchanged on both init systems and on musl, and it needs no merge code. It brings back an overlay, but not the older per-root one. If no: option 5 (mutable as default) is the fallback, and A/B keeps the limit.
- **D2. May recab's contract grow by this?** New REQ-7 (settings), two files (`other.json`, `requests`), four commands (`other-check`, `other-written`, `settings reset`, `settings restore`), three flags (`--discard-changes`, `--fresh`, `--reinstall`), a saved copy of the settings per update, and the runtime policy applied to the other root at every copy and update. Recommended: yes; each one closes a finding or a review point.
- **D3. A second boot entry per root that starts with the shipped settings and today's accounts?** Recommended: yes. Without it a bad `/etc` edit has no way back except the live medium. Its security effect: it accepts current passwords; only when a stored account file is damaged does it fall back to the root's own, older ones. Alternative: no entry, document repair from the live ISO.
- **D4. A hand-changed other root: refuse (override `--discard-changes`), or only warn?** Recommended: refuse. The GUI turns it into a question.
- **D5. `/etc/fstab`: stays the root's file (edits on the running system are set aside at the next boot, with a prominent notice), or becomes a shared setting?** Two ways to share it: drop the root line from the A/B fstab, or have the initramfs rewrite the root line of the stored fstab at each boot. Recommended: stays the root's for the first release; pick a shared form after a boot test of both inits.
- **D6. Rollback meaning.** With shared settings, starting the previous root keeps today's passwords, Wi-Fi and users; it does not bring back old settings by itself. `recab settings restore` brings back the settings saved before the update. Recommended: accept and say it in the docs ("the previous system, with your current settings; restore the saved settings if the update changed them").
- **D7. Until this ships:** state the limit plainly in the 1.0 release notes now (the audit's step 3) rather than switching the default to mutable. Recommended: yes.
- **D8 (new, also decides the same question for topics 12, 14, 17, 23 and 24). Do recab and the recab app ship in the base?** Recommended: yes. It is the only way the new recab reaches installed 1.0 A/B systems, and this design must not ship without it. Cost: a mutable install carries an unused recab binary and app program (no menu entry, no service). A later release, applied by the new Recipe, could move them into a package that only A/B roots have; that is not designed here. If no: installed 1.0 A/B systems need a reinstall to get any of this.
- **D9 (new). The retired policy files on the first updated root: leave them for one cycle, or hide them at once?** Recommended: leave them; they do what they did on 1.0 and go at the next copy or update. Alternative: the new `recab started` deletes them through the writable `/etc` at first boot. That puts three recab-made whiteouts and a frozen copy of `conf.d/hwclock` into the user's settings for good, so it is not recommended.
- **D10 (new). The certificate store always starts from the root's bundle at boot; on LevitateOS a boot unit adds the user's anchors again; on AcornOS a local CA stays a system change.** Recommended: yes. Alternative: keep the generated store as a setting and only report it in `recab compare`; that leaves CA removals of later releases without effect on machines where the store was ever rewritten.

## Dependencies and rough size

- Needs: D8 before anything ships. The update that delivers it needs the release pipeline and signing-key topics to be in a state where a release can be published.
- Shares code with the update-path topic (RAB-05 guard, RAB-08 shared lock): `other.json`, `other-check`, `other-written` and the lock should be built together. Shares the two-entries-per-slot change with the boot-chain topic (12), which also rewrites how entries name their boot files.
- Unblocks: the "survives a week" stage in `docs/release-readiness.md`, the AcornOS update scenario (it should run with this in place), the installer and login-screen settings work (guest and autologin toggles), and the docs corrections for A/B.
- Related, not solved here: boot robustness (RAB-02, RAB-06, RAB-07), recab checks without unit tests (RAB-15; this note only adds scenario steps and self-checks), GUI schema check (RAB-19, touched by the schema bump and made harmless by D8, because the app now arrives with its recab).
- Size: **L** (recinit template, recab copy/update/status/entries/settings commands, Recipe account route, builder layers, GUI, docs, four new scenarios on two OSes).

## Review response

Two reviewers, 21 points. Each line: the point, then what was done. Code was read for every point.

Reviewer 0:

- **Major. The shipped-settings entry is a login bypass with install-time passwords.** Accepted. The reasoning holds: in that boot the upper was an empty tmpfs, so `passwd` and `shadow` were the root's. The initramfs now copies the checked account files from the stored upper (section 3). D3 and section 9a state the remaining case, and "Installed 1.0 systems" says the 1.0 previous root accepts its old passwords.
- **Major. Copy and update remove only the normal entry.** Accepted. `remove_entry` removes one file (`boot.rs:146-160`). A slot's two entries are now removed together and written together as the last step (section 9a). What stays when a 1.0 recab runs from the 1.0 previous root is stated in "Installed 1.0 systems". A scenario step checks both entries are gone after an interrupted run.
- **Major. Overlay options not pinned.** Accepted. The kconfig sets only `CONFIG_OVERLAY_FS=y` (`_shared/kconfig:213`). The four options are in the mount line (section 3), with a scenario check. `uuid=null` was considered and not taken: the upper's filesystem never changes and nothing checks the lower's identity with `index=off`.
- **Major. The obsolete drop-ins and hwclock block stay in installed roots.** Accepted, with one correction and one part declined. The policy now has a retired list, applied to the other root at every copy and update (section 10). Correction: the reviewer says the policy "runs at recab package install, which happens in the other root during apply-release". It does not. recab is not a package of the installed system; `Policy::check` is called only from `package.rs:106` (`install-unit`, run by recsetup at install, `plan.rs:656-663`) and `immutable.rs:156`. So the first updated root keeps the leftovers for one cycle (section 10, D9). Declined: moving the kept drop-ins to `/usr/lib/systemd/system`. That would make the base of every mutable install carry A/B policy. The reviewer's lesser option is taken instead: the kept drop-ins are on the from-root list (section 4).
- **Major. The "read `/` when the bind is missing" fallback can skip `/etc` silently.** Accepted. `boundaries` makes every mount point under the source a boundary (`filesystem.rs:451-465`). The fallback is gone: recab verifies the bind from mountinfo and makes it itself when missing (section 5); the initramfs mounts the overlay only after the bind (section 3).
- **Minor. Copied-up shipped files freeze; the list has six paths.** Accepted. Generated trust stores are removed from the upper at every boot (section 4, D10); compare lists whiteouts and opaque folders (section 6); `recab settings reset` is the way back (section 4b).
- **Minor. The history claim about commit `371a7ef`.** Accepted. The commit removed a guard, not the mount (`git -C tools/recinit show 371a7ef`, the removed lines around "an older writable /etc overlay must be explicitly adopted"). The Problem section is corrected.
- **Minor. Accounts that exist only in the upper are missing in the rescue boot.** Accepted. Solved by the account copy (section 3), and new system accounts are also written to the root's own files (section 6).
- **Minor. Order of the recreate path against the guard; write-time refusals.** Accepted. Section 8 states the order and covers `sync.rs:690-697` and `:821-823`.
- **Minor. "Entries have `editor 0`" wording; shutdown with `/var` pinned.** Accepted. Wording fixed in section 9a (`entry.rs:204-215` writes it to `loader.conf`). Clean shutdown is in the boot points and is a scenario check.

Reviewer 1:

- **Major. A half-written root can start through the shipped-settings entry.** Accepted. Same change as reviewer 0's second point; the interrupted-copy scenario step is added.
- **Major. The recovery boot hides the stored account files.** Accepted. The account files are copied into the temporary upper; new system accounts go to both places; the scenario logs in as a later-made user (sections 3, 6, Verification). The alternative (the stored upper as a read-only middle layer) was not taken: it would also bring the broken file back.
- **Major. Installed 1.0 systems keep the old drop-ins.** Accepted. Section 10 says what removes them and when; `machine-state-1.0` checks both states.
- **Major. Rollback no longer protects settings.** Accepted. `recab update` saves the upper before step 2 and `recab settings restore` brings it back at the next boot (section 9b, D6).
- **Major. Generated trust stores and opaque or whiteout entries freeze across releases.** Accepted. Section 4 (trust stores start from the root's bundle at each boot; LevitateOS adds the user's anchors again), section 6 (compare lists all three kinds, update prints them).
- **Minor. Pin the overlay options.** Accepted. Section 3; the xattr check is in `machine-state`.
- **Minor. Bind fails but overlay mounts.** Accepted. Sections 3 and 5. The suggested refusal with an override was not needed: recab can make the bind itself, so there is nothing to refuse.
- **Minor. The fingerprint can be washed out and uses mtime.** Accepted. ctime and inode number; `other-check` before Recipe writes; a flag that only an overwrite clears (section 7).
- **Minor. `recab update` writes the running `/etc` in step 3; race with `passwd`.** Accepted. The `other_left` text changes; Recipe takes the account lock (section 6). Recipe already writes by temporary file and rename (`system.rs:1431-1447`).
- **Minor. A set-aside fstab surprises the user.** Accepted in part. Status and the app show it prominently with the way forward (section 4). D5 stays open, now with a second way to share fstab; it needs a boot test first.
- **Minor. Shutdown with `/var` held by the overlay.** Accepted. Boot points and the shutdown scenario check.

Found while checking, not raised by a reviewer:

- recab and its app are not in the base, so "the new `recab started`" would never have run on an updated 1.0 system. New Problem subsection, section 12, D8.
- The from-root list was a file in `usr/lib/recab/`, which the base leaves out and no update step writes. It is now part of the initramfs (sections 2 and 4).
- The planned host tests are replaced by scenario steps and self-checks (Verification); the repository has no unit tests.
