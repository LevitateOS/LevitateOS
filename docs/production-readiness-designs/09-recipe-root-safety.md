# Recipe root-run safety: symlink following, journalled system changes, receipt migration, Ginux limits

Findings covered: REC-06 (high), REC-14 (medium), REC-15 (medium), REC-16 (medium), REC-20 (medium), REC-28 (low), REC-30 (low)

Status: design only, 2026-12-07. Nothing here is built. Paths are relative to the superproject. Recipe is `tools/recipe` at 774d93c. Ginux is `tools/ginux` at pin 2dfc377b.

## Problem

### REC-06: the Ginux helper prepares image roots as root and follows symlinks (R14)

`prepare_root` in `tools/ginux/scripts/ginux-host-instance-helper.sh:635-675` runs as root on every instance `create`/`import` (`:830`). Root callers and the OS builder use that path. Members of the sudoers group reach it too, through the guard's `import` verb (`tools/recipe/src/bin/recipe-ginux-guard.rs:406`), but only with images on the root-owned allowlist.

**Correction to the audit.** Not every command in `prepare_root` follows symlinks:

- `chown -R 65534:65534 "$root"` (`:667`) is safe. GNU `chown -R` defaults to `-P`, which forces `lchown` and never descends a link.
- `find "$root" -type d -exec chmod u+w` (`:668`) is safe. `find -P` does not match or descend links. The two `find … -delete` calls (`:654-655`) are safe for the same reason.

These commands do follow a link the image carries:

| Line | Command | What a hostile image can do |
|---|---|---|
| `:637-648` | `mkdir -p "$root/run/host"` … `"$root/usr/local/sbin"` | With `run -> /`, it creates directories on the host. |
| `:649`, `:652` | `touch` and `cp /etc/resolv.conf "$root/etc/resolv.conf"` | With `etc/resolv.conf -> /etc/shadow`, it overwrites the host's shadow file. Every login breaks. |
| `:650` | `rm -f "$root/run/initctl"` | With `run -> /etc`, it deletes `/etc/initctl` on the host, or any other host file of that name. |
| `:657-663` | `test -e` + `mknod "$root/dev/$1"` | With `dev -> /some/dir`, it creates world-writable device nodes in a host directory. |
| `:669` | `chmod 600 "$root/etc/shadow"` | It changes the mode of the link's target on the host. |
| `:671-673` | `install -D` + `chown 65534:65534 "$root/usr/lib64/ginux/libginux_allocator.so"` | With `usr/lib64 -> /usr/lib64`, it gives the **host's** allocator library to uid 65534. Every Recipe workload runs as uid 65534, so any workload can then rewrite a library that is loaded into every later workload, including other users' workloads. |

R13 (whiteout traversal) is fixed in the pinned fork (`crates/ginux-oci/src/lib.rs:499-525`). `tools/recipe/docs/runtime-limits.md` (the section "What a shared host still exposes", first item) still lists R13 as open. That line is stale.

The fork already has the right tool. `inject-tree` and `export-tree` resolve every path relative to a descriptor with `openat2` and `RESOLVE_BENEATH`, and they refuse symlinks, magic links and mount crossings (`crates/ginux-oci/src/export.rs:251-280`, `inject.rs:1-30`). `prepare_root` is the only root-run writer into an image tree that does not use it.

### REC-14: Ginux-side limits

`tools/recipe/docs/runtime-limits.md` states these limits, and the code agrees:

- **No storage cap while a run is going.** The instance root is a plain directory under `/var/lib/recipe/ginux`. The only checks are the `extract` bounds, applied after the run, and Recipe's own free-space watchdog (`src/launch/worker_io.rs:542-549`), which runs on the client side.
- **Network grants are per port.** The backend is `shared`, so a program a recipe starts can reach any address on a granted port.
- **Every workload is host uid 65534**, whoever started it (helper `:665-667`).
- **The `/inputs` deny is a path check.** A sibling thread can rewrite the path between the check and its use. The inputs are owned by the workload's own uid, so the kernel does not protect them.

### REC-15: a receipt schema change forces a reinstall

`Receipt::parse` (`src/system.rs:69-100`) accepts only `SCHEMA_VERSION = 2` (`:61`). For any other number it says "written by an older Recipe … install the system again from a current image".

- **Installed 1.0 systems are schema 2.** The 1.0 release builds (superproject 05e8e754 and 6df2b7fb) pin Recipe 266cb99, which contains adca810, the commit that introduced schema 2.
- **The installed Recipe applies an update, not the new one.** `recab update` runs `recipe` from `PATH` (`tools/recab/src/update.rs:376-379`), and so does `recupdate apply` (`tools/recupdate/src/apply.rs:291-295`). So the first receipt written for release N+1 is written by release N's Recipe, in N's schema. A newer Recipe always meets older receipts. A forward migration on read covers that case.
- **An older Recipe can meet a newer receipt.** On A/B, after a fallback boot into the older root, `system_route.rs:210-215` reads the other root's receipt. Today that fails with a message that says "older Recipe", which is the wrong way round.
- **Only Recipe reads the receipt.** No other tool reads `system.json`: `grep` finds it only in `system.rs`, `release.rs` and `system_route.rs`. Recipe keeps other versioned records with the same "one schema only" rule:
  - the user store receipt: schema 1, `src/packages.rs:490`, `:779`;
  - the A/B record: schema 1, `src/bin/recipe/system_route.rs:31`, `:96`;
  - the apply-release progress record: `src/release.rs:952`.

### REC-16: in-place system changes have no journal

`system::apply` (`src/system.rs:1516-1691`) writes straight into the root, in this order:

1. removals;
2. account files;
3. files, symlinks and directories, one after another (temp file and rename per file);
4. hardlinks;
5. stale `.recipe-new` files;
6. empty directories;
7. the receipt, staged, then one `syncfs`, then a rename.

It writes into a running root in these cases:

- a mutable LevitateOS or AcornOS install (`system_route.rs:995-1001`);
- any `recipe --system` change on a host without A/B, standalone Fedora or Ubuntu included, because `--system` alone selects the route (`:970-975`);
- `apply-release` on mutable (`release_route.rs:210`).

**Correction to the audit: the "can resume" strength holds only for the base.** `adopt_written` (`system.rs:1192-1236`) lets a retried apply accept base files that already match the release. Only `plan_base` calls it (`:1175`). A plain install or update that is cut off leaves files of both versions, and the old receipt still describes the old version. The retry then plans against that receipt and refuses in `reconcile`:

- a changed owned file gives "administrator edit or damaged owned file at {path}; refusing" (`:727-730`);
- a new file gives "unowned administrator/base file conflict at {path}" (`:822`);
- under `etc/`, the half-written file is "kept" as if an administrator had edited it.

So a power cut during `recipe --system install` on a mutable root leaves a mixed root that Recipe will not touch again, and the user gets no way forward. On A/B the same thing happens in the other root. The running system is safe there, but system changes are stuck until `recab copy`. Removing old files before writing new ones also widens the window in which a program finds neither version.

### REC-20: every Ginux run expands the 1.3 GB image

`materialize_root` (helper `:257-330`) reuses a pristine expansion only when `cp --reflink=always` works (`:276-286`). Otherwise it expands the image again for every instance (`:240-250`), and `prepare_root` then re-owns every file.

**Correction to the audit: this is every run on our own OSes, not a corner case.** recpart makes every installed root ext4 (`tools/recpart/src/types.rs:83`), and recab requires ext4 (`tools/recab/src/installation.rs:147`, `immutable.rs:39`). ext4 has no reflinks, so the cached path never runs on LevitateOS or AcornOS. `/var/lib/recipe/ginux` is on that ext4.

### REC-28: Recipe's bins come before `/usr/bin`

`data/profile.sh` puts the system profile (`/usr/lib/recipe/profile/bin`, and `/var/lib/recipe/profile/bin` before it on a system without an A/B pair) before `$PATH`. A non-root user's own profile goes in front of that. The file's comment says this is on purpose: "a user's own software wins". Nothing tells the user when a package's `bin/NAME` hides a distro command.

### REC-30: user packages may not contain symlinks

`copy_package` (`src/packages.rs:633-690`) refuses any entry that is not a directory or a regular file (`:661-664`). It allows only `bin/`, `share/` and `lib/` at the top (`:665-671`).

**Correction to the audit: `lib/` already does the job of libexec.** `lib/` is private and not linked into the profile (`private()`, `:356-358`), and `docs/recipe-self-contained-packages.md` (section 3) puts programs under `lib/` with a starter in `bin/`. The real gap is symlinks. Recipes work around it with copies and launchers that follow their own link: `recipes/pi.rhai:6-7`, `claude-code.rhai:13`, and `python.rhai:64`, which copies `bin/python3`, `bin/python` and the soname links. System payloads (`--system`) already allow symlinks (`Entry` kind `symlink`, `system.rs:1584-1590`). Only the user store refuses them.

## Constraints and prior decisions

- Recipe is the package manager and Ginux is the sandbox. No Flatpak.
- No feature calls a model or starts an agent. Recovery messages give facts and a command to run. A user may paste them into their own agent.
- Text that users and agents read gives the facts and the way forward. Every gate here has an override.
- No compatibility layers for unreleased formats. The system receipt (schema 2) and the user store receipt (schema 1) are on installed 1.0 systems and in standalone 0.2.0, so they are released formats and need migrations.
- Ginux changes go into the fork first. Fixes that belong upstream follow the upstream PR procedure: one commit per branch, a test that fails before the fix, independent review, sign-off. Storage is in the maintainer's area, so a new storage model is an issue upstream first, not a PR.
- The 4% overhead budget for Ginux applies. Per-run setup must not grow.
- AcornOS stays small and musl. Everything here uses `mount`, loop devices, overlayfs and `mkfs.ext4`, which AcornOS already has: recpart and recab use `mkfs.ext4`, and both kernels build in `CONFIG_BLK_DEV_LOOP=y` and `CONFIG_OVERLAY_FS=y` (`distro/variants/_shared/kconfig:125`, `:213`).
- CI runs quick checks only. Root suites and VM scenarios run locally.

## Options considered

**REC-06**
- *Patch the shell with `realpath` checks before each command.* Rejected. There is a race between the check and the use, and a check per line is easy to forget for the next line someone adds.
- *Run `prepare_root` as uid 65534.* Rejected. It must create device nodes and give files to 65534, and both need root.
- **Chosen:** move `prepare_root` into the Rust image tool. It already has the `openat2` walker.

**REC-20**
- *Put the state root on a loop-mounted XFS file so reflinks work.* Rejected. It needs a boot-time mount on every host, fixed space taken up front, and it does nothing to cap storage.
- *A hardlink farm (`cp -al`) of root-owned files.* Rejected. In-place writes to image files would fail, the instance would see other owners, and one mistake in modes writes through into the shared copy.
- *A smaller build image.* This is useful separately, but it does not change the cost per run.
- **Chosen:** overlayfs over a prepared, cached base, with the upper layer on a per-instance loop file of fixed size. This one change fixes REC-20 and the storage part of REC-14.

**REC-14 network and uid**
- *Per-instance nftables rules, or a per-instance uid.* Both need Ginux to give each instance its own cgroup or identity. A per-instance uid also conflicts with a shared lower layer unless the mounts are idmapped. That is upstream runtime work. Deferred (below).

**REC-16**
- *Full rollback: copy every file that will be replaced before writing.* Rejected. It doubles disk use for the base (about 1.5 GB) and adds a copy of everything to every change.
- *Always write a new tree and swap it, as A/B does.* That is what A/B is. A mutable root is the user's choice not to have it.
- **Chosen:** a write-ahead journal with two phases. First stage everything beside its final path and flush. Then commit with renames only. Before the commit point, recovery undoes the change. After it, recovery finishes the change.

**REC-15**
- *Keep one schema and reinstall on a change.* Rejected. 1.0 is installed.
- *Down-convert when writing a root whose own Recipe is older.* Rejected as too much machinery. The two-release rule below avoids it.
- **Chosen:** forward migrations on read. Each binary also reads one schema ahead.

**REC-28**
- *Put Recipe's bins after `/usr/bin`.* This reverses an explicit owner choice and breaks "my newer ripgrep wins". It is offered as **D9**.
- *Refuse a package that hides a distro command.* Rejected. A gate without a reason.

**REC-30**
- *A `libexec/` top-level folder.* Rejected. `lib/` already is the private tree.
- *Allow any symlink.* Rejected. A link out of the package reaches host paths through the profile.

## Design

### 1. `prepare-root` in the image tool (REC-06)

New private command `ginux-image prepare-root ROOT [--resolv FILE] [--allocator FILE] [--base]`, in `crates/ginux-oci/src/prepare.rs`. It reuses `export::openat2`, `open_root` and `stat_fd`.

- The root is opened with `O_DIRECTORY|O_NOFOLLOW`. Every lookup below it uses `openat2` with `RESOLVE_BENEATH|RESOLVE_NO_SYMLINKS|RESOLVE_NO_MAGICLINKS|RESOLVE_NO_XDEV`.
- **Directories it needs** (`etc`, `run`, `run/host`, `proc`, `sys`, `dev/shm`, `dev/pts`, `run/log/journal`, `run/systemd/journal`, `run/systemd/propagate/.os-release-stage`, `usr/local/sbin`) are walked one component at a time. A missing one is made with `mkdirat`. If a symlink or a non-directory is found where a directory is needed, the command stops with exit 65 and this line:
  `prepare-root: the image has a symbolic link at /run where a directory is needed; the image cannot be used`
  The rule is strict even for relative links. The listed paths are plain directories in every image Recipe uses: Rocky has `var/run -> ../run`, not a link at `run`.
- **Files it writes** (`etc/resolv.conf`, `usr/lib64/ginux/libginux_allocator.so`): it removes an existing entry with `unlinkat` (which never follows), then creates the file with `O_CREAT|O_EXCL|O_NOFOLLOW`, writes it, and sets owner and mode with `fchown`/`fchmod`. It writes in place only through a descriptor it has just created.
- **`etc/shadow`** is opened with `O_NOFOLLOW` and changed with `fchmod` only if it is a regular file. A symlink there is left alone.
- **`run/initctl`** is removed with `unlinkat` on the `run` descriptor.
- **Device nodes** are made with `mknodat` on the `dev` descriptor, after an `fstatat(AT_SYMLINK_NOFOLLOW)`.
- **`proc/` and `sys/` are cleared** by a descriptor walk with `unlinkat`. It never descends a link.
- **Re-owning to 65534** is a descriptor walk with `fchownat(…, AT_SYMLINK_NOFOLLOW)`, and `fchmod u+w` on every directory it opened.
- **`--base`** does everything except the two per-instance files. It is used for the cached base in section 2.

The shell `prepare_root` becomes one call to `"$image_tool" prepare-root …`, and the shell body is deleted. The image tool is already required for `inject` and `extract` (helper `:1869`, `:1916`). The `prepare-root` verb that the guard already refuses is unchanged.

Upstream: first check whether upstream has changed `prepare_root` since our pin. Then make one fork commit with a root test that fails before the fix, and propose it upstream as its own PR. `runtime-limits.md` then marks R13 and R14 as fixed and names the commits.

### 2. Overlay roots with a capped work layer (REC-20, REC-14 storage)

Layout under the state root (`/var/lib/recipe/ginux`):

```
cache/prepared/sha256/HEX/     expansion + `prepare-root --base`, owned 65534, never written after creation
instances/NAME/root/           overlay mount point (what the runtime, inject and extract see)
instances/NAME/work.img        sparse ext4 image, size = the run's work cap
instances/NAME/scratch/        work.img mounted here: upper/ and work/ for the overlay
```

- **Only `cache/prepared` is kept.** The image is expanded into a `.partial:` folder, `prepare-root --base` runs on it, and the rename into `prepared/HEX` marks it complete. No pristine copy is kept beside it, because the overlay never needs one. `cache/roots` stays only for the fallback path (no overlay), as today. So one image digest costs about 1.3 GB once, not 2.6 GB.
- `cache/` stays root 0700, so no uid-65534 process can reach the lower layer directly. Each cached tree is built under the existing per-digest lock (helper `:288-317`).
- **Device nodes.** The image tool unpacks with the `tar` crate (`crates/ginux-oci/src/lib.rs:482-494`), which makes device nodes when it runs as root. `prepare-root --base` therefore removes every character and block device in the tree, then makes the five it needs (`console`, `null`, `zero`, `random`, `urandom`). The lower layer holds no other device node.
- **`create`, in the helper:**
  1. Build or reuse `prepared/HEX`.
  2. Reserve the work space (below), then `truncate -s CAP work.img` and `mkfs.ext4 -q -E lazy_itable_init=1,lazy_journal_init=1 -m 0`.
  3. `mount -o loop,nosuid` on `scratch/`.
  4. `mkdir upper work`, then `chown 65534 upper`.
  5. `mount -t overlay overlay -o lowerdir=prepared/HEX,upperdir=scratch/upper,workdir=scratch/work,redirect_dir=off,metacopy=off,index=off,xino=off,nosuid root/`.
  6. `prepare-root --resolv … --allocator …` on `root/` writes only the per-instance files. They land in the upper layer.
- **No `nodev`.** The native runtime chroots the workload into the instance root (`crates/ginux-init/src/launch.rs:1315`) and rewrites only `/dev/null`, `/dev/console` and `/dev/tty` (`crates/ginux-init/src/main.rs:11695-11722`). Opens of `/dev/zero`, `/dev/random` and `/dev/urandom` reach the nodes in the root. A `nodev` mount would make them fail with `EACCES` in every run. Leaving `nodev` off is safe: the lower layer holds only the five nodes above, and uid 65534 cannot `mknod` a device on either mount.
- **`delete`, in the helper:** unmount `root/`, then `scratch/`, detach the loop device, then remove the directory. If an unmount fails, it retries with `umount -l` and still removes the directory.
- **Leftovers after a crash.** Every instance already has its own lock file (helper `:128-143`), but a verb holds it only while that verb runs (`:797`, `:840`), not between `create` and `delete`. So the lock alone cannot tell a live run from a dead one. `create` therefore records an `owner` file: the pid and the start time (field 22 of `/proc/PID/stat`) of the process that runs the instance. Through the guard this is the Recipe process that called `sudo`; for a root caller it is the caller. The sweep, run first by every helper verb, takes each instance's lock with `flock -n`. It unmounts and deletes an instance only when it gets the lock **and** no process with that pid and start time exists. A held lock or a live owner means the instance is in use, and the sweep leaves it alone. A reused pid has another start time, so it does not protect a dead instance for long. After a reboot no mounts exist. `start` on an instance without its mount refuses with: `NAME: the instance's storage is not mounted (the computer restarted); delete it and run again`. Recipe already makes a fresh instance for every run, so only crashed runs leave instances behind.
- **Pruning.** The guard path (`recipe-ginux-guard`, verb `import`) knows the root-owned allowlist `/usr/libexec/recipe/runtime-images` (`recipe-ginux-guard.rs:64`). Before each `import` it calls a new helper verb, `prune --keep HEX…`, with the allowlist's digests. `prune` removes every `cache/prepared` and `cache/roots` tree whose digest is not kept and that no live instance uses as its lower layer. After an update installs a new allowlist, the first run removes the old image's trees. Root callers with their own state root, such as the OS builder, do not call `prune` and are not affected.
- **Reporting.** `recipe runtime status` counts `cache/prepared` and `cache/roots` in `system_bytes`. Today it counts only `cache/oci/blobs` (`src/runtime.rs:932`).
- **A total for all instances.** Each cap is sparse, so many instances at once can still fill `/var`. The helper therefore reserves work space under the state lock at create: the new cap plus the unused part of every live instance's cap must fit in the free space of the state filesystem, minus a floor of 1 GiB. If it does not fit, the new cap is clamped to what is left. Below 256 MiB, create refuses with: `there is not enough free space on /var for another run (0.4 GiB left after the 3 runs already going). Wait for them to finish, free some space, or run again with --work-overcommit.` `--work-overcommit` skips the reservation for one run; the free-space watchdog still applies.
- **The cap** comes from a new validated field in the instance config, `[storage] work_max_bytes`. The guard re-renders it like every other field (`recipe-ginux-guard.rs`, the config check), within a range of 256 MiB to 1 TiB. Recipe sets it from `NEEDS.work_max_bytes`, which is new and optional. The default is proposed as 16 GiB, but it is fixed only after measuring the peak work-space use of the largest catalog builds (Verification, **D2**). The flag `--work-max-bytes N` raises it for one run. That is the override.
- **When the work layer is full**, the workload gets `ENOSPC`. Recipe maps that to the existing `storage` category with this text:
  `the run's work space (16 GiB) is full. Raise NEEDS.work_max_bytes in the recipe, or run again with --work-max-bytes 32G.`
  The free-space watchdog stays, because a sparse cap can be larger than the free space.
- **When overlay or loop is not available** (for example, inside an unprivileged container), the helper falls back to today's expansion and prints one line: `storage is not capped on this host: overlay mounts are not available (…)` (**D3**).
- **Cost.** The first run of an image costs about the same as a run today (one expansion and one re-own). Every later run costs a sparse `mkfs` plus two mounts, which should take well under a second, instead of a 1.3 GB copy and a re-own. Measure it before building (Verification).
- **To check while building:** the native runtime and `export-tree` (`RESOLVE_NO_XDEV`) start at the overlay mount point and never cross a mount, so they should not notice it. SELinux labelling of overlay mounts on Fedora is untested, like the rest of the helper there (runtime-limits, "Supported hosts").

### 3. Remaining Ginux limits (REC-14)

- **Inputs become a kernel barrier.** Add `inject-tree --seal`. After the injection, which still runs as 65534, a second pass running as root walks the injected tree with descriptors (no links) and gives every entry to `0:0`. The modes stay without write bits. The workload, as uid 65534, can then not write, `chmod`, unlink or rename inside `/inputs`, whatever path tricks it plays. The path deny stays as a second layer. No workload is running during `inject`, because the helper refuses while one runs (`:1906-1909`), and the instance directory is root 0700. So the pass has no race. Recipe passes `--seal` for every input.
- **Network per port: deferred.** Fixing it needs a cgroup per instance and an nftables rule bound to it, which is upstream Ginux runtime work. Until then, `recipe info` and the install confirmation say it in one line for a recipe that both starts programs and has network grants: `Programs this recipe starts can reach any address on TCP port 443.` The text in `runtime-limits.md` stays.
- **Shared uid 65534: deferred.** A uid per instance needs upstream allocation and idmapped lower layers, so it does not fight section 2. Mitigation: `runtime-limits.md` says plainly that the sandbox is not a boundary between users of one computer, and the passwordless rule is limited to the administrators' group, as today. LevitateOS and AcornOS are single-person desktops in practice.
- File upstream issues for both, worded as requests.

### 4. Journalled system changes (REC-16)

**The journal.** It lives at `usr/lib/recipe/change.json` inside the root being written, beside the receipt and on the same filesystem. It goes with `--root DIR` as well.

```json
{
  "schema_version": 1,
  "operation": "install firefox",
  "started_at": 1765100000,
  "phase": "staging",
  "receipt_before_sha256": "…",
  "receipt_after_sha256": "…",
  "plan": { "...": "system::Plan without .receipt" }
}
```

`Plan` is already `Serialize` (`system.rs:653`). The new receipt is not copied into the journal. It is the staged `usr/lib/recipe/system.json.new` (`stage_receipt`, `:1702-1708`), and the journal holds only its hash.

**Every temp name comes from the plan**, so recovery needs no list of its own. Each temp is `.recipe-write-NAME` beside the final path, the same name the copy path uses today (`:1610-1613`).

`system::apply` becomes two phases:

1. **Staging.** Recipe writes the journal (`phase: staging`) and flushes it and its folder. It then puts every wanted file, symlink and account file at its temp name. Files are moved from the payload when it is on the same filesystem, as `move_payload` does today, and copied otherwise. Each gets its digest checked, its mode, owner and xattrs set. Missing directories are created. Hardlinks wait for the commit. The staged receipt is written. Then one `syncfs`. **Nothing in place has changed yet.**
2. **Commit.** Recipe sets `phase: committing` and flushes it. It then renames every temp onto its final path, files and symlinks alike, so a symlink that replaces a file or a symlink is now replaced atomically instead of removed and remade (`:1581-1587`). Type-changing paths take the two steps under "Type changes" below. Then it makes the hardlinks with a link to a temp name and a rename. Only then does it remove the removals, the stale `.recipe-new` files and the empty directories, so new files exist before old ones go. It renames the receipt, runs `syncfs`, deletes the journal and flushes the folder.

**Type changes.** A path can change kind between versions: file to directory, directory to file, symlink to directory, directory to symlink. Today removals run first (`system.rs:1518-1526`), so an old file is gone before the new directory is made. With writes before removals that order breaks: a temp cannot be staged under a parent that is still a file (`:1573-1577` bails), and `rename` cannot put a file onto a directory or a directory onto a non-empty one. The plan therefore lists every type-changing path, and the journal carries that list (it is part of the serialised `Plan`).
- **To a directory** (from a file or a symlink): the whole new subtree is staged as one temp directory, `.recipe-write-NAME`, beside the old entry. In the commit, the old entry is unlinked and the temp directory is renamed onto its path.
- **From a directory** (to a file or a symlink): during staging, Recipe checks that the old directory holds only paths the plan removes. If it holds anything else (an administrator's file), staging stops and undoes itself with: `/usr/lib/foo is a folder in this root and the new version needs a file there, but the folder holds /usr/lib/foo/local.conf, which no package owns. Move that file away and run the change again.` In the commit, the old directory is renamed to `.recipe-old-NAME`, the temp is renamed onto the path, and `.recipe-old-NAME` is deleted with the other removals.
- A symlink that replaces a file or a symlink is renamed into place, which is atomic. Only these type changes need the two steps above.

**Recovery** runs only when the change lock is actually held: at the start of every change command (`install`, `update`, `remove`, `apply-release`), which waits for the lock (`system_route.rs:991-995`), and in the explicit command `recipe --system recover [--root DIR]`, which also takes it. Reports (`installed`, `state`) never wait for the lock and never recover (`:983-990`). When a report finds a journal, it changes nothing and adds one line: if the lock is held, `A system change (install firefox) is running.`; if it is free, `A system change (install firefox) was interrupted. Run 'recipe --system recover' to undo or finish it; the next system change does this too.` So a report never removes the temps of a change that is still running.

| Found | Action | Message |
|---|---|---|
| No journal | nothing | — |
| Receipt hash = `receipt_after_sha256` | Delete the journal and any temps left over. | none |
| `phase: staging` | Delete the temps that exist and `system.json.new`, remove the empty directories the plan created, delete the journal. | `An interrupted system change (install firefox) was undone. Nothing of it had been put in place.` |
| `phase: committing` | Finish it. Rename each temp that still exists; for a type-changing path, first unlink the old entry or move the old directory to `.recipe-old-NAME` if that has not happened yet ("old entry gone, temp present" is a normal state here). Check each path that has no temp against its entry. Redo removals, `.recipe-old-*` deletions and directories. Rename the receipt. | `An interrupted system change (install firefox) was finished.` |
| Committing, but a path has neither its temp nor the expected content | Stop and change nothing more. | `The interrupted system change (install firefox) cannot be finished: /usr/lib64/libxul.so is neither the old nor the new version. Run 'recipe --system recover --abandon' to keep the root as it is and record what is there, then 'recipe --system install firefox' again.` |

**`--abandon`** deletes the journal and the temps and leaves the old receipt. **The retry then works for most interruptions, journal or not,** because `adopt_written` is now called for every install and update, not only the base. Before `reconcile`, a path that already holds exactly the incoming entry is taken into the old receipt as done (`system.rs:1192-1236` generalised, still exact matches only, so nothing an administrator changed is taken). Today `adopt_written` returns early when the package is not in the old receipt (`:1199-1201`). It now also adopts the files of a **new** package, under three conditions: the content matches the incoming entry exactly, no other package in the receipt owns the path, and the entry is not a directory. A path that fails one of them still meets the refusal in `reconcile`, and `--abandon` plus the install-medium rescue stay the documented route for it.

**Space.** Staging holds the new version of every changed file while the old one is still in place. A file moved from a payload on the same filesystem (`move_payload`, `system.rs:1597-1602`) needs no extra space, so it is not counted. Before staging, Recipe adds up the files that will be copied, the account files and the staged receipt, and compares that with the free space on the root's filesystem minus a 5% reserve. It refuses with: `This change needs 1.6 GiB free on /, and 0.9 GiB is free. Free some space, or run again with --no-space-check.` (**D5**).

**apply-release** keeps its step record (`/var/lib/recipe/apply-release.json`, `release.rs:949-988`) for base, groups and effects. Each step's `system::apply` now uses the journal, so a power cut inside a step is recovered at file level before the step record is looked at.

**Rescue for a mutable root that no longer boots.** Boot the install medium, mount the root, and run `recipe --system --root /mnt recover`. The medium carries the same Recipe. This goes into the user docs and into the message the updater prints. Whether the medium offers a shell besides the installer on tty1 has to be confirmed. The mutable-update topic (OS-12) owns that rescue page, and this design gives it the command.

### 5. Receipt migration (REC-15)

A new module, `src/schema.rs`, has one helper that every versioned record uses:

```rust
pub fn read<T: DeserializeOwned>(text: &str, what: &str, current: u32, oldest: u32,
    migrations: &[(u32, fn(Value) -> Result<Value>)]) -> Result<T>
```

- It reads `schema_version` as a number first.
- **Older, from `oldest` up to `current - 1`:** it applies each migration in order, from N to N+1, as pure JSON functions, then deserialises strictly. `deny_unknown_fields` stays.
- **One ahead (`current + 1`):** it reads it if the current release ships a reader for it (the two-release rule below).
- **Newer than that:** it refuses with: `This root's system receipt is schema 4, written by a newer Recipe; this Recipe reads up to 3. On an A/B system, boot the root that wrote it or run 'recab copy' to make the other root a copy of this one; on any other system, update it with 'recupdate apply'.`
- **Below `oldest`:** this happens only after the owner drops support for a release (support period, topic 03). The reinstall message stays for that case.

**A read never rewrites.** A migrated receipt is written back in the current schema only when a change writes that root anyway (`stage_receipt`). So a root's own older Recipe keeps reading its own receipt until something changes in that root.

**The two-release rule (D7).** A schema bump N to N+1 ships in two steps:

1. Release K carries the full N+1 model. It reads N and N+1. **It writes a record back in the schema it found:** N stays N, N+1 stays N+1. It never writes N+1 into a record that was N, and it never drops N+1 fields by writing N. So it needs no down-conversion and refuses nothing.
2. Release K+1 writes N+1 for every record it changes.

**Shared records are the normal case, not an edge case.** The user store lives in `$HOME` (the XDG data folder) for a user and in `/var/lib/recipe` for root (`src/bin/recipe/metadata.rs:42-48`). The A/B record is in `/var/lib/recipe` (`system_route.rs:76-77`), and so is the apply-release record. recab shares `/var` between root A and root B (`tools/recab/REQUIREMENTS.md`, section 3), and `/home` is shared too. So both roots' Recipes read and write these records, and a fallback boot puts the older Recipe on top of a record the newer one wrote. Every record under `/var` or `$HOME` follows the two-release rule, with no exception.

Both roots of an A/B pair are then always readable by the other root's Recipe, as long as releases are taken in order. Installed 1.0 can never read a schema it does not know, so the first writer of any new schema comes at least one release after the first reader. Someone who goes from 1.0 straight to K+1 and then falls back to 1.0 meets 1.0's own message (`unsupported installed package receipt version`, `packages.rs:489-492`) for user commands. That message cannot be changed in 1.0. The release notes of K+1 say so and give the way forward: boot the newer root, or run `recab copy` to make the 1.0 root a copy of it. The 1.0 recab has `copy`, so this works with the recab that A/B systems actually carry (section "Installed 1.0 systems").

The same helper and rule apply to:
- the user store receipt (`packages.rs:490`);
- the A/B record (`system_route.rs:31`);
- the apply-release record (`release.rs:952`).

Section 6 bumps the user store receipt from 1 to 2, which is the first real migration. It follows the rule: the release that first ships this design (K) reads store schema 2 and keeps it, but still writes schema 1 and still refuses package symlinks. The next release (K+1) turns on package symlinks and writes schema 2.

**Fixtures.** Real schema-2 receipts are taken from the published 1.0 images. `record-base` wrote them into the image tree, so they can be read out of the ISO's root image without booting. They are committed as `tools/recipe/tests/fixtures/receipts/levitate-1.0.json` and `acorn-1.0.json`. Rule, written into `tools/recipe/REQUIREMENTS.md`: a schema bump adds the migration, a fixture of the old schema, and the test, in the same commit.

### 6. Relative symlinks inside user packages (REC-30)

`copy_package` allows a symlink when all of these hold:

- its target is relative;
- the kernel, not a string check, resolves it inside the package output: Recipe opens the output folder as a descriptor and opens the link's path with `openat2` and `RESOLVE_BENEATH|RESOLVE_NO_MAGICLINKS|RESOLVE_NO_XDEV`. That follows every link on the way, including earlier links to folders, and fails with `EXDEV` if any step leaves the output. A lexical check is not enough: with `lib/up -> ..`, the target `share/x -> ../lib/up/../../../etc` looks like `etc` inside the package as text, but the kernel climbs out of the store through `lib/up`;
- the result is a regular file or a directory (`fstat` on the descriptor `openat2` returned); the kernel's own limit of 40 hops ends loops;
- under `bin/`, the final target is an executable regular file. It may be under `lib/`, so `bin/node -> ../lib/node/bin/node` is allowed.

Absolute targets, targets that leave the package, dangling links and loops are refused, and the message names the link and its target. Setuid files, special files and other top-level folders are still refused. No `libexec/`: the docs say to use `lib/NAME/`.

**Placing.** In `Link` mode a link is recreated with `symlinkat` rather than hard-linked. In `Move` mode it is renamed, and on `EXDEV` it is recreated. A profile link to a package symlink resolves through it.

**The user store receipt goes to schema 2.** Each file entry becomes `{"path": "bin/node", "link": "../lib/node/bin/node"}` (`link` only for links). The migration from 1 to 2 turns every string into `{"path": s}`. `copy_existing` (`packages.rs:595-616`) compares the new form. This ships in two releases (section 5): release K reads and keeps schema 2 but writes 1 and refuses links; release K+1 allows links and writes 2.

After this lands, `pi.rhai`, `claude-code.rhai` and `python.rhai` may drop their copies and launchers. That is optional, separate work.

### 7. A notice when a package hides a command (REC-28)

The PATH order stays (**D9**). When Recipe activates a user generation (`finish_generation`, `packages.rs:753`) or writes system profile files, it checks each exposed `bin/NAME` against `/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin`, after removing duplicates with `realpath` (Fedora's `/bin` is a link). It checks names only, in the root being written. For each name found:

- it prints once: `ripgrep's 'rg' now comes before /usr/bin/rg on your PATH. Run /usr/bin/rg for the system one, or 'recipe remove ripgrep'.`;
- with `--json`, it emits `{"event":"shadows","package":"ripgrep","command":"rg","hidden":"/usr/bin/rg"}`;
- `recipe list` shows the hidden commands in a column and in its JSON, and the GUI shows one line on the package page.

Nothing is refused. The comment in `profile.sh` gains one sentence that names the notice.

## Changes by component

| Where | Change |
|---|---|
| `tools/ginux/crates/ginux-oci/src/prepare.rs` (new), `main.rs` | `prepare-root` command (section 1), sharing helpers from `export.rs`. |
| `tools/ginux/crates/ginux-oci/src/inject.rs` | `--seal` pass: root, descriptor walk, `fchownat` to 0:0. |
| `tools/ginux/scripts/ginux-host-instance-helper.sh` | `prepare_root` body replaced by the tool call. `materialize_root` builds `cache/prepared` on every filesystem and no longer keeps `cache/roots` beside it. Overlay plus loop mount in create (no `nodev`), unmount in delete, the `owner` file and the sweep, the `start` refusal, the fallback line, the work-space reservation and `--work-overcommit`, the `prune --keep` verb, `[storage] work_max_bytes` in the rendered config. |
| `tools/ginux` docs (`packaging.md`, `security-assurance.md`, `cli-command-model.md`) | State layout and the new invariants (the prepared base is seen read-only through overlay). |
| `tools/recipe/src/bin/recipe-ginux-guard.rs` | Validate and re-render `[storage] work_max_bytes` with its range; call `prune --keep` with the allowlist's digests before `import`; record the calling Recipe process as the instance owner; pass `--work-overcommit`. |
| `tools/recipe/src/needs.rs`, `src/ginux.rs`, `src/launch/` | `NEEDS.work_max_bytes`, `--work-max-bytes`, map `ENOSPC` in the work layer to the `storage` category, pass `--seal`. |
| `tools/recipe/src/system.rs` | Two-phase `apply` with the journal, type-changing paths, recovery, `--abandon`, general `adopt_written` (new packages included), space check that counts only copies, writes before removals, receipt read through `schema::read` and written back in the schema it was found in, the newer-schema message, the abort hook behind the `test-hooks` cargo feature. |
| `tools/recipe/src/schema.rs` (new) | The shared versioned reader. |
| `tools/recipe/src/bin/recipe/system_route.rs`, `cli.rs` | Recovery on every change command once the change lock is held; reports only print the journal line; `recipe --system recover [--abandon]`; `--no-space-check`. |
| `tools/recipe/src/packages.rs` | Symlink rules with `openat2`, store receipt schema 2 reader and its migration (release K), the schema 2 writer and links turned on (release K+1), the hidden-command notice. |
| `tools/recipe/src/runtime.rs` | `system_bytes` counts `cache/prepared` and `cache/roots`. |
| `tools/recipe/src/release.rs` | The progress record read through `schema::read`. |
| `tools/recipe/data/profile.sh` | One comment line. |
| `tools/recipe/docs/runtime-limits.md` | R13 and R14 fixed; storage capped (with the fallback stated); inputs sealed; network, uid and per-user caps restated as deferred. |
| `tools/recipe/docs/recipe-format.md` | `NEEDS.work_max_bytes`; package symlink rules. |
| `tools/recipe/REQUIREMENTS.md` | The schema-bump rule and the two-release rule. |
| `tools/gui/recipe` | One line for hidden commands; recovery messages are shown as they are. |
| Superproject | Ginux and Recipe pins; release notes for the next release. |

## Installed 1.0 systems

- Recipe, the guard and the Ginux helper and image tool are all base files (`/usr/bin/recipe`, `/usr/libexec/recipe/`, `/usr/libexec/ginux/`). Recipe is a rootfs tool (`distro/builder/src/pipeline/live_tools.rs:49`), and the Ginux files come with it (`pipeline/sources.rs:28`). They reach installed 1.0 systems with the next signed release through `recab update` or `recupdate apply` (topic 03). No reinstall is needed for anything here.
- **recab is not in the base.** It is an overlay tool on the live medium, put into the target only by an A/B install's boot step (`live_tools.rs:35-47`). An update does not replace it, so every A/B system keeps its 1.0 recab. Nothing in this design needs a newer recab. The 1.0 `recab update` runs `recipe` from `PATH` (`tools/recab/src/update.rs:376-379`), which is the running root's Recipe, so each update is applied by the previous release's Recipe. The design already assumes that. The ways forward named in its messages (`recab copy`, `recab update`) exist in the 1.0 recab.
- **The first update is still applied by 1.0's Recipe** (`recab/src/update.rs:376-379`, `recupdate/src/apply.rs:291-295`). That update has no journal, and a cut-off update hits the old retry refusal. On mutable systems, once the base step has finished, `/usr/bin/recipe` is already the new one, so running `recupdate apply` again uses the new recovery for the group steps. The release notes for that release say: run the update on mains power, and if it is cut off, run `recupdate apply` again. If that fails, the install-medium rescue applies.
- **Receipts.** 1.0 receipts are schema 2. The new Recipe reads them as they are. Any later schema change migrates them on read. The user store stays schema 1 in release K; K only learns to read schema 2. K+1 starts writing schema 2 (section 5). Nothing is rewritten until a change.
- **Ginux state.** On 1.0 systems `/var/lib/recipe/ginux` has no cached roots, because ext4 has no reflinks. The new helper builds `cache/prepared` on the first run per image digest, about 1.3 GB, once. `recipe runtime status` now counts it in `system_bytes`. When a later release changes the image, `prune` removes the old tree on the first run after the update. Old instance directories from crashed 1.0 runs have no mounts and no `owner` file; the sweep and `delete` remove them.
- **Standalone 0.2.0 users** have no update channel (REC-17). They get these fixes by running the installer again for the next standalone release. Their store receipt migrates on first read.

## Verification

Write all the code first, then verify everything together.

- **Measure first (REC-20).** Add `RECIPE_TIMING` lines for instance create and delete. Run one small recipe (ripgrep) and one large recipe (python) in a LevitateOS mutable VM, on ext4, before and after the change. Record create time, bytes written (`/proc/self/io` of the helper) and free space. Accept if a repeated run's create takes under 2 s, and the first run takes no longer than today.
- **Measure the work space (D2).** In the same VM, run the largest catalog source builds (python and the largest builds of `docs/recipe-catalog.md`) on today's helper and record the peak size of the instance root during each run. Set the default cap to the next power of two above the largest peak, but not below 16 GiB unless the owner decides otherwise.
- **Ginux root suite, new `scripts/test-prepare-root-symlinks.sh`.** It uses images with each of these links:
  - `etc/resolv.conf -> /tmp/canary`
  - `etc/shadow -> /tmp/canary2`
  - `usr/lib64 -> /tmp/canarydir`
  - `run -> /tmp/r`
  - `dev -> /tmp/d`

  Each create must either fail with exit 65 or keep every write inside the root, and every canary must be byte-for-byte and owner-for-owner unchanged. Run it against the current helper first: it must fail there.
- **Ginux root suite, new `scripts/test-overlay-root.sh`.**
  - Create, inject, start, extract and delete on overlay roots.
  - Two instances of one image at once.
  - A workload reads 16 bytes from `/dev/zero` and `/dev/urandom` and gets them (no `nodev` breakage).
  - An image that carries an extra device node (`dev/sda`) gives a prepared base with only the five nodes.
  - A workload that writes past the cap gets `ENOSPC`.
  - Three instances whose caps together exceed the free space: the third is clamped or refused with the message, and `--work-overcommit` lets it start.
  - `delete` after a killed helper leaves no mounts.
  - The sweep leaves a created but not yet started instance alone while its owner process lives, and removes it after the owner is killed.
  - `prune --keep` removes a tree for a digest not kept and leaves a tree that a live instance uses.
  - A reboot simulation (unmount everything), after which `start` gives the refusal and `delete` succeeds.
  - The existing `test-multi-instance.sh` and `test-instance-suite.sh` pass unchanged.
- **Recipe e2e, non-root, `--root DIR`:**
  - **New `tests/e2e/system_journal.rs`.** These are end-to-end runs of the `recipe` binary, not unit tests. `RECIPE_TEST_ABORT_AT=staging:N|committing:N` makes the process abort after the Nth step. The hook is compiled only with a `test-hooks` cargo feature that the e2e build turns on; the shipped binary does not contain it. For every N, `recipe --system --root DIR installed` first reports the interrupted change without touching the tree, then `recipe --system --root DIR recover` leaves a tree that hashes the same as either the tree before or the tree after the change, and the message matches the table. A retry after `--abandon` succeeds, and so does a retry with no journal at all (general `adopt_written`, including a new package). The changes cover type changes: file to directory, directory to file, symlink to directory, and a directory to file where the old directory holds an unowned file (refused, nothing changed). A report run while a change holds the lock leaves its temps alone. There is a space-check case where a same-filesystem move fits but a copy does not, and its override.
  - **New `tests/e2e/receipt_migration.rs`.** `recipe --system --root DIR installed` reads both 1.0 fixtures. A synthetic schema 1 store receipt migrates. A store receipt in schema 2 is read, a change writes it back in schema 2, and a schema 1 store stays schema 1 (release K). A receipt two schemas ahead gives the newer-schema message, not the reinstall message.
  - **Additions to `tests/e2e/managed_storage.rs`.** A recipe that writes past `NEEDS.work_max_bytes` fails in the `storage` category with the message; `--work-max-bytes` lets it pass; inputs are sealed (a `chmod` and a `rename` inside `/inputs` fail with `EPERM`/`EACCES` even when the path check is avoided by writing through `/proc/self/fd`).
  - **Package tests (with `tests/e2e/archives.rs` or a new `packages_links.rs`).** Allowed and refused links as in section 6, including the `lib/up -> ..` chain, which must be refused. A hidden-command notice for a package that ships `bin/ls`.
  - These are quick, non-root tests and belong in push CI once the Recipe CI topic (REC-13) runs e2e on push.
- **VM scenarios.**
  - The `update` scenario of topic 03 gains two checks after it reboots: `recipe --system installed --json` succeeds, which proves the 1.0 receipt reads, and one system install succeeds, which proves the receipt is written in the current schema.
  - **New scenario `interrupted-change`**, mutable mode, both variants. Install, then start `recipe --system install <catalog group>` and cut the domain off with `virsh destroy` at three points (early, middle, late, by watching the journal phase over the command channel). Boot and run `recipe --system installed`, which must report the interrupted change, then `recipe --system recover`. Check the messages, that the root equals before or after, and that `systemctl is-system-running` or `rc-status --crashed` is clean. Then the install-medium rescue: boot the ISO, mount the root and run `recipe --system --root /mnt recover`.
  - The `runtime` scenario records create times from `RECIPE_TIMING` in its log.

## Owner decisions

- **D1 Where the Ginux changes go.** Recommended: `prepare-root` (REC-06) in the fork now and as an upstream PR right after. The overlay storage model goes in the fork, with an upstream issue first that describes it and asks whether upstream wants it, since storage is the maintainer's area.
- **D2 The work-space cap.** Recommended: new optional `NEEDS.work_max_bytes`, with `--work-max-bytes` as the override and a guard range of 256 MiB to 1 TiB. The default is 16 GiB or the measured peak of the largest catalog builds rounded up, whichever is larger.
- **D3 Hosts without overlay or loop.** Recommended: fall back to today's full expansion with the one-line "storage is not capped" notice, rather than refuse.
- **D4 Network per port and the shared uid.** Recommended: accept both for 1.x as documented non-boundaries, with the `recipe info` line for network, and file upstream issues. Revisit if LevitateOS is ever meant for shared multi-user machines.
- **D5 Space check before staging.** Recommended: yes, counting only copied files, the account files and the receipt, against free space minus a 5% reserve, with `--no-space-check`.
- **D6 Undo or finish.** Recommended: undo before the commit point, finish after it, and no full backups of replaced files.
- **D7 Schema policy.** Recommended: forward migrations on read; the two-release rule for every bump of every record under `/var` or `$HOME` and of the system receipt (release K reads N+1 and writes back the schema it found, K+1 writes N+1); support back to the schema of the oldest supported release (topic 03's support period). Skipping release K and then falling back to 1.0 is told in the release notes, with `recab copy` as the way forward.
- **D8 Package symlinks.** Recommended: relative in-package links checked with `openat2` as in section 6, no `libexec/` top-level folder. The store schema 2 reader ships in release K; links and the schema 2 writer ship in K+1.
- **D9 PATH order.** Recommended: keep Recipe's and the user's bins first (the existing choice) and add the notice. The alternative is to put them after `/usr/bin`.
- **D10 Sealed inputs.** Recommended: yes, root-owned inputs for every run.
- **D11 A total for all runs.** Recommended: the helper reserves work space at create (the new cap plus the unused part of live caps must fit in free space minus 1 GiB), clamps a cap that does not fit, refuses below 256 MiB, and `--work-overcommit` skips it for one run.
- **D12 Pruning cached images.** Recommended: keep only `cache/prepared` on overlay hosts, and prune every cached tree whose digest is not in the root-owned allowlist before each guarded `import`. Root callers with their own state root are not pruned.

## Dependencies and size

Needs:
- **03-security-update-process:** the release that carries this to 1.0 systems, its `update` scenario (extended here) and the support period that sets `oldest` in D7.
- **The Recipe CI topic (REC-13):** non-root e2e on push, so the journal, migration and package-link tests run on every push.
- **The mutable-update topic (OS-12):** shares the rescue page. This design supplies the recovery command, and OS-12's staged base can reuse the same journal.

Unblocks:
- Safe system changes on mutable installs and standalone hosts.
- Faster Ginux runs on every LevitateOS and AcornOS install, and cheaper OS builds on ext4.
- Any later receipt format change (for example the per-machine state work in 01-per-machine-state, if it touches the receipt) without a reinstall.
- Simpler recipes for pi, claude-code and python.

Rough size, by part:

| Part | Size |
|---|---|
| prepare-root | M |
| overlay and cap | M-L |
| sealed inputs | S |
| journal and recovery | M |
| schema module and migrations | S |
| package links and store schema 2 | S-M |
| hidden-command notice | S |
| scenarios | M |

Overall: **L**.

## Review response

One reviewer, verdict "accept with changes". Every point was checked against the code at the pins named at the top.

- **(major) Writes before removals break type changes (file/dir/symlink).** Accepted. Right: removals run first today (`system.rs:1518-1526`) and a directory entry bails on a non-directory (`:1573-1577`). The plan now lists type-changing paths, stages a new directory as one `.recipe-write-NAME` tree, moves an old directory aside to `.recipe-old-NAME` at commit, refuses up front when the old directory holds unowned files, and recovery treats "old entry gone, temp present" as finishable. Type-change cases added to `system_journal.rs`.
- **(major) Recovery under the change lock, but reports never take it.** Accepted. Right: `system_route.rs:983-990`. Recovery now runs only when a change command or `recover` holds the lock. Reports change nothing and print one line (running, or interrupted with the command to run). The verification uses `recover`, and checks that a report leaves a running change's temps alone.
- **(major) Store schema 2 in the same release breaks the two-release rule; shared `/var` and `$HOME` make fallback the normal case.** Accepted. Right: `packages.rs:489-492`, `metadata.rs:42-48`, `system_route.rs:76-77`, recab REQUIREMENTS section 3. Release K reads schema 2 and writes back the schema it found; K+1 writes schema 2 and turns links on. The rule now covers every record under `/var` or `$HOME`. The design says plainly that 1.0 never reads schema 2, and gives `recab copy` for the 1.0-to-K+1 skip.
- **(major) `nodev` on the overlay breaks `/dev/zero` and `/dev/urandom`.** Accepted. Right: the runtime chroots (`launch.rs:1315`) and rewrites only null, console and tty (`main.rs:11695-11722`). `nodev` is dropped from both mounts. `prepare-root --base` removes every device node from the image and makes only the five, because the `tar` unpack (`lib.rs:482-494`) does not refuse device members. Device reads and the extra-node case added to `test-overlay-root.sh`.
- **(major) Cache growth is neither reported nor pruned; `system_bytes` claim false.** Accepted. Right: `runtime.rs:932` counts only `cache/oci/blobs`, and the helper has no prune. Only `cache/prepared` is kept on overlay hosts (1.3 GB per digest, not 2.6), a `prune --keep` verb runs before each guarded `import` with the allowlist's digests, and `system_bytes` counts both cache trees. New decision D12.
- **(major) Lexical symlink check escapes through an earlier in-package directory link.** Accepted. The check now opens the target with `openat2(RESOLVE_BENEATH|RESOLVE_NO_MAGICLINKS|RESOLVE_NO_XDEV)` against the output descriptor, so the kernel follows every link and refuses any escape. The `lib/up -> ..` chain is a refused-link test.
- **(minor) Generalised `adopt_written` still skips new packages.** Accepted. Right: `system.rs:1199-1201`. New packages' files are adopted on exact match when no other package owns the path. The claim is narrowed to "most interruptions", with `--abandon` and rescue for the rest.
- **(minor) Space check counts moved files.** Accepted. Only copied files, account files and the receipt are counted (`move_payload`, `system.rs:1597-1602`).
- **(implementation) Release K accepts package links into a store already at schema 2.** A store K finds at schema 2 keeps its links and takes new ones (checked as in section 6). This is harmless: only K+1 writes schema 2, so such a store was already written by K+1, whose Recipe reads the links K adds, and 1.0 could not read that store anyway.
- **(minor) What release K does with a root whose receipt is already N+1.** Accepted. K carries the full N+1 model and writes a record back in the schema it found, so nothing is dropped and nothing is refused.
- **(minor) The stale-mount sweep's liveness test is unspecified.** Accepted, and the reviewer's suggestion alone is not enough: the instance lock is held only while one verb runs (helper `:797`, `:840`), not between `create` and `delete`. The sweep now needs both the lock (`flock -n`) and a dead `owner` process (pid plus start time recorded at create).
- **(minor) The abort hook in the shipped binary; 16 GiB unchecked.** Accepted. The hook is behind a `test-hooks` cargo feature used only by the e2e build. A measuring step of the largest catalog builds now comes before D2 is fixed.
- **(uncovered) Per-instance caps can still fill `/var` together.** Solved. The helper reserves work space at create under the state lock, clamps or refuses with a message, and `--work-overcommit` is the override (D11). The client-side watchdog stays as a second guard.
- **(brief) recab ships outside `base.tar.zst`.** Checked: recab is an overlay tool put in only by an A/B install (`live_tools.rs:35-47`), so A/B systems keep the 1.0 recab. Nothing here needs a newer recab. Everything this design changes is in Recipe and the Ginux files, which are base files. The messages only name `recab copy` and `recab update`, which the 1.0 recab has. Stated in "Installed 1.0 systems".
- **(brief) No unit tests.** Checked: the Recipe checks are e2e runs of the binary in `tests/e2e/` (integration, allowed by `AGENTS.md`); the Ginux checks are root suite scripts (Ginux also permits unit tests); the rest are VM scenarios. The fail-before check is in `test-prepare-root-symlinks.sh`, run against the current helper first.
