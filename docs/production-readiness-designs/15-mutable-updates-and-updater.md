# Mutable updates and the Updater

Findings covered: OS-12 (high), OS-14 (high), OS-20 (medium), ACO-14 (medium), OS-31 (medium), OS-37 (low), OS-38 (low), OS-39 (low), OS-40 (low), OS-41 (low), OS-42 (low)

## Problem

### OS-12: a mutable update rewrites the running root with no commit point

The flow is `recupdate apply` (`tools/recupdate/src/apply.rs:190-326`):

1. Fetch and verify the release into `/var/cache/recupdate/<serial>`.
2. Write the intent record `/var/lib/recupdate/applying.json` (`:272-280`).
3. Run `recipe --system apply-release <folder>` on `/` (`:288-297`).
4. Add the new kernel as the default boot entry (`:302-311`, `boot.rs:463-512`).
5. Remove the intent record (`:313-314`).

What step 3 does to `/`:

- The base archive is unpacked into a staging folder in the root, `/.recipe-apply-release` (`tools/recipe/src/release.rs:351-359`, `release_route.rs:182-188`). **Correction to the audit:** the base is staged already. The problem is how the staged tree is put in place.
- `system::apply` (`tools/recipe/src/system.rs:1516-1691`) then works in place:
  - It removes old files first (`:1518-1526`).
  - It writes the account files.
  - It moves each staged file over its final path one by one (`move_payload`, `:1470-1494`).
  - It flushes the filesystem once, at the very end (`sync_root`, `:1496-1509`, called at `:1683-1690`).
- So there is no point at which "everything new is on disk" before the first old file goes. A power cut can leave:
  - old files removed and their replacements missing;
  - renamed files whose data never reached the disk (ext4 only flushes on rename when a file is replaced, not for new names);
  - a userland with mixed versions. An example is a new systemd binary next to an old `libsystemd-shared-*.so`. With that, PID 1 cannot start.
- The mutable layout is one ext4 root plus the ESP (`tools/recpart/src/policy.rs:90`, `:28-35`). `/var`, the cache, the intent record and the staging folder all live on that root.
- The previous kernel entry boots the same root (`boot.rs:12-17`), so it does not help when userland is broken. `docs/release-engineering.md:146-150` accepts this.
- Recovery from a live medium is not possible with today's tools:
  - `recupdate apply` has no `--root`. It reads `/proc/cmdline` and the running system's state.
  - `recipe --system --root /mnt apply-release` works, but it only keeps the previous kernel's modules on the running route (`release_route.rs:192-194`). The previous kernel's boot entry is still the default (step 4 had not run), so a rescue with `--root` would remove the modules that entry needs.
  - Recipe only reads its step record on the running route (`release_route.rs:318`, `:342-348`).
- Topic 09 (`09-recipe-root-safety.md`, REC-16) designs a two-phase `system::apply` with a journal and `recipe --system recover`. It leaves the rescue page to this topic. This design builds on that journal and adds nothing that duplicates it.

### OS-14: the Updater has never run

- `tools/gui/updater/README.md:80-87` says: "Not run: the app was never started ... it compiled and nothing more." It has two commits (`9e77b6e`, `f525d5d`).
- The 2026-11-17 update run used the CLI only. Topic 03 notes that it was a manual run and cannot be repeated.
- The 1.0 Updater, as shipped, is the button 1.0 mutable users will press for 1.0 to 1.1. Whatever is fixed here, the 1.0 app has to be tested as it is.

### OS-20: the installer trusts the medium

- recstrap's guards check that the rootfs exists, is a file, lies outside the target, is EROFS, and that the kernel supports EROFS (`tools/recstrap/src/bin/recstrap/guards.rs:240-300`). It then copies (`rootfs.rs:23-60`). Nothing compares the image with the record of what the build produced.
- The ISO carries `release-set.json` at its root (`distro/builder/src/release.rs:251-260`). It holds the SHA-256 and length of `live/filesystem.erofs`, `boot/vmlinuz` and `boot/initramfs-installed.img` (`distro/contract/docs/releases.md:1-18`). recsetup's boot step copies the kernel and initramfs from the medium without a check either.
- A badly written USB stick gives a half-broken install with no clear cause.

### OS-31: no space checks, and the cache stays

- There is no `statvfs` anywhere in `tools/recupdate/src`. `into_cache` (`fetch.rs:81-116`) downloads about 1 GB.
- Old serial folders are removed only on the next fetch (`:103-114`). After a successful apply, the folder stays (`apply.rs:313-314` only removes the intent record).
- On mutable, the cache and the staged base share the root's filesystem. The peak is roughly download + unpacked base, and nothing estimates it.
- The boot step copies the kernel and initramfs to the ESP before it prunes older entries (`boot.rs:483-510`, prune at `:548`). It has no space check either.

### OS-37: `fetch-parts --from` hashes one file and unpacks another

- `parts.rs:157-180` stats and hashes `<from>/<name>.tar.zst` by path. `unpack` then opens the path again (`:198`, `:284-289`).
- Whoever can write to the `--from` folder can swap or rewrite the file between the two steps. A part is unpacked as root into Recipe's package cache.
- The network path downloads into the root-owned cache folder, so it is not affected.

### OS-38: link checks are lexical

`link_stays_inside` (`parts.rs:262-279`) counts depth along the target's text. A chain passes it:

- `a/l1 -> ..` resolves to the cache root, depth 0. It is accepted.
- `a/l2 -> l1/..` reaches depth 2 and then 1. It is accepted, but it resolves to the parent of the cache root.

Nothing is written through links (`make_dirs` refuses them, files open with `O_NOFOLLOW`), so the result is a link that points outside. It matters only to code that later follows it, and it needs a signed part.

### OS-39: offline, the Updater loses "Finish the update"

- `check::report()` calls `load_channel()` before it builds the report (`check.rs:14-19`). Offline, `check --json` exits non-zero, so the `interrupted` field never reaches the Updater.
- `notice` returns early offline and leaves the old `available.json` as it was (`check.rs:111-120`).
- The Updater builds its first screen from `available.json` and `release.json` only (`tools/gui/kit/release.cpp:157-222`). So after an offline interruption it does not show "Finish the update".
- Yet `recupdate apply` can resume from the cache without the network (`apply.rs:204-224`).

### ACO-14 and OS-40: the AcornOS notice runs at 02:00 or never

- On OpenRC the notice is `/etc/periodic/daily/recupdate-notice` (`distro/builder/os-recipes/install-tools.rhai:181`, `tools/recupdate/dist/recupdate-notice.periodic:1-5`).
- BusyBox crond runs it from Alpine's stock root crontab at 02:00. That crontab comes from Alpine's package, not from this repository; I did not check its exact text here.
- A laptop that is off at night never checks.
- On both inits, `notify-user` runs once at session start (`tools/recupdate/dist/recupdate-notify.desktop`). A notice written after login waits for the next login.
- systemd's timer already catches up (`recupdate-notice.timer`: `Persistent=true`).

### OS-41: pkexec runs whatever `recupdate` is first on PATH

- **Correction to the audit:** `kit/release.cpp:69-72` only sets the default name. The pkexec call is made in `tools/gui/updater/src/client.cpp:7-9` and `:13-18`, which pass that bare name to `pkexec`. The reboot is passed as a bare `reboot` too.
- pkexec looks a bare name up in the caller's PATH. If that finds a different file, it does not match the action's `exec.path` (`/usr/bin/recupdate`, `updater/data/org.levitateos.updater.policy`). polkit then falls back to the generic exec action, which asks for the admin password with a generic message. A program in `~/bin` gets root as soon as the person types the password, believing it is the Updater.

### OS-42: the daily network job runs as full root

- `recupdate-notice.service` has no `User=` and no sandboxing (`tools/recupdate/dist/recupdate-notice.service:1-8`).
- The OpenRC periodic job runs as root too.
- The job does HTTPS, HTTP parsing and JSON parsing of data from the network. It needs root for one thing only: writing `/var/lib/recupdate/available.json`.

## Constraints and prior decisions

- Recipe applies the release. Ginux stays out of this path. No Flatpak.
- No AI model is called. Failure texts give facts and the way forward, and the Updater keeps "Copy for agent".
- Nothing is downloaded or applied without the user asking (`release-engineering.md` section 7). Finishing a file commit that the user already started is not a new apply (D2).
- No version switches for unreleased formats. But 1.0 systems exist, and their first update is applied by 1.0's `recupdate` and Recipe (topic 09, "Installed 1.0 systems"; topic 03, point 2).
- AcornOS stays small and musl. Nothing here adds a package to it. `su` and BusyBox crond are already there.
- Every gate has an override, except physical limits (there is no override for a full ESP).
- CI runs quick checks only. Scenarios run locally in libvirt session domains.
- Topic 09's journal, `recover`, the generalised `adopt_written` and the Recipe space check (its D5) are taken as given. This design does not redesign them.

## Options considered

1. **Document the live-medium rescue only.** This is cheap, but it leaves every power cut to a manual rescue, and today's tools cannot do one (see above). It is kept as the last resort.
2. **A full second copy of `/usr` with a symlink swap.** The base also writes `/etc` and other top-level paths, and that layout would turn mutable into A/B-lite. Rejected: A/B already exists, and "mutable" means one root.
3. **Filesystem snapshots (btrfs).** The root is ext4 (`policy.rs:28-35`), and changing the filesystem is a reinstall. Rejected.
4. **Finish the interrupted commit from an early service in the root.** systemd or OpenRC may be the broken part, so it runs too late. Rejected in favour of the initramfs.
5. **Finish the whole update automatically at boot (groups, effects, boot entry).** The group step needs the network (`rec-apps` downloads), and it runs code that should have the user's attention. Rejected. Only the file-level journal is finished at boot (D2).
6. **Recommended: topic 09's journal for every step, a journal finish in the installed initramfs, `recupdate apply --root` for the medium rescue, and gates before the first change.** Details below.

For OS-42: a dedicated account owning `/var/lib/recupdate` would let that account replace root's `applying.json`. A separate folder would change the path every app reads. Rejected in favour of a privilege-dropped child (D4).

## Design

### 1. The commit point for a mutable update (OS-12)

**a. Every write of the update goes through topic 09's two-phase `system::apply`.**

- The base step stages into `/.recipe-apply-release` as today. Each file is moved to its `.recipe-write-NAME` temp beside the final path (topic 09, staging phase).
- One `syncfs` makes the staged tree durable.
- Only then does the journal turn `committing`. Renames come first, removals last, the receipt after that.
- The groups step and any later `recipe --system` change use the same path.
- The window in which the root is mixed shrinks to the rename phase. More important, it becomes recoverable from the journal alone.

**b. The installed initramfs finishes a committing journal before userland starts.** In `tools/recinit/templates/init_installed.template`, after the root is mounted (`:143-144`) and only when the root is not A/B (no `recab.immutable` on the command line):

```sh
if [ -e {{NEWROOT}}/usr/lib/recipe/change.json ]; then
    if busybox mount -o remount,rw {{NEWROOT}}; then
        {{NEWROOT}}/usr/bin/recipe --system --root {{NEWROOT}} recover --boot \
            || msg "An interrupted system change could not be finished; see /var/log/recipe-recover.log"
        busybox mount -o remount,ro {{NEWROOT}} \
            || msg "Could not make the root read-only again; the boot goes on"
    else
        msg "An interrupted system change is recorded, but the root could not be made writable; the boot goes on without finishing it"
    fi
fi
```

- The journal path is topic 09's: `usr/lib/recipe/change.json` (`09-recipe-root-safety.md:202`). It is on the root and readable without `/var` mounted, which is true on mutable.
- No step calls `fail`. `fail` opens an emergency shell or reboots (`init_installed.template:28-37`), and this hook must never stop the boot. Every failure only logs with `msg`.
- `recipe` is a static musl program (`install-tools.rhai:1-6`). So it runs whatever state glibc, musl or systemd are in.
- It is a single file replaced by rename after a flush, so it is either the old or the new version, never torn. If the new Recipe meets the old one's journal, topic 09's schema rule (its D7) covers the journal like any other versioned record.
- `recover --boot` is topic 09's `recover`:
  - In `staging`, it undoes.
  - In `committing`, it finishes.
  - If a path is neither old nor new, it stops and changes nothing more.
  - `--boot` only adds a log file and a marker that the Updater and `notify-user` read through `recupdate status`.
  - **These paths are tied to `--root`.** Today Recipe puts its state under `default_package_root()`, which is always the running system's `/var/lib/recipe` (`metadata.rs:42-44`), and its change lock under that (`system_route.rs:374-379`, `:1047-1052`). In the initramfs that is the initramfs's own `/var`, so the marker would be lost. So `recover` takes its lock at `DIR/var/lib/recipe/system-producer/change.lock`, and `--boot` writes `DIR/var/log/recipe-recover.log` and `DIR/var/lib/recipe/recovered-at-boot`. In the initramfs `DIR` is `{{NEWROOT}}`; once booted these are the root's own `/var/...`. The same rule holds for `apply-release --base-only` (section d). Recab's `--root` route on the other A/B slot keeps today's paths.
- It never fetches, never runs effects and never touches the boot entry.
- The boot continues whatever the result. A root that still does not start is the medium rescue's case (d).

**c. What the user sees after a cut.**

- The previous kernel entry is still the default, because step 4 had not run.
- The base the kernel boots into is whole: either the old one (cut before the commit) or the new one (finished by the initramfs). In both cases the running kernel's modules are there, because the base plan keeps them (`release_route.rs:192-205`).
- The intent record is still there. `recupdate status` reports `interrupted`. `notify-user` says "An update to LevitateOS 1.2 did not finish. Open Updater and press Finish the update." The Updater's first screen offers "Finish the update", offline too (section 4).
- `recupdate apply` resumes. Recipe's own step record skips the base if it is recorded, and redoes the groups and effects. Then step 4 runs.

**d. The medium rescue: `recupdate apply --root DIR`.**

For a root that does not start even so: the cut came during the 1.0 to 1.1 update, which has no journal, or the journal could not be finished.

- `--root DIR` is valid only for a mutable root, checked with the same `require_mutable` facts read from `DIR` instead of `/`. It needs the ESP mounted at `DIR/boot`.
- It reads `DIR/var/lib/recupdate/applying.json`. With no intent record there is nothing to finish, and it says so.
- It verifies the cached folder with the **medium's** keys. The medium's release must be the interrupted serial or newer, and its os-release `ID` must match.
- It runs `recipe --system --root DIR apply-release <folder> --base-only --keep-kernel <release> --repair-base`:
  - `--keep-kernel` is a new flag. On the running route it defaults to `uname -r` as today. `RECIPE_KERNEL_RELEASE` stays only as the test override it is.
  - The release is the kernel release of the loader's default entry. It is read from that entry's initramfs through `recinit::installed::inspect_installed` (the `recab-kernel-release=` line, `init_installed.template:8`).
  - Recipe first runs `recover` on that root (topic 09), so a journal is finished or undone before the apply.
  - `--base-only` is a new flag. It runs the base step and records it in the step record, and stops. Groups and effects are left for "Finish the update" on the booted system. They need the network and build in Recipe's state folder, which on the live medium is in RAM. With `--root`, the step record and lock are under `DIR/var/lib/recipe` (section b), so the booted system's resume sees the base as done.
  - `--repair-base` is described below.
- The boot step works against `DIR/boot`. The "booted" entry is the loader's default entry (`LoaderEntryDefault`, else `loader.conf`), not `/proc/cmdline`. EFI variables are written from the live system, which is the same machine.
- The intent record stays at step `apply-release`, so the booted system still shows "Finish the update". The resume there skips the base (step record), runs groups and effects, and then the boot step. The boot step treats its own entry, already installed and default, as done.
- So after the rescue the system boots the new kernel and the new base, like any update cut after its base step (section c).

**`--repair-base`: finishing a cut that had no journal.** A cut 1.0 update leaves a state that topic 09's generalised retry cannot always adopt:

- 1.0's `system::apply` removes and recreates an owned symlink (`system.rs:1588-1593`) and an owned hardlink (`:1650-1661`) in two steps. The old receipt is still in place after a cut.
- `adopt_written` takes a path only when it matches the incoming entry exactly (`:1192-1236`). A path that is missing, or matches neither version, is not taken.
- `reconcile` then stops with "administrator edit or damaged owned file at {path}" (`:726-736`). `edited_config` does not allow it under `/usr`. Unowned new names are fine, since the base branch replaces them outside `etc/`. Owned paths are not.

The fix:

- `recipe --system apply-release <folder> --repair-base` applies to the base package only. A base-owned path outside `etc/` that is missing, or matches neither the old receipt's entry nor the release's entry, is written from the verified release. Every such path is listed in the output and in `/var/log/recipe-repair.log` (under `--root`, `DIR/var/log/...`).
- Paths under `etc/` stay protected as today: an administrator's edit is kept.
- It acts only when there is no journal. With a journal, `recover` decides, as topic 09 says.
- `recupdate apply --root` always passes it. The running `recupdate apply` passes it when the intent record names the same serial as the verified cached release. That is a resume of an update the user already started, from a signed source.
- When Recipe refuses a base path for this reason and `--repair-base` was not given, the message says how to go on: "This looks like an update that was cut off before 1.1 added journals. Run `recupdate apply` again; if this message stays, run `recipe --system apply-release /var/cache/recupdate/<serial> --repair-base`, then `recupdate apply`." The second form is for a rerun under a 1.0 `recupdate`, which has no such flag.
- The scenario `interrupted-update` cuts a 1.0 update between the remove and the recreate of an owned symlink (Verification).

The rescue page (`tools/recupdate/RESCUE.md`, also on the website) gives these steps in full:

1. Boot an install medium of the release being applied, or newer.
2. Open a shell (dependency on topic 11).
3. `mount /dev/<root> /mnt`, then `mount /dev/<esp> /mnt/boot`.
4. `recupdate apply --root /mnt`.
5. `umount -R /mnt`, then restart.

The Updater's failure text and `recupdate apply`'s failure line end with the page's address.

**e. Gates before the first change.** All are checked in `apply` before the fetch, and none of them changes anything.

- **Power** (D3). If a battery in `/sys/class/power_supply/*` (`type=Battery`) is `Discharging` and below 30 %, it refuses: "This computer is on battery at 22 %. An update rewrites this system's one root; plug in the charger first, or run `recupdate apply --on-battery`." The Updater shows the same text with a "Check again" button.
- **Space** (section 3).
- **Mode.** No change: A/B is refused with the pointer to `recab update`.

**f. The Updater's words.** The one-root sentence stays on every Before page, not only "until an install has finished through this app" (README `:11-14`, D9). It gains: "If the power is cut while files are being replaced, the next start finishes the replacement. If the computer then still does not start, the rescue page explains how to finish the update from the install medium."

### 2. The Updater is run, and stays runnable (OS-14)

- The app gains the `--shots` story mode the other apps have (kit `helpstory.*`, built only with `LEVITATE_STORIES=ON`, so it is not in shipped programs). Its stand-ins are named as such: `RECUPDATE_BIN=tools/gui/updater/stand-ins/recupdate-stand-in`. They give a scripted `check`, `status`, `apply --json` and `reboot`. Every screen is photographed:
  - first screen up to date;
  - available;
  - Before page;
  - each apply step with progress;
  - done and restart;
  - failed with "Copy for agent";
  - interrupted online;
  - interrupted offline;
  - battery refusal;
  - space refusal.
  This proves rendering and state handling only, and its README says so.
- The real proof is the VM scenarios in Verification. They run the 1.0 Updater as shipped and the new one, against a local signed channel, in a libvirt session domain. The keyboard is driven with `virsh send-key`, and the outcome is checked by system state, not by pixels.
- Any defect found in the 1.0 app goes into the 1.1 release notes with the CLI way (`sudo recupdate apply`). It cannot be fixed on 1.0 systems before their first update.
- **How a new Updater reaches an installed system.** Today it does not. The Updater is not in `base.tar.zst`. The builder puts it in recsetup's mutable-only tree on the medium (`distro/builder/src/desktop_apps.rs:22-28`, `recstrap/src/lib.rs:20`), and the mutable boot step copies it in at install. No update replaces it, and every fix in this topic to the app (sections 4 and 9) would stay off 1.0 systems until a reinstall. The design therefore moves the Updater's files into the base (D11):
  - The base carries `usr/bin/updater-gui`, its desktop entry, icon and polkit action, on both modes.
  - On 1.0 mutable systems these paths hold unowned files from the install. The base branch of `reconcile` replaces an unowned file outside `etc/` with the release's (`system.rs:808-820`, whose comment already names "the installer's recab" as such a case). So the 1.0-to-1.1 update delivers the new Updater.
  - On A/B the Updater appears for the first time. When `status` says `"mode":"ab"`, it shows one page: "This system updates with Recab. Open Recab" with a button that starts `recab-gui`. It never runs `apply` there (`recupdate` refuses A/B anyway).
  - `MUTABLE_DESKTOP_APP_FILES` and its check in `desktop_apps.rs` lose the Updater. The mutable-only tree is then empty, and the boot step skips it as it already does when it is missing.
  - If D11 is declined: the release notes say plainly that the Updater fixes reach only systems installed from the 1.1 medium or newer. 1.0 mutable users keep the 1.0 app and get the CLI way.

### 3. Space and cache (OS-31)

**Manifest.**

- `Archive` and `Part` gain `unpacked_size` (bytes of the tree), written by the builder (`distro/builder/src/update_release.rs`).
- Old readers ignore unknown fields: recupdate's `Manifest` has no `deny_unknown_fields`, and neither has Recipe's (`grep` finds none).
- A manifest without the field (1.0, 1.1 built before this) counts 4 × `size`.

**Checks** (all with `statvfs` on the target folder, `f_bavail * f_frsize`):

| Where | Needs | On failure |
|---|---|---|
| `fetch` and `apply`'s fetch | the sum of archives not yet complete, minus partial bytes, + 64 MiB, on the cache's filesystem | "The release needs 1.2 GiB free in /var/cache/recupdate and 0.4 GiB is free. Free some space, or run again with --no-space-check." Nothing is downloaded. |
| `apply` (mutable), before fetching | the above + `base.unpacked_size` × 1.05 + 256 MiB, on the root's filesystem. These are the same filesystem on mutable; if `st_dev` differs, each is checked separately | the same form of message, naming `/`, before any download |
| `fetch-parts` | parts not yet present: `size` + `unpacked_size`, on the Recipe cache's filesystem | the same form |
| boot step | `vmlinuz` + `initramfs.img` as unpacked in `/run/recupdate/boot-files`, + 1 MiB, on the ESP | First, remove this system's entries that are neither booted, default nor new (the subset of `prune` that is safe before install), then check again. If there is still too little: "The EFI system partition (/boot) has 38 MiB free and the new kernel needs 74 MiB. Nothing on it was changed; the update is recorded, run `recupdate apply` again after freeing space there." No override: the copy cannot fit. |

Recipe's own check before staging (topic 09, D5) stays. It covers changes that do not come through recupdate.

**Cleanup.**

- `apply` removes `<cache>/<serial>` after step 5. Only then: the intent record no longer names it.
- A new `recupdate clean` (root) takes the apply lock. It removes every serial folder that no intent record names, and every `*.part` file. It keeps the parts' done records, which are small and which `is_present` needs.
- `notice`, in its root parent, removes serial folders with serial ≤ the installed serial that no intent names. This is what clears the cache that 1.0's tools leave after the first update, and it is also how A/B systems are cleaned.
- **recab is not changed for this.** recab is not in `base.tar.zst`. recsetup copies the live medium's `/usr/bin/recab` into an A/B system at install (`recsetup/plan.rs:626-637`), so an update keeps the 1.0 recab. A `recupdate clean` call added to `recab update` would never reach 1.0 A/B systems. `recupdate` is in the base, so the `notice` rule reaches them: once the system runs the new slot, the installed serial is the new one and the next daily notice removes the folder. Until that reboot the folder stays, which is what a rollback or a retry wants.

### 4. Local status without the network (OS-39)

- New `recupdate status --json`. It needs no privileges and no network:

  ```json
  {"schema":1,"os":"levitateos","installed":{"version":"1.1","serial":4},
   "interrupted":null | {"version":"1.2","serial":5,"step":"apply-release"|"boot","cached":true},
   "recovered_at_boot":null | {"at":"<RFC 3339>","result":"finished"|"undone"|"stopped","log":"/var/log/recipe-recover.log"},
   "last_check":null | <the available.json object>,
   "power":{"on_battery":true,"percent":22},
   "space":{"root_free":123,"cache_free":123},
   "mode":"mutable"|"ab"}
  ```

  `cached: true` means `apply` can finish without the network. It is a cheap check, because every Updater and Recab refresh runs `status`: `release.json` and its signature are present and the signature verifies (a few KiB), and every archive file is present with the manifest's size. It never hashes the archives. `apply` keeps the full `verify_fetched` (`apply.rs:211`).
- `check` stays as specified (exit non-zero when the channel fails), and still includes `interrupted` when it succeeds.
- `notify-user` reads the same local facts in-process. It notifies "did not finish" once per intent serial, and "finished at boot" or "could not finish at boot" once per marker.
- The kit's `ReleaseCheck::readFile` (`kit/release.cpp:157-222`) runs `recupdate status --json` instead of reading the two files itself. One program owns the files. Every app keeps the same "last check" behaviour, and the Updater gets `interrupted` and the gates from it.
- The Updater shows "Finish the update" whenever `status` says `interrupted`, whatever an explicit "Check" returned. It also says "No network is needed" when `cached` is true.

### 5. Notice catch-up on AcornOS, and in open sessions (ACO-14, OS-40)

- `recupdate notice --if-older-than 20h` exits at once, with no network, when `available.json`'s `checked_at` is younger than 20 hours.
- On OpenRC, `/etc/periodic/hourly/recupdate-notice` replaces the daily file. It sleeps a random 0 to 600 s (Alpine runs hourly jobs at minute 0 on every machine), then runs the line above.
  - A machine that is on for an hour at any time of day is checked within that hour once the last check is 20 hours old.
  - Offline, each hourly attempt fails at once. That is cheap and needs no stamp of its own.
- systemd keeps its timer (`Persistent=true` already catches up at boot) and runs the same command, so both inits share one rule.
- `notify-user --watch` (the autostart entry's new command line) sends what is new at start. It then keeps watching `available.json`, the intent record and the boot marker with inotify, falling back to a check every 30 minutes, until the session ends. A notice written after login now reaches the open session on both inits (D5).

### 6. The daily job loses its privileges (OS-42)

`recupdate notice` (and `check` when run as root) splits into two processes:

1. **Parent (root).**
   - Reads os-release, the installed release, the keys folder and the intent record.
   - Does the cache cleanup.
   - Forks the child and reads at most 64 KiB + 1 KiB from its pipe: channel file and signature, length-prefixed.
   - Verifies Ed25519 with the keys, parses, builds the report and writes `available.json`.
2. **Child.**
   - `prctl(PR_SET_NO_NEW_PRIVS)`, `setgroups([])`, `setgid`/`setuid` to `nobody` (65534, present on both bases). It checks that `getuid() != 0` and exits if not.
   - Fetches the two files with the existing `get_bounded` limits and writes them to the pipe. Nothing else.

This works the same under systemd and OpenRC, keeps every path, and needs no new account (D4). On top of it, the unit gets defence in depth:

```ini
[Service]
Type=oneshot
ExecStart=/usr/bin/recupdate notice --if-older-than 20h
NoNewPrivileges=yes
ProtectSystem=strict
ReadWritePaths=/var/lib/recupdate /var/cache/recupdate
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectKernelLogs=yes
ProtectControlGroups=yes
ProtectClock=yes
ProtectHostname=yes
RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6
RestrictNamespaces=yes
RestrictRealtime=yes
LockPersonality=yes
MemoryDenyWriteExecute=yes
SystemCallArchitectures=native
SystemCallFilter=@system-service
CapabilityBoundingSet=CAP_SETUID CAP_SETGID
```

`CAP_DAC_OVERRIDE` is left out. The parent touches only root-owned paths: the state folder, the cache (`fetch.rs:84-87`) and the world-readable keys. Owner permissions are enough. `CAP_SETUID` and `CAP_SETGID` are what the child's drop to `nobody` needs (`setgroups` needs `CAP_SETGID`).

Downloads by `fetch` and `apply` still run as root into the root-owned cache. They run only when the person asks, under the admin password. Moving them behind the same child, with the parent passing an open file descriptor, is a follow-up and not needed for OS-42.

### 7. `fetch-parts` hardening (OS-37, OS-38)

- **OS-37.** For `--from`, the source is opened once with `O_NOFOLLOW`. It is copied into an unnamed root-only file in the parts cache folder (`O_TMPFILE`, mode 0600) and hashed during the copy. Unpacking reads that file from offset 0. The source path is never opened again. The copy is transient and costs one part's size, which the space check counts. The network path keeps unpacking from the root-owned cache file.
- **OS-38.** A link target is accepted only if:
  - it is relative;
  - after `.` is dropped, any `..` components form one leading run (`../../lib/x` is accepted, `l1/..` or `a/../b` is refused);
  - the leading run does not climb above the root from the link's folder (today's depth count).

  By induction this closes chains: the leading `..` run climbs through real folders only (`make_dirs` refuses link folders). Every later name that is itself a link was checked the same way from its own place, and no `..` follows a name.

  The builder's part writer gets the same check, so a part that would be refused is never published. Before the rule lands in `recupdate`, the builder's check is run once, locally, over the downloaded published 1.0 parts (Verification). If any link there fails it, the builder normalises that target before the next release.

### 8. The install checks its medium (OS-20)

- **recstrap.** A new guard step runs after the rootfs is found and before anything is copied:
  - When the rootfs is the medium's (found through `ROOTFS_SEARCH_PATHS`, `recinit/src/live.rs:97-100`), it reads `/run/live-media/release-set.json` and hashes the image file the handle points to. It compares length and SHA-256 with `artifacts.rootfs`.
  - It reports progress as a new `check` event (the TUI shows "Checking the medium").
  - On a mismatch: "The system image on this medium is damaged: live/filesystem.erofs has SHA-256 ab12…, the medium's release set says cd34…. Write the ISO to the USB stick again and check the download against its published SHA-256. To install anyway: `recstrap --skip-medium-check`."
  - If the medium has no release set: the same refusal, with the same override.
  - With an explicit `--rootfs FILE`: checked only when `--release-set FILE` is given, otherwise one line says it was not checked.
- **recsetup boot step.** Before it copies `boot/vmlinuz` and `boot/initramfs-installed.img` (`recsetup/request.rs:90`, `:143`), it compares them with `artifacts.kernel` and `artifacts.initramfs`. Mismatch messages take the same form, with `--skip-medium-check`.
- **Scope.** This protects against corruption, not tampering: `release-set.json` is not signed. Authenticity of the ISO is topic 02's and topic 11's. A separate "Check this medium" boot entry is not added (D6). The installer does the check every time, and that is the moment it matters.
- **Cost.** One extra read of about 1 GiB: roughly 10 to 30 s from USB 3, about a minute from USB 2.

### 9. Absolute programs for pkexec (OS-41)

- `UpdaterClient` resolves `recupdate` and `reboot` once, at start, by searching only `/usr/bin`, `/usr/sbin`, `/bin` and `/sbin` (root-owned folders), never `PATH`. It runs `/usr/bin/pkexec` by its absolute path and passes the absolute program path to it.
- **Shipped builds ignore the three variables** `RECUPDATE_BIN`, `UPDATER_GUI_REBOOT` and `UPDATER_GUI_ROOT_HELPER` (`client.cpp:7-9`, `:13-18`). Anyone who can drop a program in `~/bin` can also set variables in `~/.config/environment.d`, so honouring them, even as absolute paths, keeps the fake-prompt attack open. They are read only in builds with `LEVITATE_STORIES=ON`, which are never shipped (`desktop-apps.rhai:5-6`). That is the override for developers and stand-in runs.
- The same rule goes into the kit, so the Recipe and Recab apps get it (REC-38).
- The Before page's "command that runs" shows the absolute path.

## Changes by component

| File or module | Change |
|---|---|
| `tools/recipe/src/system.rs`, `src/bin/recipe/release_route.rs` | Topic 09's two-phase apply and `recover` (owned there). Here: `recover --boot` (log and marker), and the `apply-release` flags `--keep-kernel RELEASE` (default `uname -r` on the running route; required with `--root` when the root has a previous-kernel entry), `--base-only` and `--repair-base`. The refusal message for a damaged base path names `--repair-base`. |
| `tools/recipe/src/bin/recipe/metadata.rs`, `system_route.rs` | For `recover` and `apply-release --base-only`, the lock, step record, boot marker and logs live under `DIR` when `--root DIR` is given. |
| `tools/recinit/templates/init_installed.template` | Mutable branch: if `usr/lib/recipe/change.json` exists, remount read-write, run `recipe … recover --boot`, remount read-only; every failure logs with `msg` and the boot goes on. A/B branch unchanged. |
| `tools/recupdate/src/apply.rs` | `--root DIR` (runs `apply-release --base-only --repair-base`, leaves the intent at `apply-release`), `--on-battery`, `--no-space-check`. Passes `--repair-base` on a resume of the same serial. Gates before the fetch. Removes the cache folder after step 5. The failure line names the rescue page. |
| `tools/recupdate/src/boot.rs` | Root-relative operation (`DIR/boot`, default entry as the "booted" one when `--root` is set). Its own entry, already installed and default, counts as done. ESP space check with safe pruning first. |
| `tools/recupdate/src/fetch.rs` | Cache space check. `unpacked_size` read. |
| `tools/recupdate/src/check.rs` | `status` command (cheap `cached` check, `mode` field). `notice --if-older-than`. Privilege-split channel fetch. Cache cleanup in the parent. |
| `tools/recupdate/src/notify.rs` | `--watch` (inotify, 30-minute fallback). Notices for interrupted, finished at boot, could not finish. |
| `tools/recupdate/src/parts.rs` | One-handle copy-and-hash for `--from`. Leading-only `..` link rule. Space check. |
| `tools/recupdate/src/main.rs`, `README.md` | `status`, `clean`, new flags. |
| `tools/recupdate/RESCUE.md` (new), website page | The medium rescue. |
| `tools/recupdate/dist/recupdate-notice.service` | Hardening and the new command line. |
| `tools/recupdate/dist/recupdate-notice.periodic` | Becomes the hourly job with the age gate. |
| `tools/recupdate/dist/recupdate-notify.desktop` | `Exec=/usr/bin/recupdate notify-user --watch`. |
| `distro/builder/os-recipes/install-tools.rhai:178-181` | Install to `etc/periodic/hourly/recupdate-notice`. The daily path is no longer written, so the base drops it on update. |
| `distro/builder/src/update_release.rs` | `unpacked_size` for base, boot, recipes and parts. The part-link check. |
| `tools/recstrap/src/bin/recstrap/guards.rs`, `rootfs.rs`, `main.rs` | Medium check step, `check` event, `--skip-medium-check`, `--release-set`. Depends on `distro_contract::release` for the type (or a minimal reader of the same fields). |
| `tools/recstrap/src/bin/recsetup/…` (boot step) | Kernel and initramfs check against the release set. |
| install TUI (the installer app that shows strap events) | Shows "Checking the medium" with progress. |
| `tools/gui/kit/release.cpp`, `release.h` | `readFile` runs `recupdate status --json`. Absolute-path resolution for root-run programs. |
| `tools/gui/updater/src/{client,window,pages}.cpp`, `README.md` | Absolute paths; the env overrides read only in story builds. Finish from `status`. Battery and space screens. The one-root sentence always shown, with the rescue sentence. A one-page "This system updates with Recab" view when `status` says A/B (D11). `--shots` story and named stand-ins. "Not run" removed once the scenarios pass. |
| `distro/contract` (`MUTABLE_DESKTOP_APP_FILES`), `distro/builder/src/desktop_apps.rs`, the base recipe | With D11: the Updater's files go into the base instead of recsetup's mutable-only tree. |
| `docs/release-engineering.md` §6b, §10 | Commit point, boot finish, rescue, `status`, `clean`, new flags and fields. |

## Installed 1.0 systems

- **What the update delivers, and what it does not.** `recupdate`, Recipe, the installed initramfs, the notice units and the periodic file are all in `base.tar.zst`. Mutable systems get them through `recupdate apply`, A/B systems through `recab update` (topic 03). No reinstall is needed for these.
- **Two pieces are not in the base.** recab, which recsetup copies from the live medium into A/B systems (`recsetup/plan.rs:626-637`), and the Updater, which it copies from the mutable-only tree (`desktop_apps.rs:22-28`). An update keeps the 1.0 copies of both.
  - This design changes nothing in recab. The cache cleanup that once sat in `recab update` is done by `notice` instead (section 3). The Recab app gets the kit's path rule (section 9) only once the cross-cutting recab decision moves it into the base (README, "Open review points").
  - The Updater moves into the base (section 2, D11). Then the 1.0-to-1.1 update replaces the 1.0 app. If D11 is declined, the Updater fixes reach only systems installed from the 1.1 medium or newer, and the release notes say so.
- **The first update is applied by 1.0's code.** 1.0's `recupdate`, 1.0's Recipe (no journal), 1.0's initramfs (no finish at boot) and the 1.0 Updater (bare `recupdate` for pkexec, no `status`, no gates). So for 1.0 to 1.1 on mutable:
  - The 1.1 release notes say: plug in the charger, keep 6 GiB free on `/` (1.0 has no check), don't switch off during "Applying the release". If it is cut off, run `sudo recupdate apply` again. If that stops at "damaged owned file", run the command the message names (`--repair-base`). If the computer does not start, follow the rescue page with the **1.1** install medium.
  - The 1.1 medium carries `recupdate apply --root`, Recipe's `recover`, the generalised retry and `--repair-base`. So it can finish a 1.0-started apply that had no journal, including torn owned symlinks and hardlinks (section 1d).
  - Once the base step of 1.0 to 1.1 has finished, `/usr/bin/recipe` and `/usr/bin/recupdate` are the 1.1 ones. A rerun of `recupdate apply` uses the new code for the remaining steps (topic 09 notes the same).
- **The finish at boot covers updates from the 1.1 install onward.** It lives in the booted entry's initramfs, and that entry is 1.1's only after 1.0 to 1.1 completes. So it protects the 1.1 to 1.2 update and every update after it.
- **The 1.0 Updater has to work as shipped.** The `update` scenario of topic 03 drives it (Verification). If it fails, the notes give the CLI way, and if the 1.0 tools themselves fail, topic 03's bridge procedure applies.
- **Cache.** 1.0 leaves `/var/cache/recupdate/<1.1 serial>` after its apply. 1.1's `notice` removes it on its first run (serial ≤ installed). On A/B this happens once the system runs the new slot.
- **AcornOS 1.0.** The base replace drops `/etc/periodic/daily/recupdate-notice` and adds the hourly one. If an administrator edited the daily file, Recipe keeps it under `etc/` and both run. The kept daily file is 1.0's script, which calls `recupdate notice` without `--if-older-than` (`recupdate-notice.periodic:5`). So it is not gated and makes one extra channel check a day. That is harmless and stays.
- **`fetch-parts` (OS-37, OS-38)** is fixed in installed systems by the update. Installs made from a 1.0 medium still run the 1.0 `fetch-parts`; installs from the 1.1 medium get the fix.
- **The medium check (OS-20)** helps new installs only. For 1.0 media, the website's download page already gives the ISO's SHA-256 to check by hand.

## Verification

No unit tests (AGENTS.md). Checks are build-time gates, runtime self-checks and VM scenarios. CI runs only its quick checks.

Build-time and runtime checks:

- The builder's part-link check (section 7) runs at every release build over every part it publishes, and refuses to publish one that fails. Before the rule lands in `recupdate`, the same check is run once, locally, over the downloaded published 1.0 parts (a `cargo xtask` command). If one fails, the builder normalises that target before the next release.
- The notice child checks `getuid() != 0` after its drop and exits if not (section 6).
- `--repair-base` lists every path it rewrote, so a repair is never silent.
- Updater `--shots` with named stand-ins (story builds only): every screen listed in section 2, plus the A/B page, is photographed and reviewed.

VM scenarios (libvirt session domains, both OSes, `cargo xtask` and `testing/install-tests`):

- **Topic 03's `update` scenario, mutable mode, extended here:**
  - The apply is started from the **installed 1.0 Updater**: log in to the desktop as the admin user, start `updater-gui`, press Check, Install and Continue with `virsh send-key`, type the password into the polkit agent, then Restart.
  - It asserts: the release record's serial is the new one after reboot; the new entry is the default; the cache folder is gone after the first `notice`; screenshots of each step are kept as evidence.
  - With D11, it asserts the Updater after reboot is the new one (`/usr/bin/updater-gui` is owned by the base in the receipt).
  - Then it repeats one more step to the next local build with the **new** Updater.
  - On the A/B variant it asserts that the cache folder is gone after the first `notice` in the new slot, with recab unchanged.
- **New `interrupted-update`** (mutable):
  - Start `recupdate apply --json` over the command channel. Cut the domain with `virsh destroy` at four points, chosen from the JSON step lines and the journal phase: during the download, during base staging, during the base commit, during the groups step.
  - After each cut, boot and assert:
    - the system reaches the login screen;
    - `recupdate status --json` shows `interrupted`, and after the commit cut `recovered_at_boot.result == "finished"`;
    - `systemctl is-system-running` or `rc-status --crashed` is clean;
    - with the network off, the Updater shows "Finish the update" (screenshot) and `recupdate apply` finishes from the cache;
    - the boot entry is the new one.
  - One run starts from an installed **1.0** (no journal, no boot finish), cuts during "Applying the release", boots the **new** ISO and runs the rescue page's commands as written, `recupdate apply --root /mnt`. It asserts the installed system boots to the new release, then that "Finish the update" completes the groups there.
  - **Torn owned link, fail-before.** A cut cannot be timed to land between 1.0's remove and recreate of one symlink, so the scenario makes that state on purpose. After a 1.0 cut, from the new ISO, it removes one base-owned symlink under `/mnt/usr` that the release changes. First it runs `recipe --system --root /mnt apply-release <folder> --base-only` without `--repair-base` and asserts the refusal names `--repair-base`. Then it runs the rescue page's `recupdate apply --root /mnt` and asserts success, the path listed in `recipe-repair.log`, and a boot to the new release.
  - **Initramfs hook, fail-safe.** One run marks the root so that the remount read-write fails (a test-only `recinit` define) and asserts the boot still reaches the login screen with the "could not be made writable" line in the boot log.
- **New `update-gates`** (mutable, LevitateOS only, since the logic is shared):
  - Fill `/` until the space check must refuse, and assert the message and that nothing was downloaded.
  - QEMU's emulated battery cannot be relied on, so the battery reader takes `RECUPDATE_POWER_SUPPLY_DIR` as a test override, and the scenario points it at a folder that says Discharging at 10 %. Assert the refusal, then the success with `--on-battery`.
  - **`fetch-parts --from` swap, fail-before.** A small script swaps the part file in the `--from` folder as soon as `recupdate` opens it (BusyBox `inotifyd`). Run first with the installed 1.0 `recupdate`: the scenario records that the unpacked tree differs from the signed part (the bug). Run again after the update: the unpacked tree matches the signed part.
  - **Link chain, fail-before.** The scenario's local channel serves one extra part, signed with the scenario's key, that holds `a/l1 -> ..` and `a/l2 -> l1/..`. The 1.0 `recupdate fetch-parts` accepts it; the new one refuses it and names the link. The normal parts, which hold `../lib/x`-style links, still install.
- **`install` scenario, extended:**
  - One negative run: `recstrap --release-set <copy with one SHA-256 changed>` must refuse with the damaged-medium message.
  - `--skip-medium-check` must pass the guard.
  - The normal run must show the `check` event.
- **`runtime` scenario, extended (both OSes):**
  - AcornOS: `/etc/periodic/hourly/recupdate-notice` exists and the daily one does not. Running it twice makes one channel request (the scenario's local channel counts requests).
  - LevitateOS: `systemd-analyze security recupdate-notice.service` scores 3.0 or lower ("OK"). `recupdate notice --if-older-than 20h` run twice makes one request.
  - Both: the local channel delays its reply by 5 s; during that time `ps -o user= -C recupdate` shows one process as `nobody`.
  - Both: `recupdate status --json` returns within a second with a cached ~1 GB release present (the `cached` check does not hash).

## Owner decisions

- **D1 Finish an interrupted file commit in the installed initramfs (mutable only).** Recommended: **yes**. It is the only place that runs before a possibly broken userland, and it only completes what the user already started.
- **D2 How much is finished automatically at boot.** Recommended: **only the file-level journal**. Groups, effects and the boot entry wait for the user's "Finish the update", which needs no network when the release is cached.
- **D3 The battery gate.** Recommended: **refuse below 30 % when discharging, with `--on-battery`**. A/B (`recab update`) gets no gate, since it never touches the booted root.
- **D4 Who the daily job runs as.** Recommended: **a privilege-dropped child as `nobody`** for the network part, plus systemd hardening. No new account, no path change.
- **D5 AcornOS catch-up and open sessions.** Recommended: **hourly periodic job with a 20-hour age gate, and `notify-user --watch`** in the session on both inits.
- **D6 Medium check.** Recommended: **always in recstrap and the recsetup boot step, with `--skip-medium-check`**. No separate boot-menu entry.
- **D7 Cache after success.** Recommended: **delete it** (mutable: at the end of `apply`; A/B: after `recab update` succeeds; leftovers: by `notice`). A re-run downloads again.
- **D8 Updater test tooling.** Recommended: **yes to a `--shots` story mode with named stand-ins (stories off in shipped builds), and keyboard-driven VM scenarios** that assert on system state with screenshots as evidence.
- **D9 The one-root warning.** Recommended: **always shown on the Before page**, with the rescue sentence, instead of disappearing after the first install.
- **D10 The first update of 1.0 mutable systems.** Recommended: **release-note guidance plus the 1.1 medium rescue, with `--repair-base`**. A bridge procedure only if topic 03's `update` scenario fails on the 1.0 tools.
- **D11 Where the Updater ships.** Recommended: **in `base.tar.zst`, on both modes**, with a one-page "updates with Recab" view on A/B. Today it ships only in the medium's mutable-only tree, so no update ever replaces it. The base already replaces unowned installer files outside `etc/`, so 1.0 systems get the new app with the first update. The alternative keeps the mode split and leaves 1.0 mutable systems on the 1.0 Updater until a reinstall. The same question for recab is the cross-cutting decision in the README; this one does not wait for it.
- **D12 Repairing a cut 1.0 update.** Recommended: **yes to `apply-release --repair-base`**: base-owned paths outside `etc/` that are missing or match neither version are rewritten from the verified release, listed, and logged. Only with no journal. `recupdate apply --root` always passes it; the running `recupdate apply` passes it on a resume of the same serial. `etc/` stays protected.
- **D13 What the medium rescue finishes.** Recommended: **the base and the boot entry only (`--base-only`)**. Groups and effects wait for "Finish the update" on the booted system, where the network and a disk-backed `/var` are.

## Dependencies and size

Needs:

- **09-recipe-root-safety:** the two-phase `system::apply`, the journal, `recover`, the generalised retry and its space check. OS-12 here is not done without them. Their journal path and schema rule are what the initramfs hook calls.
- **03-security-update-process:** the release that carries all this to 1.0 systems, the `update` scenario this design extends, and the bridge procedure if 1.0 code fails.
- **11-live-media-hardening:** a shell on the install medium for the rescue, and the medium preflight that shares the release-set reader.
- **02-release-key-and-channel-trust:** the keys the notice parent and `apply --root` verify with (the medium's keys in the rescue).

Shares with:

- **14-ab-rollback-robustness:** the update lock, and the cache folder `recab update` leaves (cleaned by `notice`, not by recab).
- **12-uefi-boot-chain-and-secure-boot:** `boot.rs`'s ESP handling (OS-22's ESP check sits in the same `prepare`).
- The GUI fixes topic (REC-38): the kit's absolute-path rule.

Unblocks: a mutable mode that can be recommended without a manual-rescue caveat; the "Never run" list losing OS-14; AcornOS update notices on laptops.

Rough size: **L** overall.

| Part | Size |
|---|---|
| Initramfs finish, `--keep-kernel`, `recover --boot`, root-relative state (on top of 09) | S |
| `--base-only`, `--repair-base` | S |
| Updater into the base, A/B page (D11) | S |
| `recupdate apply --root` and the rescue page | M |
| Gates (power, space, ESP) and cleanup, `unpacked_size` | S-M |
| `status`, `notify-user --watch`, kit switch to `status` | S-M |
| Notice privilege split, unit hardening, hourly job | S |
| `fetch-parts` OS-37, OS-38 | S |
| Medium check in recstrap, recsetup and the TUI | S-M |
| Updater fixes, story mode, stand-ins | M |
| Scenarios: `update` extension, `interrupted-update`, `update-gates`, install and runtime extensions | M-L |

## Review response

- Major: a no-journal 1.0 cut can leave torn owned symlinks or hardlinks that the exact-match retry refuses. **Accepted.** Checked: `system.rs:1588-1593`, `:1650-1661`, `:1192-1236`, `:726-736`. Added `apply-release --repair-base` for base-owned paths outside `etc/`, passed by `recupdate apply --root` and by a same-serial resume; the refusal message names it; a fail-before step in `interrupted-update` builds the torn state on purpose (section 1d, D12).
- Minor: the rescue does not install the boot entry when a group step fails, and builds groups in the live medium's RAM `/var`. **Accepted.** Checked: `apply.rs:288-297` returns before step 4; `metadata.rs:42-44`. The rescue now runs `--base-only`, installs the boot entry, and leaves groups to "Finish the update" (section 1d, D13).
- Minor: Recipe's lock and the `--boot` marker are not tied to `--root`. **Accepted.** Checked: `system_route.rs:374-379`, `:1047-1052`, `metadata.rs:42-44`. `recover` and `apply-release --base-only` keep lock, step record, marker and logs under `DIR` (section 1b).
- Minor: wrong journal path, and `|| fail` stops the boot. **Accepted.** The hook uses `usr/lib/recipe/change.json` (`09-recipe-root-safety.md:202`) and only logs with `msg` on any failure (section 1b).
- Minor: OS-41 still honours `RECUPDATE_BIN`, `UPDATER_GUI_REBOOT` and `UPDATER_GUI_ROOT_HELPER`, which a user's `environment.d` can set. **Accepted.** Shipped builds ignore all three and run `/usr/bin/pkexec` with resolved paths; only `LEVITATE_STORIES=ON` builds read them (section 9).
- Minor: the kept AcornOS daily file is not age-gated. **Accepted.** Checked: `recupdate-notice.periodic:5`. The text now says it makes one extra check a day, which is harmless.
- Minor: `cached` in `status` could re-hash 1 GB on every refresh. **Accepted.** `cached` is now signature plus archive sizes; `apply` keeps the full verify; the `runtime` scenario checks `status` stays fast (section 4).
- Minor: `CAP_DAC_OVERRIDE` is not needed. **Accepted.** Dropped from the bounding set; the parent touches only root-owned paths (`fetch.rs:84-87`).
- Brief: recab ships outside the base. **Accepted.** Checked: `recsetup/plan.rs:626-637`. The `recupdate clean` call in `recab update` is removed; `notice` (base-shipped) cleans A/B caches. The same check showed the Updater ships outside the base too (`desktop_apps.rs:22-28`); D11 moves it into the base so the app fixes reach 1.0 systems.
- Brief: no unit tests. **Accepted.** The host-test list is gone. Its checks moved to build-time gates, runtime self-checks and fail-before steps in the `update-gates`, `interrupted-update` and `runtime` scenarios.
