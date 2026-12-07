# Release live media without test hooks

Findings covered: OS-15 (medium), LEV-18 (low), OS-34 (low), LEV-19 (low)

## Problem

What is true today. All line numbers are from the tree on 2026-12-07.

**One live initramfs for every product, with the injection reader always on (OS-15, LEV-18).**
- The combiner builds the live initramfs the same way for every ISO product, the `release` product included (`distro/builder/src/release.rs:185-202`). `recinit::TinyConfig` has no field that changes what the init does (`tools/recinit/src/tiny.rs:15-33`).
- The rendered `/init` imports a boot-injection payload with no opt-in (`tools/recinit/templates/init_tiny.template:149-172`). It reads the QEMU fw_cfg entry first, then any block device labelled `BOOT_INJECT` (`tools/recinit/src/live.rs:190`). It writes the `SSH_AUTHORIZED_KEY(S)` values into `/root/.ssh/authorized_keys` of the live root (`init_tiny.template:174-188`).
- The live overlay enables `sshd` on every live product: `live_service_units()` returns `["sshd"]` with no product check (`distro/contract/src/schema.rs:316-318`), and `live-overlay.rhai:51-52` enables it.
- NetworkManager brings up every interface in the live session (`live-overlay.rhai:5-9`), and root has an empty password (`live-overlay.rhai:34-37`).
- Result: anyone who can leave a `BOOT_INJECT` USB stick or CD in the machine before the user boots the release ISO gets root over SSH from the network for as long as the live session runs. Physical access at the console already gives a root shell, so what the hook adds is the remote channel. The audit's text is right.

**Correction to the audit's open question (section "Not checked").** The published 1.0 ISOs do contain the hook. The local release runs have the same ISO hashes as the published `release.json` files: LevitateOS `ae11db44…` (`.artifacts/out/levitate/releases/release/A1dxUUdTNMkuVDDA/`) and AcornOS `1d6e9555…` (`.artifacts/out/acorn/releases/release/A1e8E8G9C6alXhDL/`). In both, the `initramfs-live.cpio.gz` next to the ISO contains the `BOOT_INJECT` reader. The installed initramfs (`initramfs-installed.img`) in the same run directories does not contain it.

**Dead parts of the channel.**
- No variant kernel has `CONFIG_FW_CFG_SYSFS`, so the fw_cfg branch can never fire (`testing/install-tests/src/boot_injection.rs:1-5`; no `FW_CFG` in `distro/variants/*/kconfig`).
- Nothing passes `boot_injection=required` (`live.rs:163`, `init_tiny.template:66-71,189-190`). Only those two files mention it.

**Serial test profile (OS-34).** `live-overlay.rhai:42-45` writes recqemu's guest profile (`tools/recqemu/guest/serial-test.sh`) to `etc/profile.d/99-serial-test.sh` in every live overlay. The release overlay gets it too. On ttyS0 it turns echo off, empties `PS1` and prints `___SHELL_READY___`. The comments at `live-overlay.rhai:42-44` and `distro/builder/src/pipeline/overlay.rs:99-101` already say it should be switched on through the test channel. That has not been done. The audit is right. Impact is small: a user on a real serial console sees no echo and no prompt.

**Forced video mode (LEV-19).** `shared_tokens()` puts `video=1920x1080` on every live UKI of every product (`distro/builder/src/release.rs:57-68`, used by `kernel_cmdline` at `:86-97` and `:235-237`). The token goes to every connector. On a 1366x768 or 1280x1024 panel it can mean a scaled, blurry console or a blank screen. On 4K it gives up the native mode. Its only consumer is the install screen's size check: `xtask/src/tasks/tui/check.rs:24-26` assumes 240x67 cells. systemd-boot already asks the firmware for its largest mode (`console-mode max`, `tools/reciso/src/lib.rs:292`). The kernel has only the 8x16 font (no `CONFIG_FONT_TER16x32` in `distro/variants/_shared/kconfig`), so on a 4K panel the console would be 480x135 tiny cells without the forced mode. This is probably why the token was added. The audit is right.

**Why the hooks cannot just be deleted: tests boot the release ISO.**
- `desktop-boot` boots `ProductId::Release`. With `--flavour desktop`, `install` and `build-preflight` do too (`distro/contract/src/registry.rs:209-236`).
- These scenarios log in over SSH with a key the harness injects (`testing/install-tests/src/scenarios/mod.rs:251-259,572-586`; ISO built at `boot_injection.rs:37-60`, attached as a CD at `qemu/session.rs:201-202`). They drive the serial console through the ready marker.
- Removing the hooks from `release` alone would break the desktop scenarios.

## Constraints and prior decisions

- What we test should be what we ship, as far as possible. The fix must not make the shipped ISO a build that no scenario boots.
- CI is quick checks only. Product builds and VM scenarios run locally (`cargo xtask build`, `cargo xtask test`). VMs are libvirt session domains (`tools/recqemu/src/libvirt.rs`).
- No compatibility layers. Old pieces get removed, not kept beside the new ones.
- AcornOS stays small and strict. Nothing here adds packages to it.
- Gates always have an override, and their text gives the facts and the way forward.
- LevitateOS 1.0 and AcornOS 1.0 are published, and people may still boot the 1.0 ISOs.

## Options considered

1. **Read the injection only with a kernel command-line word (for example `rec.test=1`).** Rejected. The harness cannot add to a UKI's embedded command line without driving the boot menu editor. An attacker at the boot menu can type the same word, so the gate adds little.
2. **Keep one initramfs, but read the injection only when the boot medium itself carries a marker file.** Safe: changing the boot medium already gives full control without Secure Boot. Rejected as the default because the release initramfs would still contain dormant reader code, and a simple "no hook strings" check could no longer tell dormant from live. Kept as **D1** option (b).
3. **Give each test product its own overlay with the hooks, and build a separate test copy of the release overlay.** Rejected. The release overlay part holds the desktop package caches. Building it twice doubles the most expensive part.
4. **Keep sshd on release media with no keys.** Harmless by itself, since sshd refuses empty passwords by default. Rejected as the default anyway: it is a listener nobody asked for. See **D2**.
5. **Recommended: hooks live only in a test initramfs; test ISOs reuse the release parts.** See below.

## Design

### 1. Two kinds of live initramfs

`recinit::TinyConfig` gets one new field:

```rust
/// The test hooks: None for a release medium. Some(tree) for a test medium; the
/// init copies `tree` into the live root and imports the BOOT_INJECT payload.
pub test_hooks: Option<PathBuf>,
```

- The template's injection block (`init_tiny.template:149-191`) moves into a separate fragment, `templates/test_hooks.fragment`. It is rendered into `/init` only when `test_hooks` is `Some`. Without it, the release `/init` has no injection code, no `/boot-injection-media` directory (`live.rs:153`) and no `BOOT_INJECT` string.
- The fragment does three things, in this order, before `/dev` moves:
  1. Copy the test tree into the live root: `busybox cp -a /test-hooks/. "{{NEWROOT}}/"`. recinit packs the tree into the archive at `/test-hooks`.
  2. Import `boot-injection.env` from a medium labelled `BOOT_INJECT`, as today (`init_tiny.template:165-171`).
  3. Write the SSH keys into `/root/.ssh/authorized_keys`, as today (`:174-188`).
- Removed for good: the fw_cfg branch and `BOOT_INJECTION_FW_CFG`, `CMDLINE_BOOT_INJECTION_REQUIRED` and its template lines, and the `BOOT_INJECTION_REQUIRED` variable. Nothing uses them.
- The fragment runs `cp`, which the release `/init` does not. `LIVE_INIT_APPLETS` (`tiny.rs:40-43`) is the list recinit checks busybox against. When `test_hooks` is `Some`, recinit adds `cp` to the list it checks, so a busybox without `cp` fails the build instead of building a test initramfs that cannot boot.
- On failure the fragment behaves as today: a medium that is present but unreadable drops to the emergency shell with a message naming the device. A test medium with no injection medium boots without keys. The serial profile still works then, so the harness can still diagnose (`guest.rs:252-284`).

### 2. The test tree

A new os-recipe, `distro/builder/os-recipes/test-hooks.rhai`, writes a small tree. It reuses `installed-system.rhai` for the init-specific parts:

- `etc/profile.d/99-serial-test.sh`: recqemu's guest profile, moved out of `live-overlay.rhai:42-45`.
- sshd enabled: `system::enable(out, init, "sshd")`. This is the `multi-user.target.wants` link on systemd, or the runlevel link on OpenRC (`installed-system.rhai:70-77`).

`live-overlay.rhai` loses the serial profile, the `serial_profile` input and the sshd enablement (`:51-52`). `live_service_units()` (`schema.rs:316-318`) is removed. `LiveSession.services` (`overlay.rs:26-28,53`) goes too, because it would be empty.

**sshd's runtime directory moves into the installed system, not into the test tree.** Today `live-overlay.rhai:51` is the only caller of `system::sshd_runtime_dir` (`installed-system.rhai:194-199`, the `/run/sshd` tmpfiles entry on systemd). The installed rootfs never writes it, although it ships sshd for the user to enable (`installed-system.rhai:94`). `system::apply` (`installed-system.rhai:418`) now calls `sshd_runtime_dir(root, init)` next to the privilege-separation directories (`:428-429`). So sshd can start on the release live session, on `test-release` and on any installed system where the user enables it. The rootfs is shared by `release` and `test-release`, so the two still match.

The builder renders the tree once per variant. It is cached like any recipe output and costs seconds. It is passed as `test_hooks` only for products whose build has `live_session` set, other than `release`: `test-live-ssh`, `test-install-base` and `test-release`. `test-base-rootfs` (`product.rs:28-31`, `live_session: false`) gets no tree and the release `/init`. Today it has no sshd and no serial profile, and no scenario boots it: `build-preflight` only reads its ISO (`testing/install-tests/src/scenarios/mod.rs:366-370`). So it loses nothing.

### 3. A `test-release` product built from the release parts

- New `ProductId::TestRelease`, named `test-release`, title "Test Release" (`distro/contract/src/registry.rs:10-49`). Its ISO is `<os_id>-x86_64-test-release.iso` (`schema.rs:88-96` already names test products this way).
- `product::build(TestRelease)` is the same as `Release` (`distro/builder/src/product.rs:37-40`).
- New function `ProductId::parts_product()`: returns `Release` for `TestRelease`, and the product itself otherwise. `parts::overlay` keys on it, so `test-release` links the same system and overlay parts as `release`. No package is built or fetched twice.
- The combiner (`release.rs:116-291`) builds the initramfs with `test_hooks` (see 1). Only for `release` does it run the size gate (`:263-273`) and write the update release (`:278-282`). Both are already keyed on `ProductId::Release`.
- `cargo xtask build release <distro>` builds `release`, then `test-release` from the same parts. Building `test-release` alone also works. The extra cost is one initramfs and one reciso run, a few minutes and about 1.7 GiB of disk.
- `test-release` takes over every scenario input that is `Release` today: `desktop-boot`, plus `install` and `build-preflight` with `--flavour desktop` (`registry.rs:209-228`).
- Why a product and not a second ISO in the release run. `cargo xtask release publish` takes the one `.iso` in the run directory and fails on two (`xtask/src/tasks/release.rs:409-412`). A test ISO beside the release ISO would break publish, or need a filter that one wrong glob turns into publishing the test ISO. A separate product keeps the test ISO in its own run directory, out of publish's reach, and gives it its own name, cache key and CLI target. The extra code is one enum row, one `product::build` row and `parts_product()`.
- Preflight compares the two ISOs. The test ISO's `rootfs.erofs` and live-overlay EROFS must have the same SHA-256 as the release ISO's, and the release set must be the same. So the tested ISO differs from the shipped one only in the live initramfs and the UKIs that embed it.

### 4. A gate on release media

After writing a `release` ISO, the combiner runs `check_release_media(dir)`. `cargo xtask release publish` runs it again before uploading. It fails on any of these:

- `initramfs-live` contains `/test-hooks` or the string `BOOT_INJECT`.
- The overlay tree has `etc/profile.d/99-serial-test.sh`, or an sshd enable link (`etc/systemd/system/*.wants/sshd.service` or `etc/runlevels/*/sshd`).
- A live UKI's command line contains `video=`. recuki reads the `.cmdline` section.

Failure text names the file and the hook, and says: "Release media must not carry test hooks. Rebuild with `cargo xtask build release <distro>`. To publish anyway, pass `--allow-test-hooks`; the release notes must then say so." `--allow-test-hooks` is the override. It prints a warning and is recorded in `release.json` as `"test_hooks": true`. This is safe for installed 1.0 systems: recupdate's `Manifest` has no `deny_unknown_fields` (`tools/recupdate/src/release.rs:43-57`), so 1.0 recupdate ignores the field. It stays in the signed manifest so that anyone can see the override was used.

### 5. What the release live session looks like

- No sshd running. The `live-help` text and the issue hint (`install_ux.rs:31`) get one line: "SSH is off. To install over the network: put your public key in `/root/.ssh/authorized_keys`, then run `systemctl start sshd` (LevitateOS) or `rc-service sshd start` (AcornOS)." A password does not work for root: OpenSSH's default `PermitRootLogin` is `prohibit-password`, and no sshd config in the tree changes it (the only drop-in, `reclogin.rhai:143`, is for the guest account). Both images already include sshd. Its `/run/sshd` entry is now in the rootfs (see 2), so the start command works.
- ttyS0 keeps `console=ttyS0` and root autologin, for headless and server installs. Without the test profile it is a normal shell with echo and a prompt.
- **The install screen on serial.** The launcher (`distro/builder/guest/install-ux/install-ux.sh:21-29`) runs the screen on a serial console only when `/run/boot-injection/payload.env` says `INSTALL_UX_SERIAL=1`. That reader stays in the overlay, because the overlay is shared by `release` and `test-release`. On release media it is inert: only the test fragment creates `/run/boot-injection`, and the release `/init` has no fragment. The gate does not look for it, since the path alone opens nothing. A headless user on 1.0 media also never got the screen on serial (no payload), so nothing is lost. To give them a way in, the launcher gains one argument: `install-ux --here` skips the serial check and runs the screen on the current console. The serial line of `live-help` names it. See **D7**.

### 6. Video mode (LEV-19)

- Remove `video=1920x1080` from `shared_tokens()` for every product (`release.rs:60-68`). The kernel then uses each connector's preferred mode.
- The VMs keep 1920x1080 through libvirt instead: `<model type='virtio'><resolution x='1920' y='1080'/></model>` (`tools/recqemu/src/libvirt.rs:155,180`). The harness's screenshots and the 240x67 console do not change.
- Add `CONFIG_FONTS=y`, `CONFIG_FONT_8x16=y` and `CONFIG_FONT_TER16x32=y` to `distro/variants/_shared/kconfig`. fbcon picks the 16x32 font when 8x16 would give a very large grid, so a 4K panel gets about 240x67 cells, as at 1080p. This needs a kernel rebuild and a republish of the kernel prebuilts. See **D4**.
- `xtask/src/tasks/tui/check.rs:24-26` gets the sizes real hardware and VMs give: (80,24) serial, (128,48) 1024x768, (160,45) 2560x1440 (fbcon picks 16x32 there), (160,50) 1280x800 (QEMU virtio-gpu's own default), (160,64) 1280x1024, (170,48) 1366x768, (240,67) 1080p or 4K with 16x32. The smallest grid that is not serial is 128 columns by 45 rows. The install screen must render at each size without "Terminal too small". Fix any page that fails before the token goes.
- A user who wants a fixed mode presses `e` in the boot menu and adds `video=…` (systemd-boot's editor is on; `reciso/src/lib.rs:292` does not turn it off).

## Changes by component

| Component | Change |
|---|---|
| `tools/recinit/src/tiny.rs` | `TinyConfig.test_hooks: Option<PathBuf>`. Pack the tree at `/test-hooks`. Render the fragment only when it is set. Add `boot-injection-media` to the directories and `cp` to the checked applets only then. After rendering a release `/init`, check that it has no `BOOT_INJECT` string and that `sh -n` passes; fail the build if not. |
| `tools/recinit/src/live.rs` | Remove `BOOT_INJECTION_FW_CFG` and `CMDLINE_BOOT_INJECTION_REQUIRED`, and their template variables (`:163,186,210,233`). Move `boot-injection-media` out of `INIT_DIRS` (`:153`) into the test-hooks list. Rename the section heading "the test channel into a test live boot". |
| `tools/recinit/templates/init_tiny.template` | Lines 149-191 move to `templates/test_hooks.fragment`, without the fw_cfg branch and the required-word check. Remove lines 66 and 71. Update the boot-flow comment (`:18-19`). |
| `distro/builder/os-recipes/live-overlay.rhai` | Remove the `serial_profile` input, lines 42-45 and lines 51-52. |
| `distro/builder/os-recipes/test-hooks.rhai` (new) | Serial profile and sshd enable link, per init. |
| `distro/builder/os-recipes/installed-system.rhai` | `apply` calls `sshd_runtime_dir`. |
| `distro/builder/guest/install-ux/install-ux.sh` | `--here` runs the screen on the current console, serial included (D7). |
| `distro/builder/src/pipeline/overlay.rs` | Drop `services` and the serial-profile input (`:26-28,53,99-104`). New `create_test_hooks(variant) -> PathBuf`. |
| `distro/contract/src/schema.rs` | Remove `live_service_units()` (`:316-318`). |
| `distro/contract/src/registry.rs` | `ProductId::TestRelease` and `parts_product()`. Scenario inputs that use `Release` today switch to `TestRelease`. |
| `distro/builder/src/product.rs` | `TestRelease` row. |
| `distro/builder/src/parts.rs` | Overlay part keyed on `product.parts_product()`. |
| `distro/builder/src/release.rs` | Pass `test_hooks` for products with `live_session` other than `release`. Remove `video=` from `shared_tokens` (array of 4). `check_release_media` after the `release` ISO. |
| `xtask` build and release commands | `build release` also builds `test-release`. `release publish` runs `check_release_media`, with `--allow-test-hooks`. |
| `testing/install-tests` | Preflight compares the hashes of the two ISOs. New `release-media` scenario (see Verification). The boot-injection module doc no longer mentions fw_cfg (`boot_injection.rs:1-5`). |
| `tools/recqemu/src/libvirt.rs` | `<resolution x='1920' y='1080'/>` on the virtio video model. |
| `distro/variants/_shared/kconfig` | Terminus 16x32 font (D4). |
| `xtask/src/tasks/tui/check.rs` | Seven console sizes. |
| live-help text and issue hint | "SSH is off" line with the key step and the start command. `install-ux --here` on the serial line. |
| Docs | `docs/release-engineering.md`: the product list. Release notes and download page: the notice in "Installed 1.0 systems". |

## Installed 1.0 systems

- **Installed systems are not affected.** The hook exists only in the live initramfs and the live overlay. The installer copies the rootfs payload, not the live root (`init_tiny.template:138-147` hands out only the rootfs and overlay handles, and the injected keys live in the tmpfs upper layer). The installed initramfs has no hook: no `BOOT_INJECT` string in `initramfs-installed.img` of either 1.0 run. `test-installed-boot.sh:36-41` checks that no live profile, live helper or autologin reaches an installed system. No update is needed for the hook. recab is not touched by this design, so how recab reaches an A/B system does not matter here.
- **One rootfs change does reach installed systems: the `/run/sshd` tmpfiles entry** (design 2). It is part of the base system, so it arrives with the next base archive, like any rootfs file. On a mutable install, recupdate installs that archive. On an A/B install, recupdate refuses and points to `recab update` (`tools/recupdate/src/boot.rs:50-70`). recab itself ships outside the base archive, so this relies on the recab already on the 1.0 system being able to install a new base; that is the update topics' job, not this one. This design does not claim it works today. Until then an installed 1.0 system has what it has today. If `systemctl start sshd` fails there for lack of `/run/sshd`, the user can write the same line, `d /run/sshd 0755 root root -`, to `/etc/tmpfiles.d/sshd-local.conf` and run `systemd-tmpfiles --create`. On an A/B install where `/etc` cannot be written, the user instead runs `mkdir -p /run/sshd` before each start. The release notes say so if the scenario below shows the entry is needed. AcornOS is not affected: OpenRC's sshd service makes the directory itself (`installed-system.rhai:193`).
- **The 1.0 ISOs are affected.** Both published 1.0 ISOs carry the hook (see Problem). People boot them to install and, for mutable installs, to recover (OS-12). The fix reaches them as new media:
  - Now, before any rebuild: a notice on the download page and in the 1.0 release notes. It says: "The 1.0 live media start an SSH server and accept root keys from any attached device labelled `BOOT_INJECT`. Before you connect the live session to a network, remove media you do not know. Or run `systemctl stop sshd` (LevitateOS) or `rc-service sshd stop` (AcornOS) and check that `/root/.ssh/authorized_keys` does not exist. Installed systems are not affected."
  - Then: the next published media (LevitateOS 1.1 and AcornOS serial 2, audit order step 10) ship without hooks. The download page links only to them. The 1.0 ISO assets stay on the 1.0 GitHub release so their hashes can still be checked, marked "superseded: test hook, see notice". See **D3**.

## Verification

All of this runs locally. The repository has no unit tests, and CI stays at quick checks; nothing here adds to CI.

- **Runtime self-checks, on every build:**
  - recinit checks each release `/init` it renders: no `BOOT_INJECT` string, `sh -n` passes (see the table). A test `/init` must contain the fragment.
  - The combiner runs `check_release_media` on every `release` ISO it writes, which also covers `video=` in the UKI command line.
- **Fail-before check:** before the change lands, run `check_release_media` (the new code) against the published 1.0 run directories (`.artifacts/out/levitate/releases/release/A1dxUUdTNMkuVDDA/`, `.artifacts/out/acorn/releases/release/A1e8E8G9C6alXhDL/`). It must fail and name the `BOOT_INJECT` reader, the serial profile, the sshd link and `video=`. Then the first new `release` build must pass it.
- **Build:**
  - `cargo xtask build release levitate` and `… acorn` produce both ISOs. `check_release_media` passes on `release`.
  - The `test-release` rootfs and overlay hashes equal those of `release`.
- **New scenario `release-media`** (per distro, boots the real `release` ISO, in `test all`):
  - Attach a `BOOT_INJECT` medium with a fresh key and an SSH forward, as the harness does today. Wait for the issue hint on ttyS0 (`LIVE_LOGIN_HINT`), not for the ready marker.
  - Assert that SSH with the injected key fails (connection refused) for 60 s after the network is up.
  - On the serial root shell, run commands through recqemu's exec. Its markers work with echo on (UNTANGLE F24). Check: `/root/.ssh/authorized_keys` does not exist; `/run/boot-injection` does not exist; sshd is not active; `/etc/profile.d/99-serial-test.sh` does not exist; `/proc/cmdline` has no `video=`.
  - Then follow the `live-help` text exactly: write the harness key to `/root/.ssh/authorized_keys`, run the start command it names, and log in over SSH with that key. This proves the user's way forward works, `/run/sshd` included.
  - The scenario needs a serial-ready wait without the marker (issue-hint pattern) and an exec that tolerates echo. Both are small additions to recqemu.
- **`test-installed-boot` gains one step:** start sshd on the installed system and check that it is active, then stop it. It proves the `/run/sshd` entry on installed systems. Run it once against a 1.0 install first: if it fails there, the release notes get the manual line from "Installed 1.0 systems".
- **Existing scenarios that must still pass**, which proves the test hooks moved correctly:
  - `test-live-ssh`, `test-install-base`, `install` (both modes), `test-installed-boot`.
  - `desktop-boot` and `install --flavour desktop`, now on `test-release`.
- **TUI:** `cargo xtask check tui` at the seven sizes.
- **Hardware (owner, once):** boot the release ISO on one laptop panel that is not 1080p and on one 4K screen. The install screen must be readable in the native mode.

## Owner decisions

- **D1: How the hooks leave release media.** (a) A separate test initramfs; the release `/init` has no injection code. (b) One initramfs, with injection gated on a marker file on the boot medium. **Recommended: (a).** A plain string check proves the release medium clean. The tested ISO still matches the shipped one in every payload except the initramfs.
- **D2: sshd on release media.** (a) Not enabled; live-help says to add a key and start it. (b) Enabled with no keys. **Recommended: (a).**
- **D3: The published 1.0 ISOs.** (a) Notice now, new media with the next release, 1.0 ISOs kept on the GitHub release but marked superseded. (b) Respin 1.0 ISOs now from the 1.0 parts. (c) Delete the 1.0 ISO assets. **Recommended: (a).** The exposure needs a planted device plus network. The next media are already planned (audit step 10). A respin means rebuilding from parts that may no longer match the tree.
- **D4: Console font for LEV-19.** (a) Add Terminus 16x32 to the kernel config at the next kernel bump, and drop `video=` in the same release. (b) Drop `video=` now and live with small text on 4K until then. **Recommended: (a).** Both changes ship in one release, so no medium has tiny text.
- **D5: Serial console on release media.** Keep `console=ttyS0` with root autologin for headless installs. **Recommended: keep.** It gives no more than the keyboard does.
- **D6: Name of the publish override.** `--allow-test-hooks`, recorded in `release.json`. **Recommended: yes.**
- **D7: Install screen on a serial console of release media.** (a) `install-ux --here` starts it on request, named in `live-help`. (b) No way in; headless users install from the shell, as with 1.0. **Recommended: (a).** It is a few lines in the launcher and needs no boot word.

## Dependencies and size

- **Needs:** nothing before it. It fits audit order step 4 ("small security fixes"), but it is more than a delete because the desktop scenarios boot the release ISO.
- **Works with:**
  - `02-release-key-and-channel-trust` and the release-pipeline hardening (OS-27, OS-28, OS-29): `check_release_media` runs in the same publish preflight.
  - The topic for OS-20 (checking the medium against `release-set.json`): the same preflight reads the ISO.
  - The topic for OS-35 (pinned UKI stub): it touches the same UKI build.
  - The kernel-bump work in `03-security-update-process`: D4's font rides on the next kernel build.
- **Unblocks:** LEV-17's nightly product build and boot, which can then boot the exact shipped ISO through `release-media`.
- **Size: M.** About a day for recinit, the builder, the contract and the product. Half a day for the scenario and the recqemu serial additions. The kernel font is separate and waits for a kernel republish. One full local build and scenario round per distro is needed to prove it.

## Review response

- Major: "passwd, then start sshd" fails (root password logins refused; `/run/sshd` entry moved into the test tree). **Accepted.** The live-help line now says to add a public key, then start sshd (design 5; `PermitRootLogin` is unchanged in the tree, only `reclogin.rhai:143` adds an sshd drop-in, for the guest). `sshd_runtime_dir` moves into `installed-system.rhai` `apply`, so release media, test media and installed systems all get `/run/sshd` (design 2). `release-media` now follows the live-help path end to end, and `test-installed-boot` starts sshd on an installed system. How the entry reaches installed 1.0 systems is in "Installed 1.0 systems".
- Minor: `test-base-rootfs` would gain sshd and the serial profile. **Accepted.** The tree goes only to products with `live_session` other than `release`; `test-base-rootfs` gets the release `/init` (`product.rs:28-31`; `build-preflight` never boots it, `scenarios/mod.rs:366-370`).
- Minor: `cp` is not a checked applet. **Accepted.** recinit adds `cp` to the checked applets when `test_hooks` is set (design 1).
- Minor: the `SERIAL_KEY` reader stays in the release overlay; headless users have no install screen on serial. **Accepted in part.** The reader stays, because the overlay is shared with `test-release`; the design now says it is inert on release media and why. A headless user gains `install-ux --here` (design 5, **D7**). 1.0 media never offered the screen on serial either.
- Minor: the TUI size list misses 2560x1440, 1280x800 and 1280x1024. **Accepted.** Added (160,45), (160,50) and (160,64) (design 6).
- Minor: a second ISO in the release run would avoid a new `ProductId`. **Declined.** `release publish` requires exactly one `.iso` in the run directory (`xtask/src/tasks/release.rs:409-412`). A test ISO there breaks publish or needs a filter that can pick the wrong ISO. A separate product keeps the test ISO out of publish's reach for the cost of one enum row (design 3).
- Minor: is `"test_hooks": true` in `release.json` safe for 1.0 recupdate? **Accepted.** Added: 1.0 recupdate ignores unknown fields (`tools/recupdate/src/release.rs:43-57`, no `deny_unknown_fields`) (design 4).
- Uncovered findings: none.
- Repository rule, not a review point: the old Verification listed unit tests in CI. **Changed** to runtime self-checks in recinit and the combiner, plus a fail-before check of `check_release_media` against the 1.0 run directories.
