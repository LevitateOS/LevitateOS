# Hardware enablement: microcode, hwdb, Bluetooth audio, lock on suspend, firmware updates, printing

Findings covered: LEV-05 (high), ACO-09 (high), OS-24 (medium), ACO-13 (medium), ACO-15 (medium), X-06 (medium), X-07 (medium)

Code read in the superproject checkout on 2026-12-07, together with the 1.0 system parts in `.artifacts/parts/*/system/` and the Fedora 45 / Alpine v3.24 package indexes and packages named below. Upstream LXQt, liblxqt, lxqt-powermanagement and xdg-utils were read at the versions AcornOS pins (2.4.0, 2.4.0, 2.4.0, 1.2.1). Nothing was built or run.

## Problem

### LEV-05, ACO-09, OS-24: no CPU microcode

- Both base lists say it: `distro/variants/levitate/distro.toml:175-177` and `distro/variants/acorn/distro.toml:136-140` ("No CPU microcode: nothing puts it in front of the initramfs yet"). No ucode package is in either base lock.
- The kernel can load it early: `distro/variants/_shared/kconfig:40` (`CONFIG_MICROCODE=y`) and `:45` (`CONFIG_BLK_DEV_INITRD=y`). Late loading is not on, so the early archive is the only way.
- The installed initramfs is built once per system part by recinit (`distro/builder/src/parts.rs:212-224`, `recinit::build_install_initramfs`). The live initramfs is built in `distro/builder/src/release.rs:185-201` (`build_tiny_initramfs`) and goes into the three live UKIs (`release.rs:233-244`). Both end in `tools/recinit/src/cpio.rs:18-45`, which writes one gzip-compressed newc archive and nothing else (`cpio.rs:48-51`).
- recab writes one `initrd` line per entry, pointing at `<dir>/initramfs.img` (`tools/recab/src/entry.rs:11-13`, `:121-147`; `boot.rs:201-237`).
- An update carries exactly two boot files. `recab update` refuses a `boot.tar.zst` with anything but `vmlinuz` and `initramfs.img` (`tools/recab/src/update.rs:250-253`). `recupdate apply` uses the same two names (`tools/recupdate/src/boot.rs:31-33`).
- One reader parses the initramfs: `recab init` checks the installed initramfs with `recinit::installed::check_immutable_initramfs` (`tools/recab/src/installation.rs:173-183`). That parser opens the file as one gzip stream from byte 0 (`tools/recinit/src/installed.rs:20-44`). A file that starts with an uncompressed archive would be refused there today.
- Correction: OS-24's fix "early cpio in recab entries" would need a second `initrd` file. 1.0's `recab update` refuses that (`update.rs:250-253`). The design below puts the microcode inside `initramfs.img` instead. As the audit's own note says, `distro/builder/src/compose.rs:927-931` only filters the apps-build root.
- What the packages give us, checked on the packages themselves:
  - Fedora 45 `microcode_ctl-2.1-76`: 154 raw files in `/lib/firmware/intel-ucode/` (17 MB), no scriptlets, no caveat folder. `amd-ucode-firmware-20260916`: raw `usr/lib/firmware/amd-ucode/microcode_amd*.bin` (0.7 MB).
  - Alpine v3.24 `intel-ucode-20260812-r0` and `amd-ucode-20260519-r0` ship only `boot/intel-ucode.img` (15 MB) and `boot/amd-ucode.img`. Each is already an early archive: one member, `kernel/x86/microcode/<Vendor>.bin`.
- `/boot` is the ESP's mount point on installed systems (`tools/recpart/src/policy.rs:10`). The 1.0 AcornOS root has no `boot/` folder. Recipe's base apply already leaves `boot` out of the base (`tools/recipe/src/release.rs:83-93`, there since 2026-11-15, so 1.0 has it too), and `recab copy` skips it (`tools/recab/src/inventory.rs:21-31`). So files under the root's `boot/` are never used on an installed system. They are dead weight, and an installer that copies the root onto a target whose ESP is already mounted could put them on the ESP.
- recinit also has a standalone CLI that builds both kinds of initramfs (`tools/recinit/src/main.rs:85-115`). Nothing in xtask, the builder or the test harness calls it; the builder uses the library.

### ACO-13: no udev hardware database

- AcornOS locks `eudev`, `eudev-libs` and `eudev-openrc` (`distro/builder/os-recipes/sources/acorn-apk-lock.rhai:71-73`) but not `eudev-hwids`. The 1.0 AcornOS root has no `hwdb.d` and no `hwdb.bin`.
- `eudev-hwids-3.2.14-r6` puts 29 files in `usr/lib/udev/hwdb.d/`. Its `.trigger` runs `udevadm hwdb --update`, which writes `/etc/udev/hwdb.bin`. Package scripts and triggers never run in our builds (`distro/builder/os-recipes/alpine-apk-package-effects.rhai:5-6`).
- Correction: LevitateOS has the same gap. Its 1.0 root has `usr/lib/udev/hwdb.d/` (39 files) but no `hwdb.bin` anywhere. Fedora builds the file in a scriptlet, and scriptlets do not run here either. All that is left is `systemd-hwdb-update.service`, which is in `sysinit.target.wants`. It runs `systemd-hwdb update` into `/etc/udev/hwdb.bin` when `/usr/lib/udev/hwdb.bin` is missing. On a mutable install that works at first boot, so mutable 1.0 systems now hold an `/etc/udev/hwdb.bin` built from the 1.0 sources. systemd reads `/etc/udev/hwdb.bin` before `/usr/lib/udev/hwdb.bin`, and the unit refreshes it only when `ConditionNeedsUpdate=/etc` holds, which depends on the mtime of `/usr` itself. A Recipe apply need not change that. So the 1.0 copy goes stale and keeps shadowing any newer one. On A/B, `/etc` is read-only (B1, topic `01-per-machine-state`), so the database is never written there. Not checked at run time.
- On AcornOS, eudev's tool is `/bin/udevadm` (`sbin/udevadm` links to it). `/bin` is a real folder there, not a link to `/usr/bin`, and there is no `usr/bin/udevadm` (1.0 root in `.artifacts/parts/acorn/system/8e3c…/rootfs-source`). The root effects helper `program()` looks only under `usr/bin` (`root-effects.rhai:71-79`).
- The root effects recipe rebuilds every whole-root cache after each system change, but not this one (`distro/builder/os-recipes/root-effects.rhai:1-10`, `:338-353`). Group recipes add hwdb files of their own, for example libmtp and libgphoto2 through `gvfs-mtp` and `gvfs-gphoto2`. So the database has to follow the root, the same way the other caches do.
- Effect: no keyboard hotkey remaps, no accelerometer or pointing-stick fixes, no vendor and model names in `udevadm info` or `lsusb`. On LevitateOS A/B, no `20-net-ifname.hwdb` naming either.

### ACO-15: Bluetooth audio, lock on suspend, English-only LXQt

- **Bluetooth audio.** `recipes/bluetooth.rhai:39-42` seeds `bluez` and `blueman` on musl, and `recipes/audio.rhai:39-42` seeds PipeWire without its Bluetooth plug-in. Alpine splits the plug-in out as `pipewire-spa-bluez`, and no pins file has it. LevitateOS is fine: Fedora's `pipewire-libs` (in `desktop-libs.pins`) holds `usr/lib64/spa-0.2/bluez5/libspa-bluez5.so`.
- **Lock on suspend. Correction:** the audit and `docs/daily-driver-audit.md:240-246` say AcornOS needs `xss-lock`. Alpine has no `xss-lock` in v3.24, v3.25 or edge. LXQt 2.4 already does that job itself:
  - lxqt-session's `LockScreenManager` takes a logind "delay" inhibitor and locks on `PrepareForSleep(true)`. It is on by default (`lxqt-session 2.4.0: lxqt-session/src/sessionapplication.cpp:134`, `lockscreenmanager.cpp:51-110`, `:127-175`). elogind serves the same `org.freedesktop.login1` interface.
  - It locks with liblxqt's `lock_command`, which defaults to `xdg-screensaver lock` (`liblxqt 2.4.0: lxqtscreensaver.cpp:147-152`). With XScreenSaver running, that becomes `xscreensaver-command -lock` (`xdg-utils 1.2.1: scripts/xdg-screensaver.in:879`, `:752-753`).
  - lxqt-session's own autostart starts XScreenSaver (`etc/xdg/autostart/lxqt-xscreensaver-autostart.desktop` in `lxqt-session-2.4.0-r0`). The unlock helper `usr/libexec/xscreensaver/xscreensaver-auth` is setuid root in Alpine's package (no PAM).
  - lxqt-powermanagement's lid and idle actions suspend without locking (`lxqt-powermanagement 2.4.0: src/watcher.cpp:40-50`), but they suspend through logind, so the session's inhibitor still sees them.
  - Nobody has run this chain on AcornOS. Three things can break it: `xdg-screensaver`'s probing, suspend arriving before XScreenSaver has drawn (the inhibitor is released as soon as `xscreensaver-command` returns, since `power_actions_after_lock_delay` defaults to 0), and the setuid bit on `xscreensaver-auth`. If that bit is lost, the screen locks and cannot be unlocked.
  - The bit is very likely lost today. A system tree keeps setuid only through its target metadata (`tools/recipe/src/release.rs:18`; `core/executor/private/builtin/place.rs:119-125`), and a plain apk unpack does not carry it into that metadata. `recipes/xlibre.rhai:75-79` says exactly this for `Xorg.wrap` and sets the mode by hand. `lxqt.rhai` does not do the same for `xscreensaver-auth`. (Package outputs refuse setuid altogether, `tools/recipe/src/packages.rs:636-657`, but `lxqt` is a system group, so that rule does not apply.) Not checked on a 1.0 desktop: no desktop part is left in `.artifacts`.
  - The guest's override stays as it is: `usr/share/reclogin/guest-home/.config/lxqt/session.conf` sets `lock_command=true` (`recipes/lxqt.rhai:121-135`).
- **English-only LXQt.** Alpine ships translations as `-lang` subpackages, pulled in through `install_if` on the `lang` meta package. The group pins do not follow `install_if`, so none are locked. `recipes/lxqt.rhai:45-50` and the app recipes seed none. Alpine v3.24 has `-lang` packages for liblxqt, libfm-qt, lxqt-{about,admin,archiver,config,notificationd,openssh-askpass,panel,policykit,powermanagement,runner,session,sudo}, pcmanfm-qt, qterminal, qtermwidget, lximage-qt, screengrab, pavucontrol-qt, qps, mousepad, simple-scan, system-config-printer, blueman and openbox. Setting the session language from the installer is `docs/desktop-todo.md:365-366`, which belongs to the locales topic (LEV-13, X-04).

### X-06: firmware updates unreachable

- `recipes/firmware-updates.rhai:21-23` and `:39-41` make the group AcornOS-only (`fwupd` on musl). It is in AcornOS's default set (`distro/variants/acorn/distro.toml:184`).
- On LevitateOS, fwupd arrives only as a dependency in `recipes/plasma.pins:25`. Fedora's package ships `fwupd-refresh.timer`, but no recipe enables it.
- AcornOS has no refresh job at all. fwupd is D-Bus activated (`docs/desktop-todo.md:228-229`), which has never been tried under dbus-daemon without systemd (`docs/rec-runtime-ports.md:76`).
- No app shows firmware updates. The Updater handles mutable installs only (`tools/gui/updater/README.md:3-6`), the Recab app handles A/B, and neither knows about fwupd. Discover is not shipped and must not be (no app stores).
- `fwupd-efi`, the UEFI capsule loader, is in no seed.

### X-07: driverless printing only

- `recipes/printing.rhai:41-44`: glibc `cups`, `cups-filters`, `ipp-usb`, `avahi`; musl `cups`, `cups-filters`, `avahi`, `system-config-printer`. No group carries gutenprint, foomatic, HPLIP, SpliX or brlaser.
- Older USB printers and many lasers have no driverless mode, so they cannot print.
- AcornOS also lacks `ipp-usb`. Without it, a USB printer that only speaks IPP-over-USB cannot print, and its scanner cannot scan through eSCL. Alpine has `ipp-usb` only in edge/testing; v3.24 and v3.25 do not have it. Alpine v3.24 does have `gutenprint-cups` (74 MB installed), `hplip` (12 MB, needs python3, which `blueman` already pulls in), `splix` and `brlaser`. It has no foomatic-db.

## Constraints and prior decisions

- Recipe installs every group. Package scripts never run, so the builder and the root effects recipe do their work (`root-effects.rhai:1-33`).
- An update replaces `vmlinuz` and `initramfs.img` and nothing else (`update.rs:250-253`). 1.0 systems run 1.0 recab and 1.0 recupdate for their next update, so the boot file format they receive must keep working with that 1.0 code.
- A system group reaches an installed system only with an OS release. `apply-release` reinstalls every group the receipt holds from the release's recipes, but installs no group the receipt lacks (`tools/recipe/README.md:182-188`, `:746-748`).
- AcornOS stays small and musl-only. Nothing glibc-only goes onto it. Anything Alpine lacks is either compiled from pinned source in the Alpine apps-build root and shipped as a prebuilt, the way `xlibre` does it (`recipes/xlibre.rhai:13-24`), or left out.
- No AI anywhere. The apps hand over a written prompt ("Copy for agent") on failure.
- Gates have overrides, and text gives facts and the way forward.
- CI stays quick checks. Builds and VM scenarios run locally, and VMs are libvirt session domains.
- No app stores, no PackageKit (`docs/rec-runtime-ports.md:70`).

## Options considered

**Microcode**

- *A separate `initrd /…/ucode.img` line in recab entries* (the audit's OS-24 fix). Rejected. `boot.tar.zst` must hold exactly two files, so 1.0's `recab update` would refuse the release (`update.rs:250-253`), and so would 1.0's `recupdate`. It also adds a third file to keep in step on the ESP.
- *Load it late from `/lib/firmware` at run time.* Rejected. Late loading is off in the kernel and is unsafe on modern CPUs.
- *Ship only the current machine's microcode.* Rejected. The image does not know the machine, and the live medium has to boot anywhere.
- **Chosen:** recinit puts an uncompressed early archive in front of the gzip archive, inside `initramfs.img`, on both the installed and the live initramfs.

**hwdb**

- *Build it in the image builder only.* Rejected. Groups add `.hwdb` files after the image is built, so the database must follow each system change.
- *Let it build at boot* (systemd's unit, the eudev trigger). Rejected. Roots are read-only on A/B, and eudev has no boot unit for it.
- **Chosen:** the root effects recipe builds `usr/lib/udev/hwdb.bin` on both OSes.

**Lock on suspend**

- *xss-lock.* Rejected. Alpine has no package, it would have to be compiled from a 2014 source, and it would duplicate what lxqt-session 2.4 already does.
- *Our own small helper.* Rejected for the same reason.
- **Chosen:** keep LXQt's own mechanism, make its lock command explicit, give XScreenSaver a moment before sleep, and prove it in a VM.

**Firmware front end**

- *Discover with its fwupd backend.* Rejected: it is an app store.
- *A new fourth app.* Rejected. Firmware is part of "keeping the system up to date", which the Updater and Recab apps already own.
- *Fold fwupd into `recupdate notice`.* Rejected. It ties OS releases to a separate daemon, and the notice job already runs as full root with no sandbox (OS-42).
- **Chosen:** a shared kit page that both apps show, built on `fwupdmgr`.

**Printer drivers**

- *Put them into `printing`.* Rejected. On AcornOS that adds about 90 MB to every desktop that only needs driverless printing.
- **Chosen:** a separate `printer-drivers` group that depends on `printing`.

**ipp-usb on AcornOS**

- *Take the edge/testing apk.* Rejected. It is built against another Alpine branch, which is not strict.
- *Wait for Alpine.* Possible, but no stable branch has it.
- **Recommended:** compile it from pinned source as a prebuilt (see **D4**).

## Design

### 1. Early microcode (LEV-05, ACO-09, OS-24)

**Packages.** Add the microcode packages to the base lists, replacing the "No CPU microcode" comments:
- LevitateOS: `microcode_ctl` and `amd-ucode-firmware`.
- AcornOS: `intel-ucode` and `amd-ucode`.

**Variant contract.** A new table in each `distro.toml` names where the blobs are in the composed root and in which form:

```toml
# levitate
[boot.microcode]
GenuineIntel = { blobs = "usr/lib/firmware/intel-ucode" }
AuthenticAMD = { blobs = "usr/lib/firmware/amd-ucode", match = "microcode_amd*.bin" }
# acorn
[boot.microcode]
GenuineIntel = { early_archive = "boot/intel-ucode.img" }
AuthenticAMD = { early_archive = "boot/amd-ucode.img" }
```

**The blobs leave the root.** Late loading is off, so nothing in a running system reads these files. The builder reads each source path, builds the early archive, and then deletes that path from the composed tree before the tree is published or recorded. On AcornOS this removes `boot/intel-ucode.img`, `boot/amd-ucode.img` and the then empty `boot/` (the 1.0 AcornOS root had none). On LevitateOS it removes `usr/lib/firmware/intel-ucode/` and the `microcode_amd*.bin` files (about 17 MB per root, so about 34 MB on A/B; see **D10**). The licence files under `usr/share/licenses` stay. The base entry is recorded from the tree (`recipe --system --root TREE record-base`, `tools/recipe/src/release.rs:34-36`), so the receipt never lists the removed files. A rule goes with it: no base-owned file lives under `boot/`. The builder fails if the published system tree has anything under `boot/` but the empty mount-point folder LevitateOS already ships.

**recinit.** A new `recinit::microcode` module:
- `early_archive(sources) -> Vec<u8>` builds one uncompressed newc archive. It holds the directories `kernel`, `kernel/x86` and `kernel/x86/microcode`, and one file per vendor: `kernel/x86/microcode/GenuineIntel.bin` and `kernel/x86/microcode/AuthenticAMD.bin`. Every member has uid and gid 0, mtime 0 and mode 0644/0755, the entries are sorted, and the archive ends with `TRAILER!!!` and is padded to a 4-byte boundary. The same inputs always give the same bytes.
- A `blobs` source is the sorted concatenation of the files that match (`.xz` and `.zst` are decompressed first). An `early_archive` source is read with the newc reader, and the one member `kernel/x86/microcode/<Vendor>.bin` is taken.
- It refuses when a vendor's blob is missing or empty, and names the path and the package to lock.
- `cpio::build_archive` (`cpio.rs:18`) gains a `prefix: &[u8]` argument. It writes the prefix to the temporary file first, then the gzip stream, then renames into place as it does today. `InstallConfig` (`install.rs:20`) and `TinyConfig` (`tiny.rs:15`) each get a `microcode: Option<Vec<u8>>` field.
- `installed::inspect_installed` (`installed.rs:23`) learns the layout. If the file starts with `070701`, it reads that first archive up to `TRAILER!!!` plus padding, accepts only `kernel`, `kernel/x86`, `kernel/x86/microcode` and the two vendor files, and continues with the gzip stream at the next offset. Any other member in the first archive is refused, so a second `/init` cannot hide there. `InstalledArchive` gains `microcode: BTreeSet<String>` (the vendor names).
- The standalone CLI (`main.rs:85-115`) gains `--microcode <file>` on `build-tiny` and `build-install`. The file is an early archive, checked with the same reader (only the allowed members) and put in front as it is. Without the flag the CLI makes an image without microcode and says so on stderr. The CLI is a developer tool; the builder never calls it.

**Builder.**
- `parts.rs:212` reads `[boot.microcode]` from the rootfs being built, makes the early archive once, and keeps it in the system part's output beside the tree, as `microcode.img`. Then it deletes the source blobs from the tree. `release.rs:185` takes that `microcode.img` for the live initramfs, since the published tree no longer holds the blobs. Both builds pass the same bytes to recinit.
- After building, the builder checks the result with `inspect_installed` and fails unless both vendors are present.
- The release manifest records the vendors and the two package versions in the kernel entry (`microcode: {"GenuineIntel": "20260812", "AuthenticAMD": "20260519"}`), so the release notes and the security-update process can see which microcode a release carries.

**Size.** The installed initramfs grows from about 2-3 MB to about 18-20 MB, uncompressed, because the kernel needs it so. That is well inside the ESP budget of 128 MiB per root (`tools/recpart/src/policy.rs:117`). `boot.tar.zst` is zstd-compressed, so the download grows less. The three live UKIs grow by about 17 MB each (see **D1**).

**On failure.** A build without the blobs fails with that message, and `--no-microcode` is the override for the builder (it prints a warning and records `microcode: {}` in the manifest). A CPU that rejects a blob keeps its built-in revision. The kernel logs that and boots on.

### 2. hwdb as a root effect (ACO-13, and the LevitateOS gap)

- AcornOS base: add `eudev-hwids` (and `hwdata` if the lock asks for it).
- `root-effects.rhai`'s `program(job, names)` looks in `usr/bin`, `bin`, `usr/sbin` and `sbin`, in that order, and returns the first match. Every tool the recipe uses today is in `usr/bin`, so their results do not change.
- `root-effects.rhai` gains `hwdb(job)`, called from `build()` after `desktop_database`:
  - If the root has no `.hwdb` file in `usr/lib/udev/hwdb.d` or `etc/udev/hwdb.d`, it returns without doing anything.
  - Otherwise it finds the root's tool with `program(job, ["systemd-hwdb", "udevadm"])`: `usr/bin/systemd-hwdb` on LevitateOS, `bin/udevadm` on AcornOS. If there are `.hwdb` files but no tool, it throws: "the root has hwdb files but neither systemd-hwdb nor udevadm". It never skips silently.
  - It makes a scratch root with `farm()`-style links: `scratch/hwdb-root/usr/lib/udev/hwdb.d/*` pointing at the root's `usr/lib/udev/hwdb.d/*`, and the same for `etc/udev/hwdb.d/*` when it is present.
  - It runs `systemd-hwdb update --usr --strict --root=<scratch>`, or `udevadm hwdb --update --usr --root=<scratch>`. The same scratch-root path serves both, so eudev's `-o` option is not used.
  - It calls `keep(job, <scratch>/usr/lib/udev/hwdb.bin, "usr/lib/udev/hwdb.bin")`.
- Both udevs read `usr/lib/udev/hwdb.bin`. eudev's libexec dir on AcornOS is `/usr/lib/udev` (its `udevadm` says `--usr generate in /usr/lib/udev`).
- On LevitateOS the base gains `usr/lib/tmpfiles.d/levitate-hwdb.conf` with one line, `r /etc/udev/hwdb.bin`. Every boot removes a copy in `/etc`, so the `/usr` copy that follows the root is the one udev reads. systemd-udevd reloads the database when the file it found changes, so the removal takes effect without a restart. A person who adds a local file in `/etc/udev/hwdb.d` gets it compiled into the `/usr` copy at the next system change, or at once with `systemd-hwdb update --usr` on a mutable system; the docs say so.
- With that, `systemd-hwdb-update.service` is skipped by its own conditions on every later boot: `/usr/lib/udev/hwdb.bin` exists, `/etc/udev/hwdb.bin` does not, and the shipped `/etc/udev/hwdb.d/` is empty. If it ever runs before tmpfiles on the first boot of an updated mutable system, it writes a fresh `/etc` copy from the same files, and that copy is removed at the next boot. No unit change is needed.
- **On failure:** the effect throws with the tool's output, the same as every other cache step. Recipe's effects failure handling applies.

### 3. Bluetooth audio, lock on suspend, translations (ACO-15)

- **Bluetooth audio.** `bluetooth.rhai` adds `"pipewire-spa-bluez"` to its musl seeds. The group already depends on `audio` (`bluetooth.rhai:44`), and WirePlumber on Alpine is built without logind, so its BlueZ monitor runs without seat checks. The plug-in pulls in `sbc`, `fdk-aac`, `libldac`, `freeaptx` and `liblc3`. `fdk-aac` already raises a licence question (topic `04-source-and-licence-compliance`).
- **Lock on suspend.** `lxqt.rhai`'s `configure()` writes two settings:
  - `etc/xdg/lxqt/lxqt.conf` `[Screensaver] lock_command=xscreensaver-command -lock`, edited in place like `panel.conf` is today (`lxqt.rhai:102-106`). This removes `xdg-screensaver`'s probing from the path.
  - `etc/xdg/lxqt/session.conf` `[General] lock_screen_before_power_actions=true` and `power_actions_after_lock_delay=1000`. This holds the delay inhibitor for one second after XScreenSaver has acknowledged the lock, so it has blanked the screen before the machine sleeps. elogind's default `InhibitDelayMaxSec` is 5 s.
  - `configure()` sets the unlock helper's mode, the way `xlibre.rhai` does for `Xorg.wrap`: `target_mode(tree, "usr/libexec/xscreensaver/xscreensaver-auth", 0o4755)`. In a system tree that mode goes into the target metadata and survives install, release apply and `recab copy` (`release.rs:18`). It throws only when the file is missing, like the cursor and theme checks already in `lxqt.rhai` `configure()`. The group's packages are pinned, so an installed system reinstalls the same files the release build already configured. The throw can fire only in a release build, never first on an installed system during `apply-release`.
  - The mode is checked at build time (see Verification), not by a run-time gate on the person's machine.
  - The guest's `lock_command=true` (`lxqt.rhai:135`) stays, so a guest is never locked.
  - LevitateOS needs no change. KScreenLocker locks on resume by default. The scenario below checks it too.
- **Translations.** Each AcornOS recipe whose packages have an Alpine `-lang` subpackage seeds it next to the package: lxqt (liblxqt, libfm-qt, lxqt-*), qterminal (+qtermwidget), pcmanfm-qt, lximage-qt, lxqt-archiver, screengrab, pavucontrol-qt, qps, mousepad, simple-scan, printing (system-config-printer), bluetooth (blueman), and openbox in lxqt. `cargo xtask base groups acorn` already resolves seeds by name, and nothing more is needed. Picking the language at install time stays with the locales topic.

### 4. Firmware updates (X-06)

**Group, both OSes.** `firmware-updates.rhai`:
- `ABOUT.libc: ["glibc", "musl"]` and `systems: ["levitateos", "acornos"]`.
- `PACKAGES`: glibc `["fwupd", "fwupd-efi"]`, musl `["fwupd", "fwupd-efi"]`. Under the existing rule, packages other groups need go to desktop-libs.
- Add it to LevitateOS's `[desktop] recipes` and its "system" category.

`configure(tree)`:
- On rpm: `enable_service(tree, "fwupd-refresh.timer", "")`. That is Fedora's own unit: daily, randomised, `Persistent=true`.
- On apk: `put(tree, "etc/periodic/daily/fwupd-refresh", …, 0o755)`. The script sleeps a random 0-3600 s, as `tools/recupdate/dist/recupdate-notice.periodic` does, then runs `exec /usr/bin/fwupdmgr refresh --no-authenticate`. Catching up after the machine was off at 02:00 comes from the same mechanism the ACO-14 notice fix adds. This group uses it and does not invent a second one.
- `etc/fwupd/fwupd.conf`: `EspLocation=/boot` (`policy.rs:10`), so capsules always land on the ESP recab owns. In the LVFS remote, report upload is off (`etc/fwupd/remotes.d/lvfs.conf`: `AutomaticReports=false`, `ReportURI=` empty), so no command can upload anything.
- Both edits are made in place, and `configure()` throws if fwupd stops shipping those files.

**Front end: kit page "Device firmware"** (`tools/gui/kit/firmware.{h,cpp}`), shown by the Updater (mutable) and the Recab app (A/B) under their release section. It runs:

| Command | When | As |
|---|---|---|
| `fwupdmgr get-updates --json --no-unreported-check --no-metadata-check` | page load, F5, return to window | the person (no network) |
| `fwupdmgr refresh --json` | "Check for firmware updates" | the person; fwupd's own polkit action decides |
| `fwupdmgr update --json --assume-yes --no-reboot-check` | "Install firmware updates", after the Before page | root helper (`/usr/bin/fwupdmgr`, absolute) |
| `reboot` | "Restart now" when fwupd says a restart applies the update | root helper, as today |

- **States.**
  - No fwupd: "Firmware updates need the firmware-updates group" with an Install button that runs `recipe --system install firmware-updates`, the same way the apps install a group today.
  - Daemon not answering: the error, and "Copy for agent".
  - Up to date: "No firmware updates for this computer's devices (list from <date>)".
  - Updates found: one line per device (name, current → new version, vendor), and a "Restart required" mark for UEFI capsules.
  - Failed: fwupd's message plus "Copy for agent".
- **The Before page says:** the computer must stay on mains power, a UEFI update runs at the next start, and on A/B the update is not undone by going back to the other root. Firmware sits below both roots.
- **On failure:** no retry loop. fwupd's error text is shown as it is, with the command to run by hand.

**Docs.** A "Firmware updates" page in `docs/content` with the commands above, what LVFS is, what is sent (only the metadata download), and how to switch the refresh off. The privacy page gets one line for the daily metadata fetch from `cdn.fwupd.org`.

### 5. Printer drivers and ipp-usb (X-07)

**New group `printer-drivers`** (`recipes/printer-drivers.rhai`, kind system, `deps = ["printing"]`):
- glibc seeds: `gutenprint-cups`, `hplip`, `foomatic-db-ppds` (with `foomatic`), `splix`, `printer-driver-brlaser`. Fedora 45's spellings are to be checked when the group is locked, and any seed the lock lacks is dropped with a comment.
- musl seeds: `gutenprint-cups`, `hplip`, `splix`, `brlaser`.
- No configure beyond what CUPS reads by itself. `lpinfo -m` lists the new PPDs and drivers, and print-manager and system-config-printer show them.
- HPLIP's proprietary plug-in (`hp-plugin`) is not shipped. The ABOUT `details` text and the docs say so and give the command.
- Add it to both `[desktop] recipes` per **D3**, in the "system" category.

**ipp-usb on AcornOS:**
- A new builder recipe `distro/builder/os-recipes/ipp-usb.rhai` compiles ipp-usb from a pinned upstream release tarball, plus a pinned `go mod vendor` tarball so the build runs offline. It runs in the Alpine apps-build root, with `go`, `libusb-dev` and `avahi-dev` added to AcornOS's `apps_build_packages`.
- The tree is published as the prebuilt `printing-usb-<key16>` (`prebuilt publish`). It holds `usr/sbin/ipp-usb`, `etc/ipp-usb/ipp-usb.conf`, the quirks files and an OpenRC service file written by us: `command="/usr/sbin/ipp-usb" command_args="standalone"`, `need avahi-daemon`, `after cupsd`.
- `printing.rhai` pins it as `SOURCES.prebuilt` (the same pattern as `xlibre.rhai`), lists its files in `FILES`, and on apk calls `enable_service(tree, "", "ipp-usb")`.
- In standalone mode, ipp-usb waits for devices by itself, so no udev rule is needed.
- When Alpine ships `ipp-usb` in a stable branch the group follows (ACO-04 rebase), the prebuilt goes away and the seed takes its place. Nothing old stays.

## Changes by component

- `distro/variants/levitate/distro.toml`: base `microcode_ctl`, `amd-ucode-firmware`; `[boot.microcode]`; `firmware-updates` and `printer-drivers` in `[desktop]` and the "system" category; remove the "No CPU microcode" comment.
- `distro/variants/acorn/distro.toml`: base `intel-ucode`, `amd-ucode`, `eudev-hwids`; `[boot.microcode]`; `printer-drivers` in `[desktop]` (D3); `go`, `libusb-dev` and `avahi-dev` in `apps_build_packages`; remove the comment.
- `distro/contract`: parse `[boot.microcode]` (two forms) into the variant contract.
- Base locks, desktop locks and pins: re-lock both (`cargo xtask base lock|groups <variant>`). This is best done together with the ACO-04 v3.25 rebase.
- `tools/recinit`: `microcode.rs` (new); `cpio.rs` prefix argument; `install.rs` and `tiny.rs` config fields; `installed.rs` reads an optional leading microcode archive, refuses any other member there, and reports the vendors; `main.rs` gains `--microcode <file>`.
- `distro/builder/src/parts.rs`, `release.rs`, `release_manifest.rs`: build, check and record the microcode; delete the source blobs from the tree; fail on files under `boot/`; add the `--no-microcode` override.
- `distro/builder/os-recipes/root-effects.rhai`: `program()` searches `usr/bin`, `bin`, `usr/sbin`, `sbin`; `hwdb(job)`.
- LevitateOS base: `usr/lib/tmpfiles.d/levitate-hwdb.conf` (`r /etc/udev/hwdb.bin`), written by the builder's base step.
- `distro/builder/os-recipes/ipp-usb.rhai` (new), plus its prebuilt family in `prebuilt publish`.
- `recipes/bluetooth.rhai`: `pipewire-spa-bluez`, `blueman-lang`.
- `recipes/lxqt.rhai`: `lock_command`, the session lock settings, `target_mode` 4755 on `xscreensaver-auth`, the `-lang` seeds. The other AcornOS app recipes: their `-lang` seeds.
- `recipes/firmware-updates.rhai`: both libcs, `fwupd-efi`, refresh timer or periodic script, `fwupd.conf` and remote edits, new ABOUT text.
- `recipes/printer-drivers.rhai` (new); `recipes/printing.rhai`: the ipp-usb prebuilt and service on apk, and the ABOUT text pointing to `printer-drivers`.
- `tools/gui/kit/firmware.{h,cpp}` (new); `tools/gui/updater` and `tools/gui/recab`: show the page; the READMEs' command tables.
- `tools/recab`: no code change. It links `recinit`, so it picks up the new parser when it is next built; only `recab init` uses it. `REQUIREMENTS.md` gets one sentence that the installed initramfs may start with the microcode archive.
- `docs/content`: a "Firmware updates" page and a printing page with driver notes; `docs/desktop-todo.md:40-41` ticked when the work lands; `docs/daily-driver-audit.md:240-246` corrected (no xss-lock needed); the privacy page gets the fwupd line.

## Installed 1.0 systems

- **Microcode** arrives with the next release, with no reinstall:
  - On A/B, 1.0's `recab update` unpacks the new `boot.tar.zst` (still exactly `vmlinuz` and `initramfs.img`, `update.rs:250-253`) and copies it to the other root's entry without reading it (`boot.rs:259-285`).
  - On mutable installs, 1.0's `recupdate apply` copies the same two files (`recupdate/src/boot.rs:31-33`).
  - Only `recab init`, at install time, parses the initramfs (`tools/recab/src/installation.rs:134-183`, called from `init.rs:43`), and new installs use the new medium's recab.
  - recab itself is not delivered by any update. It lives in `usr/lib/recab/`, which `recsetup --boot ab` puts there from the live medium (`distro/builder/src/pipeline/live_tools.rs:35-47`), and the base leaves that folder out (`tools/recipe/src/release.rs:243-244`). An A/B 1.0 system keeps its 1.0 recab after the update. That is fine here: 1.0's `recab update` and `recab copy` move `initramfs.img` without reading it, and the 1.0 recab never runs `recab init` again. No reinstall and no manual step is needed for microcode.
  - The first boot of the updated root loads the microcode. A later `recab copy` carries it along (`boot.rs:239-256`).
  - Until that update, nothing can add microcode to a 1.0 system. The release notes say so.
- **hwdb** arrives with the release. The new base brings `eudev-hwids` (AcornOS) and the new `usr/lib/recipe/effects.rhai`, and `apply-release` runs the effects once at its end (`tools/recipe/README.md:191`). That writes `usr/lib/udev/hwdb.bin` into the updated root.
  - Mutable LevitateOS 1.0 systems also hold a stale `/etc/udev/hwdb.bin` from their first boot. The new base's tmpfiles line removes it at the first boot after the update, and from then on udev reads the `/usr` copy.
  - A/B LevitateOS 1.0 systems and all AcornOS 1.0 systems have no `/etc` copy, so nothing more is needed.
- **Bluetooth audio, the lock settings and translations** sit in groups that 1.0 desktops already hold (`bluetooth`, `lxqt` and the app groups). `apply-release` reinstalls held groups from the release's recipes (`README.md:182-188`), so they arrive with the update. That includes the setuid mode on `xscreensaver-auth`, which is likely missing on 1.0 AcornOS desktops. Until the update, the release notes for 1.0 say: if the lock screen does not take your password, switch to a console and run `chmod 4755 /usr/libexec/xscreensaver/xscreensaver-auth` as root (on A/B, in `/run/recab/other` and reboot into it).
- **Firmware updates:**
  - AcornOS 1.0 desktops hold `firmware-updates`, so they get the refresh job and the configuration with the release.
  - LevitateOS 1.0 systems do not hold the group. After the update, fwupd itself is still present (from desktop-libs), and the new Updater/Recab page shows "Firmware updates need the firmware-updates group" with its Install button. The release notes name the command: `recipe --system install firmware-updates`.
- **Printer drivers** are a new group on both OSes, so no 1.0 system has it. The release notes, the printing docs page and the printing ABOUT text give `recipe --system install printer-drivers`. On A/B that writes the other root, as every system change does.
- **ipp-usb on AcornOS** arrives inside the held `printing` group with the release.
- **The apps** (kit page) arrive in `rec-apps` with the release.

## Verification

All of these run locally. CI only builds the crates and runs the quick checks it runs today.

**Build-time checks** (fail the build):
- Each built initramfs starts with a microcode archive holding both vendors (through `inspect_installed`).
- The published system tree has no source blob left and nothing under `boot/` but an empty folder.
- `hwdb.bin` exists in each published system tree, and in each desktop tree after the groups install.
- `xscreensaver-auth` is mode 4755 in the lxqt tree's target metadata.
- The firmware-updates configure finds the `fwupd.conf` and LVFS remote lines it edits.

**Additions to existing scenarios** (`testing/install-tests/test-scripts/`):
- `test-installed-boot.sh`, both OSes, both modes: the booted entry's `initramfs.img` on the ESP starts with `070701` and lists `kernel/x86/microcode/GenuineIntel.bin` and `AuthenticAMD.bin` (busybox `cpio -t` reads only the first archive). QEMU does not take microcode updates, so this checks the files, not the loading.
- `runtime.sh`, both OSes: `/usr/lib/udev/hwdb.bin` exists, and `udevadm info -q property /sys/bus/pci/devices/0000:00:00.0` shows `ID_VENDOR_FROM_DATABASE`. That shows the database is read, since QEMU's devices have known vendor IDs. On LevitateOS, `systemctl is-active systemd-hwdb-update.service` is inactive and not failed, and `/etc/udev/hwdb.bin` does not exist.
- Upgraded mutable LevitateOS 1.0, in the update scenario of topic `03-security-update-process` (a 1.0 install, then the new release): before the apply, assert that `/etc/udev/hwdb.bin` exists, as 1.0's first boot left it. That is the fail-before state. After the apply and a reboot, `/etc/udev/hwdb.bin` is gone and `udevadm info` shows `ID_VENDOR_FROM_DATABASE` from the new `/usr` copy.
- AcornOS desktop, same scenario: after the apply, `stat -c %a /usr/libexec/xscreensaver/xscreensaver-auth` says `4755`.
- `desktop-boot.sh`, both OSes:
  - Firmware: `fwupdmgr get-devices --json` exits 0 as the desktop user. LevitateOS: `systemctl is-enabled fwupd-refresh.timer` says enabled. AcornOS: `/etc/periodic/daily/fwupd-refresh` is executable.
  - Printing: `lpinfo -m | grep -c gutenprint` is above 0 when `printer-drivers` is installed. AcornOS: `rc-service ipp-usb status` says started.
  - AcornOS Bluetooth: `/usr/lib/spa-0.2/bluez5/libspa-bluez5.so` exists.
  - AcornOS translations: `/usr/share/lxqt/translations/lxqt-panel/lxqt-panel_de.qm` exists.

**New scenario `suspend-lock`** (desktop, installed, both OSes). It needs the logged-in session scenario that the ACO-11 topic adds.
1. Log in through reclogin.
2. Run `loginctl suspend`. The domain has S3 enabled (`<pm><suspend-to-mem enabled='yes'/></pm>`).
3. Wake it with `virsh dompmwakeup`.
4. Check the lock:
   - AcornOS: `xscreensaver-command -time` says "locked".
   - LevitateOS: `loginctl show-session -p LockedHint` says `yes`.
5. Take a `virsh screenshot` for the contact sheet: no desktop content is visible.
6. Repeat as the guest and assert that the guest is not locked.

**GUI check.** The kit page against a stand-in `fwupdmgr`. It answers each state above as JSON and is named as a stand-in in the run's output, as the apps' other stand-in runs are.

**Real-hardware checklist** (added to ACO-11's list, one Intel and one AMD laptop per OS):
- `dmesg | grep microcode` shows "updated early" or the current revision.
- A laptop hotkey that needs hwdb works (for example a vendor's brightness or airplane-mode key).
- A Bluetooth headset plays audio on AcornOS.
- Closing the lid locks.
- `fwupdmgr get-updates` lists the machine's devices.
- One USB printer prints through ipp-usb (AcornOS), and one older printer prints through gutenprint or HPLIP.

## Owner decisions

- **D1** Put microcode in the live medium's initramfs too (+about 17 MB per live UKI, about 50 MB per ISO)? **Recommended: yes.** The installer runs on the same machines, and some errata matter while it copies data.
- **D2** Make the microcode archive required at build time, with `--no-microcode` as the only way past it? **Recommended: yes.** It is a security baseline, and the override exists for local experiments.
- **D3** Install `printer-drivers` by default on the desktops? **Recommended: yes on LevitateOS. Also yes on AcornOS:** a printer that does not work is a daily-driver blocker, and the cost is about 90 MB, mostly gutenprint. The alternative is an AcornOS opt-in with the printing ABOUT text pointing at it.
- **D4** ipp-usb on AcornOS: compile it from pinned source as the `printing-usb` prebuilt, or leave it out until an Alpine stable branch carries it (the mitigation then is the docs: use a driver from `printer-drivers` through CUPS's own USB backend)? **Recommended: compile it.** Most current USB printers and scanners need it.
- **D5** Firmware install in the apps: a button through the root helper, or only the list plus the command to type? **Recommended: the button.** The list without it leaves non-technical users stuck.
- **D6** fwupd report upload: off. **Recommended: off.** Nothing leaves the machine except the metadata download.
- **D7** UEFI capsule updates (`fwupd-efi`, which fwupd places on the ESP and starts once through `BootNext`)? **Recommended: yes.** BIOS fixes are the main value on laptops. Topic `12-uefi-boot-chain-and-secure-boot` must sign `fwupdx64.efi` if Secure Boot lands.
- **D8** A desktop notification for firmware updates? **Recommended: not now.** Firmware updates are rare. The page is seen whenever the person opens the Updater or Recab app, which the release notice already leads them to.
- **D9** `eudev-hwids` in the AcornOS base (about 10 MB of sources plus a 12-13 MB `hwdb.bin`)? **Recommended: yes.** Laptop keys and sensors depend on it. This is the size AcornOS pays to work on laptops.
- **D10** Delete LevitateOS's raw microcode files (`usr/lib/firmware/intel-ucode/`, `microcode_amd*.bin`, about 17 MB) from the root once the builder has read them? **Recommended: yes.** Late loading is off, so nothing reads them, and A/B pays for them twice. The copy in `initramfs.img` is the one the kernel uses. (AcornOS's `boot/*-ucode.img` must go in any case, since `boot/` is the ESP's mount point.)

## Dependencies and size

**Needs:**
- `04-source-and-licence-compliance`: licence texts for `intel-ucode`, `amd-ucode`, `microcode_ctl` and fdk-aac; corresponding source for gutenprint, HPLIP and the ipp-usb prebuilt.
- `05-durable-pinned-inputs`: mirror the new pins and the ipp-usb source and vendor tarballs.
- The ACO-04 rebase topic: re-lock once, on Alpine v3.25.
- The ACO-14 notice catch-up topic: the AcornOS periodic job's catch-up.
- `03-security-update-process`: its 1.0-to-next update scenario carries the upgraded-system checks above.
- The ACO-11 session scenario topic: `suspend-lock`.
- The locales topic (LEV-13, X-04): the language the translations are shown in.

**Touches:**
- `12-uefi-boot-chain-and-secure-boot`: fwupd's `BootNext` and its own Boot entry next to recab's; signing under Secure Boot.
- `17-disk-sizing-swap-trim`: the ESP budget stays at 128 MiB per root, which still fits.
- `01-per-machine-state`: `/etc/udev/hwdb.d` and `/etc/fwupd` overrides become writable on A/B once `/etc` is.
- `03-security-update-process`: microcode and fwupd releases go on the watch list.

**Unblocks:** the ACO-11 real-hardware checklist items listed above.

**Size: L.**
- Microcode: M (recinit format and parser, builder, contract).
- hwdb: S.
- ACO-15: S, plus the scenario.
- Firmware: M (group S, kit page M).
- Printer drivers: S.
- ipp-usb prebuilt: M.

## Review response

- AcornOS `boot/*-ucode.img` sits under the ESP mount point and is never removed (major): **accepted.** The builder now deletes every microcode source path from the tree after reading it, and fails on any file under `boot/`. Licence files stay. One part of the claim is not right: `apply-release` would not have written them onto the ESP, because Recipe's base apply leaves `boot` out (`tools/recipe/src/release.rs:83-93`, in place before 1.0). The dead weight and the installer risk were real.
- LevitateOS keeps 17 MB of unused raw blobs in the root (part of the same point): **accepted** as **D10**, recommended yes; the builder deletes them.
- hwdb effect looks for eudev's tool at `usr/bin/udevadm`, which AcornOS lacks (major): **accepted.** Confirmed: the 1.0 root has `bin/udevadm` only. The reviewer's fix assumed `program()` already searches four folders; it searches only `usr/bin` (`root-effects.rhai:71-79`). So `program()` is widened to `usr/bin`, `bin`, `usr/sbin`, `sbin`, and `hwdb(job)` throws, never skips, when `.hwdb` files exist but no tool does. eudev's `-o` is not used; the scratch-root path serves both udevs.
- Mutable LevitateOS 1.0 has a stale `/etc/udev/hwdb.bin` that shadows the new one (minor): **accepted.** The base gains a tmpfiles line `r /etc/udev/hwdb.bin`, "Installed 1.0 systems" says how the copy goes away, and the update scenario checks it with a fail-before assertion.
- The setuid check in `lxqt configure()` is a gate with no override that could abort a release update (minor): **accepted, in a different form.** Reading `xlibre.rhai:75-79` showed that a plain unpack drops the bit, so a check alone would just fail. `configure()` now sets the mode with `target_mode`, as `xlibre.rhai` does, and throws only when the file is missing, the same as its existing package checks. With pinned packages, that throw can fire only in the release build, never first during `apply-release`. The mode check moved to build time. 1.0 AcornOS desktops probably lack the bit today; the release notes give the `chmod` by hand until the update.
- The standalone recinit CLI is not covered (minor): **accepted.** `build-tiny` and `build-install` gain `--microcode <file>`; without it the CLI says on stderr that the image has no microcode.
- Brief fact, recab outside `base.tar.zst`: checked. recab reaches an A/B system only from the live medium (`live_tools.rs:35-47`) and is left out of the base (`release.rs:243-244`), so 1.0 systems keep 1.0 recab. This design does not need a new recab on them: 1.0 recab moves `initramfs.img` without reading it, and only `recab init` parses it. Stated in "Installed 1.0 systems".
- Brief fact, no unit tests: the design plans none. Checks are build-time failures, scenario assertions (with fail-before states), and the real-hardware list.

