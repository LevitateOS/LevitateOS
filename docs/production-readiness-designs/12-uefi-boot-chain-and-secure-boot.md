# UEFI boot entries, ESP safety, systemd-boot updates and Secure Boot

Findings covered: LEV-07 (high), OS-05 (high), OS-04 (high), RAB-03 (high), OS-16 (medium), OS-22 (medium), RAB-10 (medium), OS-32 (low), RAB-14 (low), OS-35 (low), RAB-11 (low).

Design only. Nothing here was built, booted or run. Every "works" below is a claim for the scenarios in "Verification" to prove.

## Problem (what is true today)

### No firmware boot entry (OS-04, RAB-03)

- `recab init` copies the target's systemd-boot to two places: `EFI/systemd/systemd-boot<arch>.efi` and the removable-media fallback `EFI/BOOT/BOOT<ARCH>.EFI` (`tools/recab/src/boot.rs:289-316`). It is called for both modes (`tools/recab/src/init.rs:49`, `tools/recab/src/installation.rs:243`).
- The only firmware variables recab writes are systemd-boot's own `LoaderEntryDefault` and `LoaderEntryOneShot` under the vendor GUID `4a67b082-…` (`tools/recab/src/efivars.rs:14-39`, `init.rs:68-87`, `boot.rs:176-179`). No code anywhere writes a `Boot####` load option or `BootOrder` (grep for `BootOrder`, `efibootmgr`, `Boot0` finds nothing in `tools/recab`, `tools/recstrap`, `tools/recupdate`).
- So the installed system boots only when the firmware reaches the fallback path of that disk's ESP. A laptop with a "Windows Boot Manager" or another distro first in `BootOrder` keeps booting that. Many firmwares never scan the fallback path of an internal disk that already has entries. This was already known (`docs/backend-audit.md:161-163`).

### The ESP's fallback loader is overwritten (OS-16)

- `install_loader` writes `EFI/BOOT/BOOTX64.EFI` unconditionally with `copy_durable` (`boot.rs:305-314`). On a reused ESP that file is often Windows' copy of `bootmgfw.efi` or another distro's shim. It is replaced with no check and no backup.
- `EFI/systemd/` is also the directory that `bootctl` of any other systemd-boot distro on a shared ESP owns, so recab and that distro overwrite each other's loader.

### The mutable boot step accepts any `/boot` (OS-22)

- Mutable `recab init` only calls `check_mounts`, which checks that `/boot` is a mount point (`init.rs:45-59`, `:114-125`). Any filesystem passes.
- The A/B path calls `Esp::partition()` (`installation.rs:157-158`, the only caller; defined at `boot.rs:318-331`), which requires a separately mounted **vfat**. Correction to the audit: it does not check the GPT partition type either; "the A/B vfat/ESP-type check" is a vfat-and-mount-point check only, and only at install.
- `recsetup` only warns when `/boot` is not a mount point (`tools/recstrap/src/bin/recsetup/plan.rs:582-587`).
- The mutable updater already refuses a non-vfat `/boot` (`tools/recupdate/src/boot.rs:107-117` in `prepare`), so after install the two modes disagree.

### systemd-boot is never updated (RAB-10)

- systemd-boot reaches the ESP only in `recab init`. `recab update` writes the other root's kernel and initramfs and its entry (`tools/recab/src/update.rs:381-387`) and never the loader. `recab copy` copies entries (`boot.rs:241-257`). The mutable updater writes an entry and its files (`tools/recupdate/src/boot.rs:12-17`) and never the loader.
- So every installed 1.0 system keeps the systemd-boot of 2026-11-18 forever, including any loader bug or a future SBAT revocation, while its roots move on.

### The ESP is world-readable (OS-32)

- recpart mounts the ESP with no options (`tools/recpart/src/exec.rs:443-446`), so the kernel's vfat defaults apply (`fmask=0022,dmask=0022`). recfstab copies the live mount's options into fstab (`tools/recstrap/src/fstab.rs:107`, `persistent_options` `:455-466`). The A/B fstab keeps that line as it is (`tools/recab/src/immutable.rs:87-135`, the `_ =>` arm).
- Every local user can read kernels, initramfs images and `loader/`. The only secret that can live there is systemd's `loader/random-seed`. On LevitateOS, systemd's `systemd-boot-random-seed.service` will most likely write it, because `/boot` is a real ESP (to confirm on a booted install). recab writes none, and AcornOS has no systemd.
- One consequence for the design: the recab GUI first runs `recab status --json` without root and only falls back to pkexec on a permission error (`tools/gui/recab/src/client.cpp:20-39`). `recab status` reads `loader.conf` and the entries (`tools/recab/src/ab.rs:87-100`, `boot.rs:59-103`). A private ESP makes that first read fail.

### Boot-other and update need writable EFI variables (RAB-14)

- `boot-other` calls `set_one_time_pick`, which refuses through `can_change` with "changing the boot selection needs '…', which is missing" (`boot.rs:168-172`, `efivars.rs:86-111`). Nothing tells the user that the menu works.
- `can_change` only checks that the directories exist (`efivars.rs:86-111`). A read-only efivarfs passes it, and the write then fails with a plain error instead of the "cannot change" path.
- `recab update` refuses before it downloads anything when the variables cannot be changed (`update.rs:357-362`), although only step 5 needs them. `set_default`, which `recab started` uses, already works without variables by writing `loader.conf` (`boot.rs:119-142`).
- systemd-boot shows its menu for 5 seconds on every recab-created `loader.conf` (`tools/recab/src/entry.rs:207-216`, `timeout 5`), and every A/B entry has a clear title "<NAME> (root B)" (`boot.rs:220-223`). So picking from the menu is a working path today. It is just never mentioned.

### `recab started` can reboot into the same failure (RAB-11)

- On Emergency or TimedOut, `started` reboots whenever `default_slot() != Some(booted)` (`ab.rs:314-323`). `default_slot` returns `None` both for "a foreign entry that can boot is the default" and for "no default can boot" (`boot.rs:87-103`). The second case reboots into whatever the firmware falls back to, which can be the same failing root. The audit's reading is right: it is a narrow chained case, mostly after RAB-05.

### Secure Boot must be off; UEFI only (LEV-07, OS-05)

- Both images ship systemd-boot unsigned: LevitateOS `systemd-boot-unsigned` (`distro/variants/levitate/distro.toml:114`), AcornOS Alpine's `systemd-boot` (`distro/variants/acorn/distro.toml:118`). No shim, no signing step anywhere (`tools/recuki/README.md:5`, "recuki does not sign"). The live ISO's loader comes from the rootfs (`distro/builder/src/release.rs:101`, `:261`; `tools/reciso/src/lib.rs:283`).
- Installed systems do not boot UKIs at all. Entries are Type 1 `linux` + `initrd` files (`tools/recab/src/entry.rs:132-149`). Under Secure Boot an initramfs loaded this way is not covered by any signature.
- Kernel: `CONFIG_LOCK_DOWN_KERNEL_FORCE_NONE=y` (`distro/variants/_shared/kconfig:603`). Lockdown LSM is built in (`:601-602`). Modules are signed at build time (`MODULE_SIG=y`, `MODULE_SIG_ALL=y`, per the audit's correction) but `MODULE_SIG_FORCE` is off. The kernel is vanilla kernel.org source (`distro/builder/src/pipeline/kernel.rs:31-37`, `:127`), so it has no distro patch that turns on lockdown under Secure Boot. The builder has no kernel-patch step today (`kernel.rs` passes only the source and the merged kconfig to the recipes, `:175-205`).
- The ISO is EFI-only: xorriso gets one El Torito image, `-e efiboot -no-emul-boot` (`tools/reciso/src/iso.rs:105-125`). No BIOS boot.
- The public docs say this plainly (`docs/content/src/pages.ts:39`, `docs/website/src/releases/levitateos-1.0.ts:18,29`). The 2026-11-18 decision batch accepted it as a known limit for 1.0 (`docs/release-readiness.md:7`, `:37`, decision 10 at `:319`).

### The ISO's UKIs use the build host's stub (OS-35)

- `recuki::build_uki` runs `ukify build` with `--linux`, `--initrd`, `--cmdline`, `--os-release` and no `--stub` (`tools/recuki/src/lib.rs:129-145`). ukify then uses the host's `linuxx64.efi.stub`. The builder lists `systemd-boot-unsigned` / `systemd-boot-efi` as host packages for exactly that reason (`distro/builder/src/process.rs:392-397`). So the ISO's loader comes from the pinned rootfs, but the stub inside every UKI depends on the build machine.

### What an update can carry to an installed system

This decides how every fix below reaches 1.0 systems.

- **recab is not in the base.** It is a live-medium tool (`distro/builder/src/pipeline/live_tools.rs:35-50`, `ToolLayer::Overlay`). recsetup copies it into an A/B target at install time: "recab is on the live medium, never in the system image" (`tools/recstrap/src/bin/recsetup/plan.rs:626-638`). The recab desktop app comes the same way, from the live medium's A/B-only tree (`plan.rs:639-653`, `tools/recstrap/src/lib.rs:15`). A mutable install has no recab.
- **An A/B update keeps the 1.0 recab.** `recab update` makes the other root a copy of the booted one, then runs `recipe --system apply-release` on it (`update.rs:367-377`). The base replaces an unowned file only where the base carries one (`tools/recipe/src/system.rs:809-819`). The base carries no recab, so the copied 1.0 binary stays, and so does the 1.0 `recab-started` unit that `recab install-unit` wrote. Every new root of a 1.0 A/B install runs recab 1.0, forever, unless recab joins the base.
- **The base does reach both modes.** recipe, recguest and recupdate are rootfs tools (`live_tools.rs:47-49`), so a new release brings new copies of them. New files under `/usr` and new links under `/etc` that the machine does not have arrive with the base (`system.rs:809-819`; only an existing `/etc` file is kept and the new one goes beside it).
- **`usr/lib/recab/` is never part of the base** (`tools/recipe/src/release.rs:243-244`). The A/B marker `usr/lib/recab/immutable` (`tools/recinit/src/installed.rs:6`) therefore exists only on A/B roots. Base files can use it to tell the modes apart.
- **An A/B root's own `/etc` is read-only** (`tools/recab/src/immutable.rs:1-3`). The other root is mounted read-write at `/run/recab/other` at every boot (`tools/recab/src/other.rs:13-16`). But each copy rebuilds the other root's fstab from the booted root's fstab (`tools/recab/src/sync.rs:200-201`, `fstab::for_slot`), so an edit made there is lost at the next copy.

## Constraints and prior decisions

- Recipe is the package manager; no Flatpak. No feature calls a model or starts an agent.
- AcornOS stays small, strict and musl. A UEFI PE binary (shim, systemd-boot, the stub) is not a glibc program, so taking one from Fedora does not break the "factory-compatible" rule. Nothing here adds a Linux userspace program to AcornOS.
- recab: nothing old stays. When the loader moves to its own directory, the old `EFI/systemd/` copy that recab wrote is removed, not kept beside it.
- LevitateOS 1.0 and AcornOS 1.0 are installed. The 1.0 `recab update` and `recupdate apply` drive the first update. They read `boot.tar.zst` strictly as exactly `vmlinuz` + `initramfs.img` (`distro/builder/src/update_release.rs:27`; recab `update.rs:254`). Nothing in this design may need new code in those 1.0 binaries.
- Only what is in the base reaches an installed system by update (see "What an update can carry"). A fix that lives in recab reaches 1.0 A/B systems only if recab joins the base (D12) or by a reinstall.
- Refusals give the fact and the way forward, and every gate has an override.
- No unit tests. CI stays quick checks. Proof is local VM scenarios on libvirt session domains (`tools/recqemu/src/libvirt.rs`, `testing/install-tests`) and runtime self-checks in the tools.
- The Secure Boot signing key is a release secret. How it is kept is the release-key topic's job (02); this design only states what it needs.

## Options considered

**Firmware entry**

1. *Shell out to `efibootmgr`.* Rejected (D3). It adds a package to AcornOS, and recab already writes EFI variables itself with no helper (`efivars.rs:1-4`). The load option format is small and fixed.
2. *`bootctl install`.* Rejected. It owns `EFI/systemd/` and `EFI/BOOT/` the same way recab does today, so it does not fix OS-16. AcornOS's OpenRC system has no reason to carry bootctl's policy.
3. *Keep only the fallback path and document the firmware menu.* Rejected. It is the finding.
4. *Write `Boot####` and `BootOrder` from Rust, in a library shared by recab and recupdate.* Chosen.

**Loader updates**

1. *Update the loader inside `recab update` / `recupdate apply`.* Rejected. The loader is shared by both roots. Writing it before the new root has proven it boots puts the only rollback at risk. The 1.0 binaries run that step anyway, so it would reach nobody until 1.2.
2. *Update from `recab started`.* Rejected. 1.0 A/B systems keep recab 1.0 (see "What an update can carry"), so it would never run there.
3. *Update after a proven boot, from a base-shipped `recboot-refresh` unit in both modes, only to a newer version, keeping the previous file.* Chosen. The unit and `recboot` arrive with the base. "Newer only" is also how `bootctl update` decides.

**Secure Boot**

1. *Documentation only.* This is the state today. Kept as the stop-gap until phase 2 ships, not as the answer: retail laptops and BitLocker dual-boot machines need Secure Boot on.
2. *Our own shim signed by Microsoft (shim-review).* Rejected for now. It needs a legal entity, an EV certificate, an HSM-held key, a public review that takes months, and an SBAT process. Listed as a later option in D1.
3. *Ask users to put our key into the firmware `db` (custom mode, sbctl).* Rejected as the default. Too hard and too firmware-specific for most users. It stays documented as the "own keys" path for people who want it.
4. *Fedora's Microsoft-signed shim, then our own signing key enrolled once as a MOK.* Chosen (D1). It boots with Secure Boot on, on stock firmware, with no Microsoft submission. The user confirms our key once in MokManager. A Fedora-signed kernel is not an option, because both OSes build their own kernel.
5. *Force kernel lockdown always (`LOCK_DOWN_KERNEL_FORCE_INTEGRITY`).* Rejected. It would also block unsigned out-of-tree modules (NVIDIA) on machines with Secure Boot off.
6. *Raise lockdown from userspace (recinit) when Secure Boot is on.* Rejected. The command line is unsigned (D7), so root can add `rdinit=` or `init=` to an entry and run code before recinit raises lockdown. That voids lockdown against exactly the attacker it is for.
7. *Carry the "lock down the kernel when booted with EFI Secure Boot" patch that Fedora, Debian and Ubuntu carry.* Chosen (D13). Lockdown is set inside the kernel before any userspace runs, and only when Secure Boot is on, so NVIDIA keeps working with Secure Boot off.

**BIOS boot (OS-05, second half)**

- *Add GRUB or syslinux for BIOS.* Rejected for now (D9). It means a second loader for both the live medium and installed systems, a second entry format, and a second update path. BIOS-only x86_64 machines are pre-2012 hardware. Deferred with the docs mitigation below.

## Design

The work comes in two phases. Phase 1 needs no key and no new trust. It fixes the entry, the fallback, the ESP checks and loader updates. Phase 2 adds the signed chain. Phase 1 can ship in the next release (LevitateOS 1.1, AcornOS serial 2). Phase 2 waits for D1 and for the key work of topic 02.

### 1. One ESP library: `recboot`

New crate `tools/recboot` (library plus a small binary `recboot`). It is a **rootfs** tool in `LIVE_TOOLS` (`live_tools.rs:41-50`, `ToolLayer::Rootfs`), so it is in the base of both OSes and on the live medium, and an update brings it to every installed system (D5). It owns everything on the ESP that is not an entry: the loader files, the fallback, the firmware load option, `BootOrder`, the ESP checks, the loader refresh and the Secure Boot state. recab and recupdate both link it. The duplicated pieces move into it: the systemd-boot variable reader/writer (`recab/src/efivars.rs`, `recupdate/src/boot.rs:165-260`) and recab's `install_loader` (`boot.rs:287-316`). Entries stay where they are: recab writes A/B entries, recupdate writes mutable entries.

### 2. ESP layout

```
EFI/<ID>/                         <ID> = os-release ID: levitateos, acornos
  systemd-boot<arch>.efi          the loader (phase 1)
  systemd-boot<arch>.efi.previous the loader it replaced, if any
  shim<arch>.efi                  phase 2: Fedora's signed shim
  grub<arch>.efi                  phase 2: our signed systemd-boot under the name shim starts
  mm<arch>.efi                    phase 2: MokManager, from the same shim package
  BOOT<ARCH>.CSV                  phase 2: "shim<arch>.efi,<NAME>,,<NAME> boot entry" for shim's fallback
  enroll-<ID>-key.cer             phase 2: our Secure Boot CA certificate, for MokManager
EFI/BOOT/BOOT<ARCH>.EFI           only when absent or ours (section 4)
EFI/BOOT/fb<arch>.efi             phase 2, only when EFI/BOOT is ours
loader/loader.conf, loader/entries/*.conf, <prefix>-a/, <prefix>-b/, <ID>/ ...   unchanged
```

`grub<arch>.efi` is a name, not GRUB. Fedora's shim starts `\grubx64.efi` from its own directory unless told otherwise. Using that name works for the firmware entry, for the fallback path and for shim's own fallback, with no load-option arguments. The Arch wiki documents this for systemd-boot behind shim.

**Ownership rule.** A loader file on the ESP is ours when its bytes are one of:

- the current or the `.previous` loader (or shim) in `EFI/<ID>/`;
- a loader this OS has shipped. recboot carries a short list of SHA-256 sums, `tools/recboot/shipped-loaders`: the systemd-boot (and, in phase 2, signed systemd-boot and shim) of every published release of that OS, starting with LevitateOS 1.0 and AcornOS 1.0. The release step appends the new release's sums before it builds the base. The list only grows.

The second line is what makes the 1.0 files ours. On a 1.0 ESP there is no `EFI/<ID>/` yet. recab 1.0 wrote the same file to `EFI/systemd/` and `EFI/BOOT/`, and that file is in the list. No state file on the machine is needed, so this works for mutable systems, which have no recab state. A file another distro's `bootctl` wrote to `EFI/systemd/` is not in the list, so it is foreign.

### 3. The firmware entry (OS-04, RAB-03)

`recboot::firmware::ensure_entry(esp, loader_path, description)`:

- **Precondition, checked first.** The file the entry will name exists on the ESP, was written in this run or before, re-reads with the expected bytes, and parses as a PE image with a `.sdmagic` (or, for shim, `.sbat`) section. If not, no `Boot####` is written and `BootOrder` is not touched. An entry is never made for a file that is not there.
- Reads the ESP partition facts from sysfs: partition number (`/sys/class/block/<part>/partition`), start and size (`start`, `size`, in 512-byte units, converted to the disk's `queue/logical_block_size`), and the PARTUUID (already read by `Esp::partition()`).
- Builds an `EFI_LOAD_OPTION`: attributes `LOAD_OPTION_ACTIVE`, description `<NAME>` from os-release, device path `HD(part, GPT, PARTUUID, start, size)/File(\EFI\<ID>\<loader>)/End`, no optional data. Phase 1 points at `systemd-boot<arch>.efi`; phase 2 at `shim<arch>.efi` once the shim set is on the ESP.
- Looks for existing entries of ours: any `Boot####` (EFI global GUID `8be4df61-93ca-11d2-aa0d-00e098032b8c`) whose device path has our ESP's PARTUUID and a file under `\EFI\<ID>\`, or under `\EFI\systemd\systemd-boot*.efi` while that file is ours by the ownership rule (case-insensitive). The second case catches entries a user made by hand for 1.0. The first match keeps its number and its place in `BootOrder` and is rewritten to the new path; further matches are removed and dropped from `BootOrder`. With no match, it takes the lowest free number.
- Puts our main entry first in `BootOrder`, drops duplicates and keeps every other entry in its order. Writes only when the value changes, as `efivars.rs` already does (flash wear, buggy firmware).
- Writes through efivarfs exactly like `efivars.rs:120-159`: clear `FS_IMMUTABLE_FL`, one complete write, attributes `0x7`.

A second entry, `<NAME> (previous boot loader)`, points at `systemd-boot<arch>.efi.previous` and goes second (D10). It is written only while a `.previous` file exists, under the same precondition. If a new loader fails to load or fails verification, the firmware tries the next entry. Users can also pick it from the firmware's boot menu. It does not help when a loader loads and then hangs; the docs say so.

**When the variables cannot be written.** recboot's `can_write` checks more than recab's `can_change` does today. It treats as "cannot be written" a missing `/sys/firmware/efi`, a missing or read-only efivarfs (`statvfs` `ST_RDONLY`), and an `EROFS`, `EPERM` or `EACCES` from the write itself. On AcornOS, OpenRC's `sysfs` service mounts efivarfs (recab's own OpenRC unit depends on it, `tools/recab/src/services/recab-started.openrc` `depend`). Whether it mounts it read-write is to be confirmed on a booted AcornOS install; the design works either way. Then:

- `recab init` and the loader refresh print one warning with the fact and the way forward ("the firmware entry could not be written: <error>. The system boots through `EFI/BOOT/BOOTX64.EFI` on this ESP; if the machine starts another system, choose '<NAME>' in the firmware's boot menu, usually F12, F8 or Esc"). Exit status stays success when the fallback was written.
- When the variables cannot be written **and** the fallback is foreign, nothing would make the system start. `recab init` refuses: "the firmware entry cannot be written (<error>) and EFI/BOOT/BOOTX64.EFI belongs to another system, so nothing would start <NAME>. Fix efivarfs, or pass --take-fallback to move the other file to EFI/BOOT/BOOTX64.EFI.<ID>-saved and put <NAME>'s loader there." The loader refresh never refuses; it warns with the same text.

Installing from an installed A/B system onto another disk (`init.rs:71-75`): the entry is written, but not moved first in `BootOrder`. A note says how to move it.

### 4. The fallback path (OS-16)

`recboot::loader::install` writes `EFI/BOOT/BOOT<ARCH>.EFI` only when it is absent or ours (section 2). When it is foreign, it is left alone and one line says so ("EFI/BOOT/BOOTX64.EFI belongs to another system and was left as it is; <NAME> starts from its firmware entry"). `--take-fallback` moves the foreign file aside first; it is never deleted.

### 5. ESP checks (OS-22)

`recboot::esp::check(path, level)` has two levels.

**Install level**, used by `recab init` in both modes and by recsetup's plan. It requires:

1. a separate mount point at `/boot` (today's check);
2. fstype `vfat` (today's A/B check);
3. GPT partition type `c12a7328-f81f-11d2-ba4b-00a0c93ec93b`, or MBR type `0xef` (new). It is read with low-level probing, `blkid -p -s PART_ENTRY_TYPE -o value <device>`. `target_root::blkid_tag` does not pass `-p` (`tools/recstrap/target-root/src/lib.rs:203-205`), so a probing variant is added beside it. Probing needs read access to the raw device; `recab init` and recsetup already run as root.

Refusal text: "'/boot' is <fstype> on <device> with partition type <type>, not an EFI system partition. Mount the ESP at /boot, or set the type with `sfdisk --part-type <disk> <n> U`." Override: `--esp-type-any` on `recab init` and `recsetup` (keeps 1 and 2, skips 3) for firmwares that boot a plain FAT partition. In recsetup, "`/boot` is not a mount point" becomes an error with the same text instead of a warning (`plan.rs:582-587`).

**Running level**, used by recupdate's `prepare` and by `recboot refresh`. It checks 1 and 2 only, which is what `recupdate prepare` already refuses on (`tools/recupdate/src/boot.rs:107-117`). The partition type is never a new gate on a running system: a 1.0 mutable install on a vfat partition of another type, which 1.0 allowed, keeps updating. `recboot refresh` reports a wrong type as a warning and goes on. recab's copy and update keep their current behaviour; they do not call `Esp::partition()` today and do not start to.

### 6. Loader updates after a proven boot (RAB-10)

`recboot refresh` (library call and command) does, in order:

1. `esp::check` at running level. Free-space check on the ESP (statvfs; at least twice the size of the files to write). On failure: refuse and change nothing.
2. **Source** = the booted root's own files: `/usr/lib/systemd/boot/efi/systemd-boot<arch>.efi`. In phase 2, when the ESP holds the shim set (`EFI/<ID>/shim<arch>.efi` is ours), the source is the signed set instead: `….efi.signed` and `/usr/lib/<ID>/boot/shim/`. The unsigned loader is never written over a signed one.
3. **First run on this ESP (migration).** When `EFI/<ID>/systemd-boot<arch>.efi` does not exist:
   - if `EFI/systemd/systemd-boot<arch>.efi` is ours (it is in the shipped list), copy it to `EFI/<ID>/systemd-boot<arch>.efi.previous`;
   - install the source loader to `EFI/<ID>/systemd-boot<arch>.efi` **whatever its version**, so a 1.1 with the same systemd-boot as 1.0 still moves the loader;
   - go on with step 5.
4. **Version check** (every later run). The version is read from the loader's PE `.sdmagic` section (`#### LoaderInfo: systemd-boot <version> ####`), which is what `bootctl update` compares; shim's from the `shim` line of its `.sbat` section. A file is replaced only when the root's version is strictly newer. Booting an older root after a rollback never downgrades the loader. If nothing is newer, skip to step 6.
5. **Write.** Copy the current `EFI/<ID>/systemd-boot<arch>.efi` to `.previous` (overwriting an older `.previous`; in the migration case, step 3 already set it), then write the new file with `copy_durable` (temp file plus rename, `tools/recstrap/target-root/src/lib.rs:441-450`), then `sync_dir`. Re-read and compare the written bytes. The same for `EFI/BOOT/BOOT<ARCH>.EFI` when it is ours by the ownership rule (on 1.0 it is, through the shipped list).
6. **Firmware entries.** `firmware::ensure_entry` for the main and the previous entry, under the precondition of section 3. This also repoints a hand-made 1.0 entry that names `\EFI\systemd\…`.
7. **Remove the 1.0 copy.** When `EFI/systemd/systemd-boot<arch>.efi` is ours and step 6 succeeded (or the variables cannot be written, so no entry can point at it), remove it, and `EFI/systemd/` if it is then empty. A foreign or edited `EFI/systemd/` is left alone.

Every step prints what it changed. `recboot refresh --json` gives `loader: "current" | "updated" | "migrated" | "failed: <text>"` and `firmware_entry: "ok" | "cannot-write: <text>"`.

**When it runs: the `recboot-refresh` unit, in both modes.** The unit ships in the base, so an update brings it to 1.0 systems of both modes. `distro/builder/os-recipes/installed-system.rhai` installs it and enables it through its `enable()` helper (`:69-75`).

- systemd: oneshot, `After=multi-user.target recab-started.service`. OpenRC: background service (`command_background`, like `recab-started.openrc`), `after *`.
- It runs `recboot refresh --after-boot`. That waits until the entry systemd-boot started (`LoaderEntrySelected`) is the boot default (`LoaderEntryDefault`, else `loader.conf`'s `default`), and is ours. It polls every 10 seconds, up to recab's own startup timeout (`tools/recab/src/init_system.rs:24`, 1800 s). If that never happens, it exits and changes nothing.
- **A/B** (`/usr/lib/recab/immutable` exists): the booted entry becomes the default only when recab 1.0's or a newer `recab started` has seen startup finish and made it the default (`ab.rs:307-313`). So "booted entry is the default" is the proven-boot gate, and it needs no new recab. A one-off pick of root B that fails never becomes default and never refreshes. Degraded boots do not refresh the loader; RAB-06 is a separate topic.
- **Mutable** (no marker): the newest entry is the default, so a one-off pick of an older entry never refreshes.
- `recupdate apply` and `recab update` never write the loader.
- **Install:** `recab init` calls `recboot::loader::install` (fresh ESP, no version check), then `ensure_entry`.

The unit is also a runtime self-check: its result is in the journal (or the system log on OpenRC), and `recboot status` shows the loader version on the ESP, the root's version, and the firmware entry state.

### 7. Private ESP (OS-32)

- recfstab writes `umask=0077` for a vfat mounted at `/boot`, `/efi` or `/boot/efi`, in place of the `fmask=`/`dmask=` it copied (`fstab.rs:455-466`). recpart mounts the ESP with `-o umask=0077`, so the live mount and fstab agree (`exec.rs:443`).
- `recab status` without root can then no longer read entries. Choice (D6): the GUI reads status as root from the start (`client.cpp:20-24`, `read(true)`). Its polkit action uses `auth_admin_keep`, so this is one prompt per session. The alternative, a world-readable `/run` status snapshot, adds state to recab for a cosmetic gain. An old GUI against a private ESP still works: it falls back to pkexec on the permission error (`client.cpp:20-39`).
- Installed systems: see "Installed 1.0 systems".

### 8. Menu guidance without EFI variables (RAB-14)

- `boot-other` without writable variables (recboot's `can_write`, section 3, so a read-only efivarfs counts) refuses with class BackendUnavailable as today, but the text gives the way forward: "the firmware variables cannot be changed here (<reason>). To start root B once: restart, and choose '<title of B's entry>' in the boot menu (it shows for 5 seconds; press any key to stop the timer). If root B finishes starting, it becomes the default."
- `recab update` no longer refuses up front (`update.rs:357-362` goes away). Step 5 tries the one-time pick. When the variables cannot be written, the update still succeeds. `Updated` gains `next_boot: "picked" | "choose-in-menu"`, and the text output prints the same menu line. The GUI shows it as the last step. This works because `recab started` makes a root default through `loader.conf` when variables are read-only (`boot.rs:119-124`).
- The menu text uses the entry's real `title` line, read from the ESP.

### 9. No reboot without a working default (RAB-11)

`default_slot` gets a richer answer: `Default::Root(slot)`, `Default::Foreign(id)`, `Default::None`. `started` reboots on Emergency/TimedOut only for `Root(other)` (already checked bootable) or `Foreign(id)` whose entry file exists. On `None` it does not reboot. It prints: "root <X> <health>; no other root or system is set to start by default, so the machine stays here for repair. `recab copy` from a working root, or start the live medium." `status` uses the same type (its JSON field stays `boot_default: slot | null`).

### 10. Pinned stub (OS-35)

`recuki::UkiConfig` gains `stub: PathBuf`, and `build_uki` passes `--stub`. reciso and the builder set it to `<rootfs>/usr/lib/systemd/boot/efi/linux<arch>.efi.stub`. On LevitateOS that file comes from `systemd-boot-unsigned` (already locked). On AcornOS, Alpine ships it in `systemd-efistub`, which is added to `distro/variants/acorn/distro.toml`; it is a UEFI binary, not a userspace program. `build_uki` refuses when the stub is missing. Host `ukify` stays a host tool (it only assembles sections). `systemd-boot-unsigned` / `systemd-boot-efi` drop out of the host-tool list (`process.rs:395-396`).

### 11. Phase 2: the signed chain (LEV-07, OS-05)

**Keys.** One Secure Boot CA (RSA-3072 or 4096, 15-year life), kept offline under the topic-02 rules. One signing certificate issued by it (2-year life), on the release machine like the release key. Users enroll only the CA. A leaked signing certificate is replaced by a new one from the CA. Machines keep trusting the old one until it is blocked, and blocking it needs one user action per machine (its certificate into `MokListX` through MokManager), because Fedora's shim decides SBAT revocations, not us. A leaked CA means every user re-enrolls. The compromise runbook of topic 02 covers both, and the short signing-certificate life limits the damage.

**What is signed, at release build time:**

- `systemd-boot<arch>.efi` from the rootfs, signed into `/usr/lib/systemd/boot/efi/systemd-boot<arch>.efi.signed` (the name `bootctl` also prefers). Signing uses host `systemd-sbsign` (systemd ≥ 257) or `sbsign`.
- The installed UKI. The builder builds `/usr/lib/<ID>/boot/<ID>.efi` = pinned stub + kernel + the installed initramfs (+ microcode, once the microcode topic lands), `.osrel`, `.uname`, **no `.cmdline`**. It is signed with ukify's `--secureboot-private-key` / `--secureboot-certificate`. With no `.cmdline`, systemd-stub takes the command line from the entry, so one UKI serves root A, root B and the mutable root, each with its own `root=PARTUUID=`.
- The ISO's UKIs (they do have `.cmdline`, which is then covered by the signature).
- systemd's own SBAT lines stay as built. If shim's SBAT level ever revokes that systemd generation, the fix is a release with a newer systemd-boot and stub. The loader refresh (section 6) then carries it to installed systems.

**Shim.** Fedora's `shim-x64` RPM: `shimx64.efi` (Microsoft-signed), `mmx64.efi`, `fbx64.efi`. LevitateOS locks it like any Fedora package (GPG-checked). AcornOS takes the same RPM as a pinned, hash-checked binary input; this needs the durable-input mirror of topic 05. The builder moves the files out of `/boot/efi/EFI/fedora/` (which is `NOT_BASE`, `tools/recipe/src/release.rs:82-91`) into `/usr/lib/<ID>/boot/shim/`. Fedora's `BOOTX64.CSV` is not shipped; recboot writes our own.

**Entries move to UKIs.** recab and recupdate write `efi /<dir>/<ID>.efi` plus `options root=PARTUUID=… ro rootwait panic=10 …` instead of `linux` + `initrd`. The entry grammar already lists `efi` as a boot-file key (`entry.rs:20`). `copy_slot` and `install_boot_files` copy whatever boot files the entry names, instead of assuming `linux`/`initrd` (`boot.rs:241-285`, `entry.rs:179-188`). recab's initramfs check (`installation.rs:177-183`) reads the UKI's `.initrd` section (a small PE section reader in recboot). The kernel and initramfs come from the root (`/usr/lib/<ID>/boot/<ID>.efi`), not from `boot.tar.zst`. Then a new recab update takes them from the other root after step 3. On mutable systems the new recupdate arrives with the base. On A/B systems this needs the new recab, so it needs D12; see "Installed 1.0 systems".

**Lockdown, inside the kernel (D13).** The kernel recipe carries one patch: "efi: Lock down the kernel if booted in secure boot mode" with `CONFIG_LOCK_DOWN_IN_EFI_SECURE_BOOT=y`, the patch Fedora, Debian and Ubuntu carry. The kernel sets lockdown `integrity` during early boot when the firmware reports Secure Boot on, before the initramfs runs. So an `rdinit=`, `init=` or `lockdown=none` added to the unsigned command line cannot run code with lockdown off. The builder gains a patch input for the kernel recipe (`linux-source.rhai` applies the patches the kernel metadata lists); the kernel's prebuilt key then covers the patch. The patch is rebased for each kernel line both OSes use (LevitateOS 7.3.x, AcornOS 6.18.x LTS). `LOCK_DOWN_KERNEL_FORCE_NONE` stays: with Secure Boot off the kernel starts with no lockdown, and unsigned modules (NVIDIA) still load. `MODULE_SIG_FORCE` stays off; under Secure Boot, lockdown enforces module signatures (LEV-11's MAC topic may decide otherwise for Secure Boot off). Add `CONFIG_INTEGRITY_PLATFORM_KEYRING=y`, `CONFIG_INTEGRITY_MACHINE_KEYRING=y` and `CONFIG_LOAD_UEFI_KEYS=y`, so a user's own MOK can sign an out-of-tree module (the NVIDIA topic). recinit does nothing about lockdown. At boot, recinit checks `/sys/kernel/security/lockdown` when `SecureBoot-8be4df61-…` reads 1 and prints one console line if lockdown is not `integrity` or higher. That line is a self-check for a missing patch and does not block the boot.

**Lockdown limits, in the docs.** With Secure Boot on: unsigned kernel modules do not load, `/dev/mem` writes and unsigned kexec are refused, and **hibernation is off** (lockdown `integrity` disables it). The Secure Boot page of the install guide lists these.

**First boot with Secure Boot on (live ISO).** Firmware → `EFI/BOOT/BOOTX64.EFI` = shim (Microsoft-signed, accepted) → `grubx64.efi` = our systemd-boot, signed by a CA the machine does not know → shim reports the failure and opens MokManager → "Enroll key from disk" → `enroll-<ID>-key.cer` on the ISO's ESP → reboot → booted, and the key stays in NVRAM (`MokList`). This is the flow Ventoy and other non-Microsoft-signed projects document for Fedora-derived shims. The exact screens are to be confirmed in the Secure Boot scenario. The download page and the ISO's boot menu say this in four lines with a picture.

**Installed systems.** A phase-2 install writes the shim set at `recab init` and points the firmware entry at shim. An install made from a Secure Boot live session already has the key enrolled. Nothing more is needed. A system installed with Secure Boot off, or a phase-1 system, turns it on with `recboot secure-boot prepare`. That command:

- checks that every entry of this system loads a signed UKI. If not, it says which ones and the way forward ("root A boots kernel files, not the signed image; run `recboot secure-boot prepare --convert-booted` to give root A's entry the signed image of the same root, or update first");
- on A/B, checks that the recab of the booted root writes UKI entries (`recab --version` reports the feature). recab 1.0 does not. Its next update would write a Type 1 entry, and shim would refuse that root, so the update would never start. Then it refuses with that fact and the way forward ("update once a release with recab in the base is out, or reinstall"). Override: `--allow-unsigned-updates`, which says plainly that updates will not boot until Secure Boot is turned off again;
- **installs the shim set** from the root (`/usr/lib/<ID>/boot/shim/` and the signed systemd-boot as `grub<arch>.efi`), keeping the unsigned loader as `.previous`, and points the main firmware entry at shim. With Secure Boot still off, shim starts `grub<arch>.efi` without checks, so the machine keeps booting. This moves an ESP from the unsigned to the signed loader even when both have the same systemd version, which the "strictly newer" rule alone would not do;
- places `enroll-<ID>-key.cer` on the ESP;
- prints the steps: turn Secure Boot on in firmware setup, start, enroll the key from disk in MokManager.

No `mokutil` is needed, so nothing is added to AcornOS. `recboot status` shows `secure_boot: on|off|setup-mode`, whether our CA is in `MokListRT`, and the lockdown level.

**Residual risk, stated in the docs.** The kernel command line comes from the unsigned entry, because one UKI serves several roots. With the in-kernel lockdown patch, changing it can no longer turn lockdown off or run code before lockdown. It can still change which root is mounted, or drop the system into a shell in the signed initramfs; root can already do that. recab already writes `editor 0` (`entry.rs:212-215`); recboot adds `editor no` when it finds a `loader.conf` without an `editor` line. Pinning the command line per machine (signed per-machine addons, or root discovery by partition type) is left for later.

### 12. BIOS (OS-05, deferred)

Not built. Mitigation: the download page, the install guide and the release notes keep "UEFI only (64-bit UEFI firmware, made after about 2012)". The guide adds one line: "If your computer only offers 'Legacy' or 'CSM' boot, LevitateOS cannot start on it." This is already partly there (`levitateos-1.0.ts:29`).

## Changes by component

- **`tools/recboot` (new crate):** `esp` (install and running checks, `blkid -p` type probe, free space), `firmware` (load-option encode/decode, `Boot####`, `BootOrder`, the precondition, `can_write`, the systemd-boot `Loader*` variables moved from recab and recupdate), `loader` (install, refresh, migration from `EFI/systemd/`, version read from `.sdmagic` and `.sbat`, ownership rule, `.previous`), `shipped-loaders` (SHA-256 list), `pe` (section reader for `.sdmagic`, `.initrd`, `.sbat`), `secure_boot` (state, prepare). Binary `recboot` with `status [--json]`, `refresh [--after-boot] [--json]`, `secure-boot prepare [--convert-booted] [--allow-unsigned-updates]`. The `recboot-refresh` systemd unit and OpenRC service.
- **`distro/builder/src/pipeline/live_tools.rs`:** add `recboot` as a `ToolLayer::Rootfs` tool. The release step appends the release's loader sums to `shipped-loaders` before the base is built.
- **`tools/recab`:** `boot.rs` loses `install_loader` and calls recboot; `Esp::partition` uses `recboot::esp::check` (install level). `init.rs` mutable path runs the same ESP check, calls `ensure_entry`, takes `--take-fallback` and `--esp-type-any`. `efivars.rs` moves into recboot. `ab.rs` `started`: `Default` enum and the reboot rule (RAB-11); `boot_other` gets the menu text. `update.rs`: drop the up-front refusal, add `next_boot`. `fstab::for_slot`: the one-time `umask=0077` rewrite (section 7, needs D12 for 1.0 A/B). Phase 2: entries with `efi`, boot files from the root, `--version` names the UKI-entry feature. `REQUIREMENTS.md`: new entries for the firmware entry, the fallback rule, the base-shipped loader refresh and the menu path.
- **`tools/recupdate`:** `boot.rs` uses recboot for the running-level ESP check and variables (its own copies go); phase 2 writes `efi` entries from the root's UKI.
- **`tools/recstrap`:** `fstab.rs` writes `umask=0077` for the ESP; `recsetup/plan.rs` makes the non-mount-point `/boot` an error and passes `--take-fallback` / `--esp-type-any` through; `target-root` gains a probing `blkid -p` helper.
- **`tools/recpart`:** `exec.rs` mounts the ESP with `-o umask=0077`.
- **`tools/recuki`:** `UkiConfig.stub` and `--stub`; phase 2 optional signing key and certificate.
- **`tools/reciso`:** pass the rootfs stub; phase 2: shim as `EFI/BOOT/BOOTX64.EFI`, signed systemd-boot as `grubx64.efi`, `mmx64.efi`, the `.cer` on the EFI image and the ISO root.
- **`tools/recinit`:** phase 2: the one-line lockdown self-check under Secure Boot. No lockdown write.
- **Kernel recipe and metadata (recipes submodule, `distro/builder/src/pipeline/kernel.rs`):** phase 2: a patch input; the Secure Boot lockdown patch for each kernel line; `CONFIG_LOCK_DOWN_IN_EFI_SECURE_BOOT=y`.
- **`distro/builder`:** `release.rs` passes the stub; phase 2 builds and signs the installed UKI and the loader, relocates shim, and signs the ISO UKIs. `process.rs` host tools: drop `systemd-boot-unsigned`/`systemd-boot-efi`; phase 2 add `systemd-sbsign` or `sbsigntools`. `update_release.rs`: `boot.tar.zst` unchanged (D8).
- **`distro/builder/os-recipes/installed-system.rhai`:** install and enable `recboot-refresh` in every image; the unit works in both modes.
- **`distro/variants/*/distro.toml`:** AcornOS adds `systemd-efistub`; phase 2 both add the shim input. **`_shared/kconfig`:** the three keyring options; phase 2 the lockdown option.
- **`tools/gui/recab`:** read status as root; show `next_boot: choose-in-menu`.
- **`tools/recqemu/src/libvirt.rs`:** `secure='yes'` loader, SMM and the Secure Boot OVMF pair as an option (`:94` hard-codes `secure='no'`).
- **Docs:** install guide (firmware menu, Secure Boot steps and limits including hibernation, UEFI only), `docs/content/src/pages.ts:39`, the website hardware line, release notes (what reaches A/B 1.0 systems and what needs D12 or a reinstall), `docs/backend-audit.md:161-163` marked fixed when it lands.

## Installed 1.0 systems

Only the base reaches an installed system (see "What an update can carry"). recboot and its unit are in the base; recab and the recab app are not (unless D12).

**Phase 1, mutable systems: everything arrives with one update.**

- The 1.0 `recupdate apply` installs the new release. The base carries `recboot`, the `recboot-refresh` unit and its enable link. At the first boot of the new entry, the unit runs the migration (section 6, step 3): the 1.0 loader in `EFI/systemd/` becomes `.previous`, the root's loader goes to `EFI/<ID>/` whatever its version, the fallback is updated because it is in the shipped list, the firmware entries are written only after the files are verified, any hand-made entry for `\EFI\systemd\…` is repointed, and the old copy is removed.
- The new recupdate (in the base) uses the running-level ESP check from the next update on.
- **ESP permissions.** `fstab` is a machine file, so an update never rewrites it. `recboot refresh` rewrites the options of the `/boot` vfat line once, only when they are exactly what recfstab 1.0 wrote (contain `fmask=0022,dmask=0022`), to `umask=0077`. It prints that it did, and the change applies at the next boot (D6). The release notes say so.

**Phase 1, A/B systems: the ESP fixes arrive with one update; the recab fixes need D12 or a reinstall.**

- The 1.0 `recab update` installs the new release into the other root. The base adds `recboot` and the unit there. When the new root has started and recab 1.0's `recab started` has made it the default, `recboot-refresh` sees "booted entry is the default" and runs the same migration as on mutable. So OS-04/RAB-03 (firmware entry), OS-16 (fallback only when ours), RAB-10 (loader refresh) and the `EFI/systemd/` removal all reach 1.0 A/B systems with no new recab.
- What stays 1.0 on A/B until recab is in the base: RAB-11 (no reboot without a working default), RAB-14 (menu guidance; `recab update` still refuses without writable variables), the menu text, and the ESP check at `recab init` (install time only, so it does not matter for an installed system).
- **ESP permissions on A/B.** recboot cannot fix them. The booted root's `/etc` is read-only (`immutable.rs:1-3`). An edit to the other root's fstab at `/run/recab/other` is overwritten at the next copy, because recab 1.0 rebuilds it from the booted root's fstab (`sync.rs:200-201`). With D12, the new recab's `fstab::for_slot` does the exact-match rewrite when it writes the other root, so the first update made by the new recab carries it, and it is in effect once that root boots. Without D12, a 1.0 A/B ESP stays world-readable until a reinstall. The release notes say so. The exposure is small: the readable files are kernels, initramfs images and `loader/` (section "The ESP is world-readable").
- **If D12 is yes.** The release that adds recab to the base is applied by recab 1.0. `recipe apply-release` replaces the unowned installer copy at `/usr/bin/recab` with the base's (`system.rs:813-816`, which names "the installer's recab" as such a file). The new root then runs the new `recab started` from its first boot. Every recab-side fix of this design reaches A/B systems with that one update; the fstab change arrives one update later. Topics 14 and 24 depend on the same decision.

**Both modes.**

- **Already-lost Windows fallback.** On a 1.0 install that reused a Windows ESP, recab 1.0 already overwrote Windows' fallback. Windows' own "Windows Boot Manager" firmware entry normally still exists. The release notes say how to restore the fallback from Windows (`bcdboot C:\Windows /s <ESP> /f UEFI`). Nothing can restore it automatically.
- **ESP checks, stub:** new code in the new release or build; nothing to migrate.

**Phase 2 reaches them in two steps.** First an update brings the signed files, the shim set and the patched kernel into the root. On mutable systems the new recupdate then writes UKI entries for the roots it installs. On A/B systems that needs the new recab (D12). Then the user runs `recboot secure-boot prepare`, which installs the shim set, converts the booted root's entry only with `--convert-booted`, and prints the four steps. Until a system's entries are all signed UKIs, and on A/B until recab writes UKI entries, `prepare` refuses with the facts (with the override above). If the user turns Secure Boot on in the firmware anyway, shim refuses the unsigned images and MokManager appears; turning Secure Boot off again restores booting. No reinstall is needed in either phase, except for an A/B system if D12 is no: then phase 2 needs a reinstall from a phase-2 medium (or the override, with updates that will not boot under Secure Boot).

## Verification

All in `testing/install-tests` on libvirt session domains, both OSes, both modes unless stated. No unit tests: the encoder and the ownership rule are proven by these scenarios and by recboot's own runtime checks (the re-read after every write, the precondition before every entry). New scenarios:

1. **`firmware_entry_prepopulated`**: OVMF VARS copied from the template and pre-filled with a foreign `Boot0000` (first in `BootOrder`) pointing at a small EFI program on a second ESP that powers the VM off. Install. Reboot. Pass: the VM reaches the installed login, our entry is first, `Boot0000` is still there and second. The scenario then decodes our `Boot####` bytes from the VM's VARS file with `virt-fw-vars` on the host (test-only host tool, as in scenario 9) and checks the device path, the description and `BootOrder`.
2. **`shared_esp_foreign_fallback`**: the ESP is pre-made with `EFI/BOOT/BOOTX64.EFI` = a marker file and an `EFI/other/` directory. Install. Pass: the marker file is byte-identical afterwards, and the system boots through its entry. Variant with variables made unwritable (efivarfs remounted read-only before `recab init`): `recab init` refuses with the text in section 3; with `--take-fallback` it moves the marker to `BOOTX64.EFI.<ID>-saved` and boots.
3. **`loader_refresh`**: install from the 1.0 ISO (old systemd-boot), update to a local release with a newer systemd-boot. Pass: before the new root has started, the ESP loader is unchanged and no firmware entry exists. After it becomes default, the loader is new in `EFI/<ID>/`, `.previous` holds the 1.0 loader, the two firmware entries exist in order, `EFI/systemd/` is gone, and `EFI/BOOT` matches the new loader. Boot back into the older root with `boot-other`: the loader is not downgraded. A/B and mutable.
4. **`loader_refresh_same_version`** (fail-before for the first-run gap): as 3, but the local release keeps the 1.0 systemd-boot. Fail-before: with the "strictly newer" rule alone, `EFI/<ID>/` stays empty and an entry would point at a missing file. Pass: the loader is in `EFI/<ID>/`, the firmware entry names a file that exists, the VM reboots into the installed system from the firmware entry with `EFI/BOOT/BOOTX64.EFI` deleted by the scenario.
5. **`loader_refresh_user_entry`**: on a 1.0 install, the scenario adds a hand-made `Boot0005` for `\EFI\systemd\systemd-bootx64.efi` and puts it first. Update. Pass: after the refresh `Boot0005` names `\EFI\<ID>\systemd-bootx64.efi`, keeps its place, and no entry names a missing file.
6. **`esp_checks`**: recsetup with `/boot` on ext4, with `/boot` not mounted, and with a vfat `/boot` of type Linux data. Pass: each one is refused with the stated text; `--esp-type-any` passes the third. Then a mutable install made with `--esp-type-any` updates without a refusal, and `recboot refresh` only warns about the type.
7. **`boot_other_no_efivars`**: on an installed A/B system with efivarfs remounted read-only, `recab boot-other` prints the menu line and `recab update` finishes with `next_boot: choose-in-menu`. The scenario then picks the entry by `virsh send-key` in the menu, and `recab started` makes it the default through `loader.conf`. On AcornOS the scenario first records how OpenRC mounted efivarfs.
8. **`other_root.rs` extended (RAB-11)**: remove the default root's entry, make the booted root fail startup. Pass: no reboot, and the repair message is on the console.
9. **`esp_private`**: `findmnt /boot -o OPTIONS` shows `fmask=0077,dmask=0077` on a new install. The mutable 1.0 upgrade path rewrites fstab once. On A/B with D12, the second update after 1.0 brings the private mount.
10. **Build check (local, `cargo xtask`)**: `ukify inspect` on every ISO UKI shows the stub version equal to the rootfs's systemd version (OS-35). The release step fails when the release's loader sum is missing from `shipped-loaders`.
11. **`secure_boot` (phase 2)**: OVMF's Secure Boot build (`OVMF_CODE.secboot.fd` with Microsoft keys enrolled in its VARS), libvirt `secure='yes'` and SMM. Run A: boot the ISO, drive MokManager by send-key and screenshots, enroll from disk, install, boot. Run B (deterministic, for repeat runs): put our CA into `db` of a VARS copy with `virt-fw-vars`. Pass: both boot; `/sys/kernel/security/lockdown` shows `[integrity]`; `insmod` of an unsigned test module fails; an unsigned UKI planted as an entry is refused by shim/systemd-boot. Fail-before for the lockdown bypass: an entry with `rdinit=/bin/sh` added runs a script that reads `/sys/kernel/security/lockdown` and tries `insmod` of the unsigned module; without the patch it shows `[none]` and the module loads, with the patch `[integrity]` and the load fails. Run C: an install with Secure Boot off, then `recboot secure-boot prepare`, then Secure Boot on: it boots after enrolment. Run D: on an A/B system whose recab writes Type 1 entries, `prepare` refuses with the stated text.

Each scenario needs a real UEFI firmware, so none of them goes into CI.

## Owner decisions

- **D1. Secure Boot route.** Recommended: Fedora's Microsoft-signed shim plus our own CA enrolled once through MokManager (phase 2). Microsoft signing of our own shim stays a later option, once there is an organisation to hold the key. If no: keep documentation only and close LEV-07/OS-05 as known limits.
- **D2. Same chain for AcornOS**, with Fedora's shim RPM as a pinned UEFI binary input (no userspace program added). Recommended: yes; the two OSes keep one boot design, and this also answers half of ACO-10.
- **D3. Write `Boot####` from Rust instead of `efibootmgr`.** Recommended: Rust. It adds no package to AcornOS, and it matches how recab already writes variables.
- **D4. Move the loader to `EFI/<ID>/` and remove the 1.0 `EFI/systemd/` copy when it is ours by the shipped list.** Recommended: yes ("nothing old stays", and it stops fights with other systemd-boot distros on a shared ESP).
- **D5. One shared crate and binary `recboot`, a rootfs tool in the base of both images, with the `recboot-refresh` unit in both modes.** Recommended: yes; it is the only way the loader fixes reach 1.0 A/B systems without D12, and it removes the second copy of the variable code.
- **D6. Private ESP (`umask=0077`).** It costs one password prompt when the recab GUI opens. Also: may `recboot refresh` rewrite a mutable 1.0 system's fstab line once? Recommended: yes to both, with the exact-match rule. A/B 1.0 systems get it only with D12.
- **D7. Installed systems boot one signed UKI without `.cmdline`, with the command line from the entry.** Recommended: yes in phase 2, together with D13; accept and document the unsigned command line as residual risk.
- **D8. Keep publishing `boot.tar.zst` (`vmlinuz` + `initramfs.img`) so 1.0 updaters can do the first update.** Recommended: yes until a release states a minimum updater version (the support topic).
- **D9. BIOS boot.** Recommended: defer; keep "UEFI only" in all docs.
- **D10. A second firmware entry for the previous loader.** Recommended: yes; it costs one variable and helps exactly when a new loader fails to load or verify.
- **D11. Key lifetimes.** Recommended: CA 15 years offline, signing certificate 2 years; custody per topic 02.
- **D12. Put recab (and the recab app) into the base of both OSes**, with its `recab-started` unit gated on `/usr/lib/recab/immutable` (`ConditionPathExists=` on systemd, a check in the OpenRC script), so mutable systems carry the binary but run nothing. Recommended: yes, decided once together with topics 14 and 24. Without it, RAB-11, RAB-14, the A/B private ESP and phase 2 on A/B reach 1.0 A/B systems only by a reinstall, and the same holds for every recab-side fix of every topic. With it, one update carries them. The contract line "a mutable install has no recab" (`distro/contract/src/registry.rs:188`) changes to "a mutable install runs no recab".
- **D13. Carry the in-kernel "lockdown under EFI Secure Boot" patch** for both kernel lines, with a patch input for the kernel recipe. Recommended: yes in phase 2. It is the only way lockdown holds against root while the command line is unsigned (D7). If no: phase 2 states that lockdown does not hold against root, or moves to UKIs with a signed `.cmdline` and root discovery by partition type.

## Dependencies and rough size

- Needs: **02-release-key-and-channel-trust** for the Secure Boot CA and signing-key custody (phase 2 only). **05-durable-pinned-inputs** for AcornOS's pinned shim RPM (phase 2). A published next release (1.1 / AcornOS serial 2) to carry phase 1 to installed systems. D12, shared with **14** and **24**, for the recab-side fixes on 1.0 A/B systems.
- Works with: the boot-robustness topic for RAB-02/RAB-05/RAB-06/RAB-07. `recab started` changes in both, so land the RAB-11 rule together with the degraded-boot rule. The microcode topic (LEV-05/OS-24) adds a `.ucode` part to the same UKI. The disk-encryption topic (LEV-06/OS-06) will want the signed UKI and lockdown before any TPM2 unlock. The installer boot-step topic (OS-07) passes `--take-fallback`/`--esp-type-any` from the app. The MAC topic (LEV-11) decides `MODULE_SIG_FORCE` with Secure Boot off.
- Unblocks: ACO-10 (Secure Boot half); dual-boot with BitLocker machines; retail laptops in the hardware test runs.
- Size: phase 1 **L** (recboot crate and unit, recab/recupdate/recstrap changes, seven scenarios). Phase 2 **XL** (key ceremony, signed builds for two OSes, shim intake, kernel patch for two lines, UKI entries, Secure Boot OVMF scenarios with MokManager). Overall **XL**.

## Review response

- (major) A/B 1.0 systems never get a new `recab started`, because recab is not in the base: **accepted**. Confirmed at `plan.rs:626-638`, `live_tools.rs:35-50`, `update.rs:367-377`, `system.rs:809-819`. The loader refresh moved out of recab into the base-shipped `recboot-refresh` unit, in both modes, gated on "booted entry is the default and ours" (section 6). New subsection "What an update can carry". "Installed 1.0 systems" now lists what reaches A/B without recab and what needs D12 or a reinstall. New D12.
- (major) The first refresh on a 1.0 ESP is unspecified and can write a dead first entry; the 1.0 fallback counts as foreign: **accepted**. Section 6 step 3 is an explicit migration that installs the root's loader whatever its version and keeps the 1.0 file as `.previous`. Section 3 adds a precondition: no `Boot####` without a verified file. The ownership rule (section 2) adds a list of shipped loader sums, so the 1.0 `EFI/systemd/` and `EFI/BOOT/` files count as ours. New scenario 4 for the same-version case.
- (major) Userspace lockdown with an unsigned command line lets root bypass it with `rdinit=`: **accepted**. Lockdown moves into the kernel with the Secure Boot lockdown patch (D13, section 11). The recinit write is dropped; recinit keeps only a one-line self-check. Residual risk rewritten. Scenario 11 gains a fail-before run with `rdinit=`.
- (minor) `recboot-refresh` as "mutable only" lands on A/B roots too: **accepted**. It is now the refresh path for both modes; `/usr/lib/recab/immutable` (never in the base, `release.rs:243-244`) tells the modes apart where needed.
- (minor) `blkid_tag` has no `-p`; `Esp::partition` is only called at install; the type gate on running systems has no override: **accepted**. Confirmed at `target-root/src/lib.rs:203-205` and `installation.rs:158`. A probing `blkid -p` helper is added. The type check runs at install level only, with `--esp-type-any` on `recab init` and recsetup. Running systems check mount and vfat as today; refresh warns. Scenario 6 covers a 1.0-style mutable system updating.
- (minor) "Strictly newer" cannot move an ESP from the unsigned to the signed loader of the same version: **accepted**. `secure-boot prepare` now installs the shim set and the signed loader. Refresh then follows the signed set and never writes the unsigned loader over it.
- (minor) Removing `EFI/systemd/` leaves hand-made entries dead: **accepted**. Section 3 matches entries for `\EFI\systemd\systemd-boot*.efi` on our PARTUUID and repoints them in place before step 7 removes the file. New scenario 5.
- (minor) The A/B fstab rewrite arrives one update late at best, or never: **accepted**. The design states it plainly. recboot cannot do it on A/B: the booted `/etc` is read-only (`immutable.rs:1-3`), and the other root's fstab is rebuilt from the booted one at every copy (`sync.rs:200-201`), so a `/run/recab/other` edit would be lost. It arrives with the new recab's `for_slot` (D12), or with a reinstall.
- (minor) efivarfs on AcornOS; `can_change` only checks directories: **accepted**. Confirmed at `efivars.rs:86-111`. recboot's `can_write` treats a read-only efivarfs and `EROFS`/`EPERM`/`EACCES` as "cannot be written", so the warning and menu paths run. Scenario 7 records how OpenRC mounts efivarfs.
- (minor) `efibootmgr` cannot read a VARS file; hibernation under lockdown not mentioned: **accepted**. Scenario 1 uses `virt-fw-vars`. The Secure Boot limits in the docs list hibernation.
- (uncovered) OS-05 BIOS half deferred by D9: **kept deferred**. The mitigation users see stays: "UEFI only" on the download page, the guide and the release notes, plus the Legacy/CSM line (section 12).
- (uncovered) LEV-07 solved only with D1 and after topics 02 and 05: **kept**. Until then the Secure Boot limit stays on the public pages (`pages.ts:39`, `levitateos-1.0.ts:18,29`), and phase 1 does not depend on it.
- (uncovered) Topics 14 and 24 make the same recab-in-base assumption: **taken up as D12**, to be decided once for all three topics. This design no longer depends on it for the loader fixes.
