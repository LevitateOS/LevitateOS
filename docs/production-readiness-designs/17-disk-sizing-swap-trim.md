# A/B root sizing, swap and zram, TRIM

Findings covered: LEV-14 (medium), ACO-16 (medium), OS-18 (medium), LEV-12 (medium), ACO-12 (medium), OS-19 (medium), X-09 (low).

Design only. Nothing here was built, booted or run.

## Problem

### A/B roots are a fixed 20 GiB each (LEV-14, ACO-16, OS-18)

- `tools/recpart/src/policy.rs:110-112` fixes EFI at 1 GiB, each A/B root at 20 GiB and the state minimum at 4 GiB. `policy_defaults` (`:132-141`) puts both roots at 20 GiB. `min_disk_mb` (`:96-104`) sums them: 1024 + 2 × 20480 + 4096 + 2 MiB, about 45 GiB. `build_plan` (`tools/recpart/src/plan.rs:21-34`) refuses any smaller disk. A 40 GB disk (37.3 GiB) is refused.
- `MIN_AB_ROOT_MB` (`policy.rs:114`) is a fixed 8 GiB, and `DEFAULT_MUTABLE_MIN_ROOT_MB` (`:113`) a fixed 8 GiB. No file explains either number.
- The real size is much smaller. A LevitateOS desktop root held 4.96 GB in 129,192 files (`docs/v1.0.0-issues.md` issue 1, measured with `recab compare` on 2026-11-18). AcornOS is smaller.
- recpart already takes `--root-a-size-mb`, `--root-b-size-mb` and `--state-size-mb` (`policy.rs:161-186`). The installer does not pass them. `planCommand` and `applyCommand` in `tools/tui/apps/install/disk-plan/src/app/plan-runner.ts:22-48` pass only `--disk`, `--mode` and an optional `--layout` file. So "Erase the disk" always gets 20 GiB roots. Only the partition editor lets a user size them.
- The size policy reaches the TUI as compile-time constants (`SIZE_POLICY` in `tools/recpart/src/contract.rs:52-66`). Nothing in it follows the release.
- The install tests hide it: `testing/install-tests/src/scenarios/mod.rs:715-719` makes 48 GB (A/B) and 96 GB (A/B desktop) disks. The docs say 64 GB (`docs/content/src/pages.ts:42`).
- recstrap already measures the image it copies and refuses a too-small target (`tools/recstrap/src/bin/recstrap/rootfs.rs:29-38`: image bytes + 10% + 64 MiB). That check covers the base only. The default software set is installed later by recsetup's software step through Recipe (`tools/recstrap/src/bin/recsetup/plan.rs:205-262`). Its package parts are fetched to `/var/tmp/recipe-parts` on the target's state partition first, so state needs room for them during the install.
- recab has no free-space check before it writes the other root (no `statvfs` in `tools/recab/src`). With smaller roots this matters more.
- `recab update` writes the other root in two steps: it copies the booted root (`tools/recab/src/update.rs:367`), then runs `recipe --system apply-release` on it (`:374-379`). apply-release unpacks the whole new base into a staging folder inside that root before it replaces the old base (`tools/recipe/src/bin/recipe/release_route.rs:10-12`). So the peak need is the copy plus the new base, not the copy alone.
- recab is not in the system image or in `base.tar.zst`. The live medium carries it (`distro/builder/src/pipeline/live_tools.rs:35-47`), and recsetup's A/B boot step copies it into the target (`tools/recstrap/src/bin/recsetup/plan.rs:20-22`, `:626-637`). An update copies the booted root, recab included, and apply-release does not touch it, because the base entry never owned it. So an installed 1.0 A/B system keeps the 1.0 recab through every update. Any recab change in this design reaches 1.0 systems only once something delivers a new recab (see "Installed 1.0 systems").

The audit's reading is correct.

### No swap of any kind by default (LEV-12, ACO-12, OS-19)

- The templates make no swap partition (`policy.rs:87-92`) and `build_plan` sets `swap_file: None` (`plan.rs:52`). Swap exists only when a user adds a swap partition or a `swap_file` in the partition editor (`tools/recpart/src/manual.rs:815-867`; on A/B the file must be on `/var`, `:832-841`).
- recstrap's `recfstab` writes such swap into fstab (`tools/recstrap/src/fstab.rs:113-140`).
- On LevitateOS (systemd) the fstab generator activates those entries. Nothing more is needed there.
- On AcornOS (OpenRC) the `swap` service is never enabled. `base_services` (`distro/builder/os-recipes/installed-system.rhai:83-87`) lacks it, and `openrc_runlevel` (`:48-57`) has no entry for it. So even a swap the user asked for in the editor is written to fstab and never turned on. The audit's "partly" correction is right: the stated requirement is "4 GB (8 GB with the desktop)" (`docs/content/src/pages.ts:40`).
- Alpine's `/etc/init.d/swap` declares `after clock root` and `before localmount` (seen in the latest AcornOS build's `rootfs-source/etc/init.d/swap:12-16`). It runs `swapon -a` before the local filesystems are mounted. On A/B that still finds a `/var/swapfile`, because the initramfs mounts `/var` before init starts (`tools/recinit/templates/init_installed.template:170`). On a mutable install whose editor layout puts the swap file on a separate state partition (`tools/recpart/src/manual.rs:842` allows `/var/swapfile` in either mode), `/var` is not mounted yet, `swapon -a` fails, and the script still ends with success. Enabling `swap` alone does not fix that layout.
- Nothing sets up zram on either OS. The kernel has it built in with zstd as default: `distro/variants/_shared/kconfig:51-54` (`ZSMALLOC=y`, `ZRAM=y`, `ZRAM_BACKEND_ZSTD=y`, `ZRAM_DEF_COMP_ZSTD=y`). `CONFIG_ZSWAP=y` (`:723`) without default-on, so zswap stays off.
- The tools are present: AcornOS's command list has `zramctl` and `fstrim` (`distro/builder/os-recipes/sources/acorn-apk-lock.rhai:371,697`); LevitateOS installs full `util-linux` (`levitate-rpm-lock.rhai:204`), which ships `zramctl`, `fstrim`, `fstrim.service` and `fstrim.timer`.
- Hibernation is already off on both inits (`installed-system.rhai:358-363`). So swap is needed only for memory pressure, not for resume.
- `recpart list-disks` already leaves zram devices out (`tools/recpart/src/preflight.rs:451-460`).

### No TRIM (X-09)

- No fstrim timer, no periodic job and no `discard` mount option exist anywhere in `distro/builder/os-recipes` or `tools/`.
- Correction to the audit: A/B updates do not rewrite whole roots. `recab copy` and update sync in place and write only what differs (`tools/recab/src/sync.rs:1-4`). Only a reformat (`tools/recab/src/other.rs:111-121`, called from `ab.rs:214` and `installation.rs:221`) starts the slot fresh, and `mkfs.ext4` discards the device by default. But every update still deletes and rewrites many files in the other root. Those freed blocks are never trimmed.
- The other root is not mounted between updates. A timer that trims mounted filesystems never reaches it. The booted root is mounted read-only and does not change while booted.

## Constraints and prior decisions

- Recipe is the package manager; no new package manager or store. zram and TRIM use util-linux tools both OSes already ship.
- No AI model or agent is called. Nothing here needs one.
- No compatibility layer for unreleased formats. But LevitateOS 1.0 and AcornOS 1.0 are installed, so each part says how it reaches them.
- recab: nothing old stays. The fixed 20 GiB constants are removed, not kept beside the measured default.
- AcornOS stays small and musl. The zram helper is POSIX `sh` and uses only `zramctl`, `mkswap`, `swapon`, `swapoff` (util-linux or BusyBox). No new package on either OS.
- The installed-system policy states each feature once; the init backend supplies the mechanism (`installed-system.rhai:1-5`). zram and TRIM follow that pattern.
- Messages give facts and the way forward; every gate has an override.
- CI stays quick checks. The proof is local VM scenarios (libvirt session domains, `cargo xtask`, `testing/install-tests`).
- Hibernation stays off (`no_hibernation`), so swap size need not match RAM.
- reclogin's guest design prefers memory-only swap so guest files do not reach the disk (`docs/reclogin-guest.md:285`, R2). zram fits that.

## Options considered

### Root size

1. **Lower the constant to 10 GiB.** Rejected. It is still a guess, it goes stale as the release grows, and AcornOS would get the LevitateOS number.
2. **Measure at install time by summing the live image only.** Rejected alone. The default set is installed after the base and is most of the size on the desktop (the ISO overlay was 1227 MiB of package cache, `docs/release-engineering.md` §11).
3. **The builder records the release's installed size on the live medium; recpart computes the default and minimum from it; the installer offers one size field.** Chosen. It is the fix already written in issue 1, made concrete.
4. **Let the roots grow later (resize partitions on update).** Rejected. Moving the state partition is risky on a running system. It can be a later topic.

### Swap

1. **zram-generator (systemd) and zram-init (OpenRC).** Rejected. Two packages, two config formats, one of them Rust and systemd-only. The policy should state zram once.
2. **A default swap file on `/var`.** Rejected as default. It writes memory to disk (reclogin R2), uses disk on small machines, and is not needed without hibernation. It stays available in the partition editor.
3. **One small zram helper with a systemd unit and an OpenRC service, plus OpenRC's own `swap` service for fstab swap.** Chosen.

### TRIM

1. **`discard` mount option.** Rejected. Online discard costs on every delete and some drives handle it badly. The usual practice is a weekly batch.
2. **Weekly `fstrim` of mounted filesystems only.** Not enough alone: it never reaches the unmounted other root.
3. **Weekly `fstrim` of mounted filesystems, plus recab trims the other root at the end of every write, while it has it mounted.** Chosen.

## Design

### 1. The release's installed size, recorded on the live medium

The builder writes `/usr/lib/recsetup/sizes.json` into the live overlay, beside `default-set/` (`DEFAULT_SET_DIR`, `tools/recstrap/src/lib.rs:29`). It is on the live medium only, never in an installed system.

```json
{
  "schema_version": 1,
  "base_bytes": 1650000000,
  "default_set_bytes": 3300000000,
  "parts_bytes": 1230000000
}
```

- `base_bytes`: the sum of file sizes in the system image (the same count `extract_erofs` makes, `rootfs.rs:33`). The builder knows it when it makes the erofs image.
- `default_set_bytes`: the installed size of the default set, **measured**, not summed from declarations. Declared sizes do not cover the set: `rec-apps`, `login-screen` and AcornOS's `xlibre` install prebuilt archives that declare no installed size (`recipes/rec-apps.rhai:51-53`, `recipes/login-screen.rhai:55-57`, `recipes/xlibre.rhai:18-20`), and all three are in the default sets (`distro/variants/levitate/distro.toml:206-213`, `distro/variants/acorn/distro.toml:178-186`). The builder already produces one group the way an install does, for the live network (`add_live_network`, `distro/builder/src/default_set.rs:345`): one producer run in the system context, then `system::payloads` lists every system tree of the closure. The size step does the same for every recipe of `[desktop].recipes` into a scratch work folder, and sums the file sizes of the payloads (each tree counted once). That counts packages and prebuilt archives alike. Root effects (library cache, icon and font caches) are not produced there; the install scenario's 15% check below covers them. A test ISO without a default set writes 0.
- `parts_bytes`: the sum of the release's category parts (already in the manifest as `size`, release-engineering §11).

The builder fails if it cannot compute a field, with the recipe that failed to produce. It never writes a guess. The producer runs reuse the download store the preseed already fills, so the step adds unpack and produce time to the release-medium build, not downloads.

The install scenario compares the estimate with the truth: after the software step it runs `du -sx` on the new root and fails if the real size is more than 15% above `base_bytes + default_set_bytes`. That keeps the estimate honest without a second build.

### 2. recpart computes sizes from it

New functions in `policy.rs`, replacing `DEFAULT_AB_ROOT_SIZE_MB`, `MIN_AB_ROOT_MB` and `DEFAULT_MUTABLE_MIN_ROOT_MB`:

- `need = base_bytes + default_set_bytes`.
- **Minimum A/B root** = `need × 1.25 + 1 GiB`, rounded up to a whole GiB. About 8 GiB for today's LevitateOS desktop, less for AcornOS. The 25% covers ext4 overhead and the space an update needs while Recipe replaces files.
- **Default A/B root** = `need × 2`, rounded up to a whole GiB (about 10 GiB for LevitateOS today), raised to 10% of the disk on large disks, capped at 32 GiB. On a 512 GB disk that gives 32 GiB per root; on a 40 GB disk, about 10 GiB.
- **Minimum state** = `max(4 GiB, 2 × parts_bytes + 1 GiB)`. The software step keeps the downloaded parts and the unpacked cache on state during the install.
- **Shrink to fit.** When the disk cannot hold EFI + 2 × default + minimum state, both roots shrink equally until they fit, down to the minimum. Below that the plan is refused.
- **Minimum mutable root** = `need × 1.25 + minimum state`, rounded up. The mutable root holds `/var` too.
- **Minimum disk** follows: A/B is EFI + 2 × minimum root + minimum state. For LevitateOS today that is about 1 + 16 + 4 = 21 GiB. A 40 GB disk then gets two 10 GiB roots and about 16 GiB of state.

Where recpart gets the numbers:

- New flag `--sizes FILE`, default `/usr/lib/recsetup/sizes.json`.
- If the file is missing and no explicit root size is given, recpart refuses with code `PlanGeneration` and says what to do: "The live medium has no size record (/usr/lib/recsetup/sizes.json). Give the root size yourself: --root-a-size-mb N --root-b-size-mb N (both the same), or pass --sizes FILE." That is the override.
- An explicit `--root-a-size-mb` below the computed minimum is refused with the minimum in the message, and accepted with `--allow-small-root`. The override exists because a user may know they will install little.
- Both roots must stay equal in a template plan. Different values are refused: recab copies one root into the other, so the smaller one decides anyway. The partition editor (manual layouts) keeps its own rules (`manual.rs`).

The plan output gains the numbers it used, so the TUI shows them without its own arithmetic:

```json
"size_policy": {
  "source": "/usr/lib/recsetup/sizes.json",
  "root_default_mb": 10240,
  "root_min_mb": 8192,
  "state_min_mb": 4096,
  "disk_min_mb": 21506
}
```

`SIZE_POLICY` in `contract.rs:52-66` keeps only the true constants (EFI sizes, swap minimum, boot-file room). The rest moves to this runtime field. `PLAN_SCHEMA_VERSION` goes up by one. recpart and the TUI ship together on the medium, so no reader of the old schema exists.

New read-only command for the TUI's first screen: `recpart sizes --disk D --mode ab --json` prints the same `size_policy` for that disk without making a plan.

Outside a live medium there is no size record. The disk-plan stories and stand-in runs pass `--sizes` with a fixture file kept beside the stories (`tools/tui/apps/install/disk-plan`), so they plan as on a medium. When the record is missing on a real medium, the TUI shows recpart's refusal text unchanged, with its way forward.

### 3. The installer: one size field in erase mode

In disk-plan's "Erase the disk" method:

- One field, "System size (each of the two copies)", in GiB, prefilled with `root_default_mb`.
- Under it, the live result: "Each copy: 10 GiB. Your files and settings (state): 16.3 GiB." Values below the minimum show the minimum and why: "At least 8 GiB: the system with its default software is 6.4 GiB."
- `planCommand` and `applyCommand` pass `--root-a-size-mb N --root-b-size-mb N` with the same N. Without a change by the user they still pass the default, so the shown plan is exactly what apply does (the `--expect` check in `plan-runner.ts:26-28` stays).
- Mutable mode gets no field; its root takes the disk.

### 4. recab refuses an update that cannot fit

Two checks, both before anything is written that cannot be overwritten again:

- **The copy** (`recab copy`, and step 2 of `recab update`): read the booted root's used bytes (`statvfs`) and the other root's size. Refuse when the other root is smaller than `used × 1.1 + 256 MiB`. Message: "The other root (10 GiB) cannot hold this system (9.6 GiB used). Remove system software with `recipe remove ...`, or reinstall with larger roots. Nothing was changed." Override: `--ignore-space`.
- **The release** (`recab update` only, before step 3): apply-release stages the whole new base inside the other root before it removes the old one (`release_route.rs:10-12`). So after the copy, recab reads the other root's free bytes (`statvfs` on its mount) and refuses when they are below `base_installed_bytes × 1.1 + 1 GiB`. `base_installed_bytes` is a new field in the release manifest, written by publish from the base tree (`distro/builder/src/update_release.rs`). The 1 GiB is room for the group packages apply-release reinstalls after the base. The check uses only the new release's manifest, so it also works when the booted root's own manifest (1.0) lacks the field. A manifest without the field skips this check and says so in one line. Message: "The other root has 1.2 GiB free after the copy; release 3 needs 2.1 GiB to stage its base. The other root is left as a copy of this one and has no boot entry. Remove system software, or run with --ignore-space." Override: `--ignore-space`.
- `recab status` (the recab app) shows each root's size and use, and warns when the booted root is over 80% full.

These checks are recab code. They reach a 1.0 system only once a new recab does (section "Installed 1.0 systems").

### 5. zram on both inits

One helper, `/usr/libexec/rec-zram`, POSIX `sh`, from the installed-system policy:

- `start`: if any swap device named `zram*` is already active, exit 0. Otherwise read the size: kernel parameter `rec.zram=` (`off`, or a size like `4G`), else the default `min(RAM, 8 GiB)`. Then `zramctl --find --size S --algorithm zstd`, `mkswap`, `swapon -p 100`. Disk swap from fstab keeps its lower default priority, so zram is used first.
- `stop`: `swapoff` the device, `zramctl --reset` it.
- On any error it prints what failed and exits 0, so a boot never stops on zram. The OpenRC service and systemd unit log the message.
- `rec.zram=off` on the kernel line turns it off. Once `/etc` is writable (topic `01-per-machine-state`), a file `/etc/rec-zram.conf` with `size=off` or `size=4G` does the same without touching the boot line. The helper reads the file first if it exists.
- `/etc/sysctl.d/90-zram.conf`: `vm.page-cluster = 0` (no read-ahead on compressed swap). `vm.swappiness` stays at the kernel default.

Init backend in `installed-system.rhai`:

- systemd: `usr/lib/systemd/system/rec-zram.service`, `Type=oneshot`, `RemainAfterExit=yes`, `DefaultDependencies=no`, `Before=swap.target shutdown.target`, `Conflicts=shutdown.target`, `ExecStart=/usr/libexec/rec-zram start`, `ExecStop=/usr/libexec/rec-zram stop`, `WantedBy=swap.target`. `DefaultDependencies=no` is required: with default dependencies the unit is ordered after `sysinit.target`, which is itself ordered after `swap.target`, and systemd would break that cycle by dropping a job at boot. systemd's own zram setup units use the same lines. The helper needs only the root filesystem (`/usr/bin/zramctl`, `/etc`, `/proc`), so running this early is safe. A new backend function links it into `swap.target.wants` (today's `enable` only knows `multi-user.target.wants`, `:68-75`).
- OpenRC: `etc/init.d/rec-zram` with `depend() { after localmount swap; }`, in the `boot` runlevel. Its `start` runs `rec-zram start`, then `swapon -a`, both with errors logged and ignored. That second `swapon -a` is the fix for fstab swap on a separate `/var` (section 6): Alpine's `swap` runs before `localmount`, so it cannot see a swap file there; this one runs after it. `swapon -a` skips swap that is already active, so nothing is turned on twice. Its `stop` runs `rec-zram stop`.

### 6. OpenRC `swap` for fstab swap

- Add `swap` to `base_services("openrc")` (`installed-system.rhai:83-87`) and `swap: "boot"` to `openrc_runlevel` (`:48-57`). Alpine's `openrc` package ships `/etc/init.d/swap`. The existing check in `apply` (`:434-438`) throws at build time if it does not, so a missing file cannot ship silently.
- A swap file on `/var` needs `/var` mounted first. Alpine's `swap` service runs **before** `localmount` (its `depend()`: `after clock root; before localmount`). On A/B this works, because the initramfs mounts `/var` before init (`init_installed.template:170`). On a mutable install with a separate state partition it does not, so `rec-zram`'s OpenRC service runs `swapon -a` again after `localmount` (section 5). Alpine's script is not edited: it is the `openrc` package's file.
- systemd needs nothing here: the fstab generator orders a swap file after the mount that holds it.

### 7. TRIM

Weekly, mounted filesystems:

- systemd: enable util-linux's own `fstrim.timer` (link in `timers.target.wants`, like `recupdate-notice.timer` at `distro/builder/os-recipes/install-tools.rhai:211`). It trims every mounted filesystem that supports it and skips the rest.
- OpenRC: `etc/periodic/weekly/fstrim` (mode 0755), `#!/bin/sh` then `exec fstrim -a`. BusyBox crond already runs `/etc/periodic` (it is enabled for `recupdate-notice`, `installed-system.rhai:90-98`, `install-tools.rhai:181`). With no TRIM support, `fstrim -a` prints nothing for those filesystems; the job never fails the system.

The other root, after every write:

- At the end of `recab copy` and `recab update`, while recab still has the other root mounted read-write, it calls the `FITRIM` ioctl on the mount point (the same call `fstrim` makes). `EOPNOTSUPP` and `ENOTTY` are ignored. Other errors are a warning in the report, never a failure: the update is already complete.
- The trimmed byte count goes into `SyncReport` (`sync.rs:25-35`) as `trimmed_bytes`.

The booted root needs nothing more: it was the other root when it was last written, and it was trimmed then.

No `discard` mount option is added.

## Changes by component

- `tools/recpart/src/policy.rs`: remove `DEFAULT_AB_ROOT_SIZE_MB`, `MIN_AB_ROOT_MB`, `DEFAULT_MUTABLE_MIN_ROOT_MB`. Add the size record reader and the functions in Design §2. `policy_defaults`, `min_disk_mb` and `remaining_min_mb` take the record and the disk size. Shrink-to-fit lives here.
- `tools/recpart/src/plan.rs`: `build_plan` uses the computed sizes, writes `size_policy` into the plan, and its refusal names the computed minimum and the override.
- `tools/recpart/src/cli.rs`: `--sizes`, `--allow-small-root`, `recpart sizes`. Equal-root check for template plans.
- `tools/recpart/src/types.rs`: `SizePolicy` in `PartitionPlan`; schema version up.
- `tools/recpart/src/contract.rs`: `SIZE_POLICY` keeps only fixed facts; generated `recpart.ts` regenerated with `cargo xtask gen`.
- `tools/recpart/src/manual.rs`: manual A/B roots checked against the computed minimum (same override).
- `tools/tui/apps/install/disk-plan/src/app/plan-runner.ts`: pass the root size in erase mode; add the `recpart sizes` command.
- `tools/tui/apps/install/disk-plan/src/presentation/pages.tsx` and `disk-plan-screen.tsx`: the size field and the state preview. The stories pass `--sizes` with a fixture record.
- Builder (`distro/builder/src/default_set.rs`, next to `write_medium`): produce the default set's groups as `add_live_network` does, measure the payloads, and write `sizes.json` as in Design §1.
- `distro/builder/src/update_release.rs`: the manifest gains `base_installed_bytes` (sum of file sizes in the base tree).
- `tools/recab/src/ab.rs`, `update.rs`: the copy check, the release check before step 3, `--ignore-space`, `FITRIM` at the end; `sync.rs`: `trimmed_bytes`. `recab status` shows root use. recab's REQUIREMENTS gain one line each for the space checks and the trim.
- `distro/builder/os-recipes/installed-system.rhai`: new `swap_and_trim(root, init)` called from `apply`: writes `rec-zram` and its unit (with `DefaultDependencies=no`) or its OpenRC service (`after localmount swap`, second `swapon -a`), the sysctl file, enables `fstrim.timer` or writes the weekly job; adds `swap` to OpenRC's base services and runlevel map. A small backend function for a systemd target other than `multi-user.target`.
- `testing/install-tests/src/scenarios/mod.rs:715-719`: disk sizes follow the new minimum (see Verification); the comment about 20 GiB roots goes.
- `docs/content/src/pages.ts:42`: the disk requirement. `docs/v1.0.0-issues.md` issue 1: marked fixed in the release that carries this, with the workaround kept for 1.0 media.

## Installed 1.0 systems

- **Root sizes.** Installed 1.0 A/B systems already have 20 GiB roots, which is more than the new default. They need no change. Partitions are never resized by an update.
- **Machines that could not install 1.0** (disks under about 45 GiB): the 1.0 ISO stays as it is. Until the next ISO, issue 1's workaround (`recpart apply ... --root-a-size-mb 10240 --root-b-size-mb 10240`) is the way. The next release's ISO has the field. The download page says so.
- **recab space checks and trim of the other root.** Today nothing delivers them. recab is not in the base: the live medium carries it and the install copies it in (`live_tools.rs:35-47`, `recsetup/plan.rs:626-637`). An update copies the booted root, 1.0 recab included, and apply-release leaves that file alone because the base never owned it. So a 1.0 A/B system keeps the 1.0 recab after any number of updates. This design proposes that recab ships in the base of both OSes from the next release (**D8**; the same question is open for topics 01, 12, 14, 23 and 24 in `README.md`, "Open review points", and should be decided once):
  - The builder puts `/usr/bin/recab` and its `recab-started` unit into the system image. recsetup's A/B boot step stops copying recab from the live medium (`plan.rs:626-637` goes; nothing old stays). Mutable installs carry the binary too; there it only does `recab init` at install, as today, and refuses A/B commands with its existing message.
  - The first update from 1.0 still runs the 1.0 recab: no space check, no trim, for that one update. The 20 GiB roots of 1.0 make that harmless. apply-release then writes the base's `/usr/bin/recab` into the other root. That path already holds the copied 1.0 file, which no receipt entry owns. Whether the base step takes over such a file is not settled by the code read here (`plan_base`, `tools/recipe/src/system.rs:1085`, handles files another package owns, not files no package owns). The `update-from-1.0` scenario checks it (Verification). If it does not, the base step gains one rule: a base file may replace an unowned file at the same path in an A/B other root, which is a copy of the booted root by construction.
  - From the second update on, the new recab runs the checks and the trim.
  - **If D8 is declined:** only systems installed from the next ISO get the new recab. A manual copy does not help: the booted root is read-only, and a recab copied into the other root is overwritten by the next copy from the booted root. So the plain statement for 1.0 users is then: the space checks and the other-root trim need a reinstall from the next ISO. The visible mitigation: weekly fstrim still trims every mounted filesystem, and the 20 GiB roots of 1.0 have room for years of releases at today's 5 GB.
- **zram, OpenRC swap, weekly TRIM.** All are files in the base: `/usr/libexec/rec-zram`, the unit or init script, `/etc/sysctl.d/90-zram.conf`, the `swap.target.wants`, `timers.target.wants` and `/etc/runlevels/boot` links, `/etc/periodic/weekly/fstrim`. They are new paths, not machine files (`MACHINE_FILES`, `tools/recipe/src/release.rs:57-79`), so the base replacement adds them (release-engineering §6). After the update and reboot they are active. No `fstab` change is needed, and fstab is a machine file that updates do not touch.
- **Mutable 1.0 systems** get the same files through `recupdate apply` (Recipe base replacement on `/`).
- **AcornOS caveat.** No update has ever run on AcornOS (OS-13). These changes reach AcornOS 1.0 only once that update path is proven; until then the way is a documented reinstall from the next ISO. A user who wants zram now can run `/usr/libexec/rec-zram start` after copying the script, but on A/B `/etc` is read-only, so the release notes give the plain command lines (`zramctl --find --size 4G`, `mkswap`, `swapon -p 100`) to run after each boot instead.

## Verification

All local VM scenarios through `cargo xtask` and `testing/install-tests`, on both OSes, libvirt session domains. CI only builds and runs the quick checks.

New or changed scenarios:

- **`install-small-disk`** (new): A/B install on a 40 GB virtual disk through the TUI's erase method with the default size. Passes when the plan shows roots of about 10 GiB, the install finishes, the installed system boots, and `recab update` from a local test channel completes. Run with the desktop default set on both OSes.
- **`install-min-disk`** (new): disk exactly `disk_min_mb` from `recpart sizes`; install succeeds. Disk 1 GiB below: recpart refuses with the minimum in its message; with `--root-a-size-mb` below minimum and `--allow-small-root` it proceeds.
- **`Install`** (changed): checks the size estimate (`du -sx` within 15% of `base_bytes + default_set_bytes`) and that `/usr/lib/recsetup/sizes.json` is absent from the installed root. Disk sizes in `scenarios/mod.rs:715-719` drop to 40 GB for A/B base and A/B desktop, so the normal run covers the small case too.
- **`Runtime`** (changed): after boot, `swapon --show` lists `/dev/zram0` with priority 100 on both OSes; booting with `rec.zram=off` lists none. On LevitateOS, `systemd-analyze verify rec-zram.service` exits 0 and `journalctl -b` holds no "ordering cycle" line (fail-before: the unit without `DefaultDependencies=no` shows the cycle). On AcornOS, a layout with a swap partition from the editor shows that partition active too (ACO-12).
- **`install-mutable-var-swap`** (new, AcornOS, then LevitateOS): a mutable editor layout with a separate state partition for `/var` and a 1 GiB `/var/swapfile`. After boot, `swapon --show` lists `/var/swapfile` beside `/dev/zram0`. Fail-before: with only Alpine's `swap` service enabled, the file is missing from `swapon --show`. `systemctl is-enabled fstrim.timer` on LevitateOS; `/etc/periodic/weekly/fstrim` present and executable on AcornOS; running it exits 0 on a virtio disk with `discard=unmap`.
- **`OtherRoot`** (changed): after `recab copy`, the report has `trimmed_bytes` > 0 on a disk with `discard=unmap`, and recab refuses a copy into a root too small for the booted one (made by filling the booted root in the test), naming the override; with `--ignore-space` it proceeds. For `recab update` from a local test channel: a test release whose manifest states a `base_installed_bytes` larger than the other root's free space after the copy is refused before step 3, the other root has no boot entry, and the booted root is unchanged.
- **Memory pressure** (part of `Runtime`): in a 2 GiB VM, fill a 3 GiB tmpfs with compressible data using only base tools: `mount -t tmpfs -o size=3G none /mnt/fill`, then `yes "zram pressure check 0123456789" | head -c 3221225472 > /mnt/fill/data`. Pass: the write finishes, `dmesg` shows no OOM kill, and `zramctl` shows a nonzero `DATA` for `/dev/zram0`. This text compresses far better than 3:1, so the result does not depend on luck. Random data is not tested: zram cannot help with it, and that is not a goal.
- **Update reaches a 1.0 system** (new, `update-from-1.0`): install the published 1.0 ISO, update to a test release carrying this design, reboot, run the `Runtime` checks above. Also check that the updated root's `/usr/bin/recab` is the new release's (compare its `--version` with the release; fail-before: today it stays the 1.0 binary). Then run a second update and check that its report has `trimmed_bytes`. LevitateOS first; AcornOS once its update scenario exists (OS-13).

## Owner decisions

- **D1. Default root size: `2 × installed size`, raised to 10% of the disk, at most 32 GiB?** Recommended: yes. It gives small disks room and big disks headroom for system software without wasting much.
- **D2. Minimum root: `1.25 × installed size + 1 GiB`, with `--allow-small-root` as the override?** Recommended: yes.
- **D3. zram by default on both OSes, size `min(RAM, 8 GiB)`, zstd, priority 100, and no disk swap by default?** Recommended: yes. It matches Fedora's well-used default, keeps memory off the disk (reclogin R2), and needs no new package.
- **D4. Turn zram off with the kernel parameter `rec.zram=off` (and `/etc/rec-zram.conf` once `/etc` is writable)?** Recommended: yes.
- **D5. Weekly fstrim of mounted filesystems plus recab trimming the other root after each write; no `discard` option?** Recommended: yes.
- **D6. recab refuses a copy or update that will not fit (the copy against the booted root's use, the release against the new base's installed size), with `--ignore-space`?** Recommended: yes.
- **D7. Published disk requirement: "32 GB" (comfortable), with the hard minimum shown by the installer?** Recommended: yes. The computed minimum moves with each release; the published number should not.
- **D8. recab ships in the base of both OSes from the next release, and the install stops copying it from the live medium?** Recommended: yes. It is the only way any recab fix reaches a 1.0 A/B system without a reinstall. Decide it once for all topics (`README.md`, "Open review points"). If declined, the recab parts of this design need a reinstall on 1.0 systems.
- **D9. The builder measures the default set by producing it at release-medium build time, instead of summing declared package sizes?** Recommended: yes. Declared sizes miss the prebuilt archives (`rec-apps`, `login-screen`, `xlibre`). The cost is extra build time, not downloads.

## Dependencies and rough size

- Needs:
  - The release pipeline and signing-key topics (`02-release-key-and-channel-trust`, `03-security-update-process`) to be able to publish the release that delivers this to installed systems.
  - The AcornOS update scenario (OS-13, update-path topic) before claiming the fix on AcornOS 1.0.
  - `01-per-machine-state` only for the `/etc/rec-zram.conf` override; the kernel parameter works without it.
  - The cross-topic recab delivery decision (D8) for the recab parts on 1.0 systems. Everything else here (zram, OpenRC swap, weekly TRIM, sizing on the next ISO) does not need it.
- Shares code with the update-path topic: recab's space check sits next to the other-root guard and lock from `01-per-machine-state` (RAB-05, RAB-08). Build them together.
- Unblocks: `10-guest-and-login-security` (memory-only swap for guest sessions, reclogin R2); release notes (LEV-16: "no swap" can be removed).
- Rough size: **M**. recpart sizing and the TUI field are most of it; zram, OpenRC swap and TRIM are small policy additions; recab's check and trim are small.

## Review response

- **Major: the systemd zram unit makes an ordering cycle with `sysinit.target`.** Accepted. The unit now has `DefaultDependencies=no`, `Conflicts=shutdown.target` and `Before=swap.target shutdown.target` (Design §5). `Runtime` checks `systemd-analyze verify` and the journal for "ordering cycle".
- **Major: summing RPM/apk declared sizes cannot size the default set (prebuilt archives in rec-apps, login-screen, xlibre).** Accepted. Confirmed at `recipes/rec-apps.rhai:51-53`, `recipes/login-screen.rhai:55-57`, `recipes/xlibre.rhai:18-20`. The builder now produces the default set as `add_live_network` does (`distro/builder/src/default_set.rs:345`) and measures the payloads (Design §1, D9). The 15% check in the install scenario stays.
- **Major: OpenRC's `swap` runs before `localmount`, not after; a mutable install with `/var` on its own partition still gets no swap file.** Accepted. Confirmed in the built `etc/init.d/swap` (`before localmount`), `init_installed.template:170` and `manual.rs:842`. The text is corrected (Problem, §6). `rec-zram`'s OpenRC service now runs `after localmount swap` and runs `swapon -a` again (§5). New scenario `install-mutable-var-swap` with a fail-before check.
- **Minor: the recab space check ignores what apply-release writes after the copy.** Accepted. Confirmed at `update.rs:366-379` and `release_route.rs:10-12`. A second check before step 3 compares the other root's free space with the new manifest's `base_installed_bytes` (§4). `OtherRoot` covers it.
- **Minor: the memory-pressure check has no defined workload.** Accepted. It now fills a 3 GiB tmpfs with repeated text using only base tools, and checks `zramctl` DATA and `dmesg` (Verification). No new package such as stress-ng.
- **Minor: TUI stories and stand-ins fail without `sizes.json`.** Accepted. They pass `--sizes` with a fixture; the TUI shows recpart's refusal unchanged on a medium without the record (§2).
- **Brief fact: recab ships outside `base.tar.zst`.** Accepted. The old claim "recab is in the base" was wrong (`live_tools.rs:35-47`, `recsetup/plan.rs:626-637`). "Installed 1.0 systems" now says nothing delivers the recab parts today, proposes recab in the base (D8), names the open apply-release question for the unowned 1.0 file, and says plainly that without D8 those parts need a reinstall.
- **Brief fact: no unit tests.** Already met. Verification uses only VM scenarios with fail-before checks; nothing changed.
