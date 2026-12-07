# Production readiness audit

Date: 2026-12-07. Scope: LevitateOS, AcornOS, Recipe, recab and recdirstat, at the superproject's current state.

## 1. Answer

None of the five products is ready for production. All five are careful previews. The code is often good: inputs are pinned by hash, releases are signed, recpart binds its erase to a reviewed plan, recab plans and verifies its copies, Recipe checks downloads before it uses them, and the recdirstat scanner is read-only. But a stranger cannot install either OS and safely live on it today:

- On the default A/B install, `/etc` is read-only, so Wi-Fi networks, passwords, the time zone and printers cannot be saved.
- No security update has shipped since 1.0 (2026-11-18), and nothing schedules one.
- The one release signing key is an unencrypted file on the development machine, with no backup.
- The GPL source has not been mirrored, which the project's own rule requires before stable.
- AcornOS ships generic licence templates instead of the notices the licences require.

Recipe, recab and recdirstat have no blockers of their own. They are still "Not ready": Recipe trusts unsigned catalogs and packages to run code as root, and recab and recdirstat were never run on real hardware, and their GUI repository has no licence.

| Product | Verdict | Blockers | High | Medium | Low |
|---|---|---|---|---|---|
| LevitateOS | Not ready | 1 | 6 | 10 | 4 |
| AcornOS | Not ready | 3 | 8 | 5 | 4 |
| Recipe (engine, catalog, GUI) | Not ready | 0 | 11 | 16 | 16 |
| recab (CLI and GUI) | Not ready | 1 | 3 | 6 | 9 |
| recdirstat | Not ready | 0 | 3 | 4 | 10 |
| Shared OS platform (both distros) | Not ready | 2 | 12 | 17 | 12 |
| Cross-cutting | — | 0 | 1 | 7 | 2 |
| **Total** | | **7** | **44** | **65** | **57** |

The shared OS platform (install, boot, update and release machinery) is used by both distros, so its findings count against both of them.

Some findings appear in more than one area. The same root cause was found independently, for example the read-only `/etc` (LEV-01, ACO-03, RAB-01, OS-23) or the guest polkit ordering (LEV-02, ACO-08). Each listing is counted where it was found. The 7 blocker findings cover 5 distinct problems.

## 2. Blockers

### B1. Default A/B install cannot keep everyday settings (LEV-01, ACO-03, RAB-01)

- **What is wrong:** The booted root is mounted read-only, and that includes `/etc`. Nothing redirects machine state to the writable `/var`. The only runtime redirections are `etc/mtab`, `etc/resolv.conf`, a NetworkManager `rc-manager` drop-in, systemd first-boot skip drop-ins and the OpenRC hwclock adjfile.
- **Evidence:** `tools/recinit/templates/init_installed.template:140-185` (blockdev `--setro`, mount `ro`, binds only `/var`, `/home`, `/root`); `tools/recab/src/runtime.rs:12-27` and `:56-122`; `tools/recab/README.md:6`. A repo-wide grep for `system-connections` finds no redirect. `docs/content/src/content/01-getting-started/07-post-installation.ts:33` tells users to edit `/etc` in `/run/recab/other` and reboot. A/B is the default (`docs/website/src/releases/levitateos-1.0.ts:20`, docs/content `04-variants.ts`). The gap is still open in `docs/release-readiness.md:246-248` and `docs/daily-driver-audit.md:131-142`. On LevitateOS, `recipes/look.rhai:201-208` still grants `set-timezone` and `settings.modify.system`, so the desktop offers actions that then fail with EROFS. (The RAB-01 citation `runtime.rs:473-488` was wrong; the file has 207 lines.)
- **Impact:** On a fresh default install, a user cannot save a Wi-Fi network, change a password (`passwd`, System Settings, busybox `passwd` on AcornOS), add a user or printer, set the time zone or hostname, change firewall rules, or toggle guest or autologin. The only way is `recab edit` plus a reboot, and a later `recab copy` or `recab update` wipes those edits (LEV-08).
- **Fix:** Decide the per-machine state split (daily-driver-audit blocker 4). Move or bind NetworkManager `system-connections`, `passwd`/`shadow`/`group`, cups, firewalld, `localtime`, hostname and `reclogin.conf` onto the state partition. Have recinit (or OpenRC/systemd) set this up, and have copy and update leave it alone. Add a scenario that saves Wi-Fi and changes a password on a running A/B install. Until then, make mutable the default or state the limit plainly in the release notes.

### B2. AcornOS: no security update in three weeks, and no Acorn update has ever been tested (ACO-01)

- **What is wrong:** No Acorn release has followed 1.0 (serial 1, 2026-11-18). The locks already carry superseded packages. The Acorn update path has never run end to end.
- **Evidence:** `distro/variants/acorn/distro.toml:16` `release_serial = 1`; `docs/website/src/data/releases.json` lists acornos serial 1 only; `distro/contract/src/registry.rs:135-146` has 10 scenarios and none is an update; `docs/release-readiness.md:22` "AcornOS has no update scenario yet". Every acorn release log in `.artifacts` records serial 1. Against today's Alpine v3.24 index, 15 of 208 base packages and 18 of 756 desktop packages are superseded, among them libcrypto3/libssl3 3.5.9-r0, busybox 1.37.0-r31, libexpat, gnutls, libxml2, ffmpeg and mbedtls3. HEAD requests for the locked libcrypto3-3.5.9-r0 and busybox-1.37.0-r31 return 404. The kernel is pinned at 6.18.63 (`distro/builder/os-recipes/kernel/metadata.rhai:20`); kernel.org longterm is 6.18.67. The verifier did not re-check the exact upstream versions.
- **Impact:** Every installed AcornOS keeps running a superseded OpenSSL, busybox, expat, gnutls, libxml2 and kernel. Fixes can only arrive through a new signed release, and the apply path (`recipe --system apply-release` on an apk/OpenRC root) has never run.
- **Fix:** Add a 1.0-to-1.1 update scenario through a local signed channel, for both variants and both install modes, and run it for Acorn. Re-lock, build and publish acornos serial 2. Set a release cadence driven by advisories and kernel stable releases.
- **Related:** The LevitateOS side of this (LEV-03) was rated high, not blocker, because a LevitateOS 1.0-to-1.1 update did pass locally.

### B3. AcornOS ships generic licence templates with no copyright notices and no firmware licences (ACO-02, verified partly)

- **What is wrong (corrected):** `MISSING.txt` in the 1.0 rootfs has 43 lines: 3 header lines and 40 identifiers (not 43). They include BSD-4-Clause, AGPL-3.0-or-later, SSH-OpenSSH, X11, Libpng, IJG, ICU and FDK-AAC, plus `custom` for the linux-firmware-* packages. `usr/share/licenses` holds only the generic SPDX folders. No per-package LICENSE, LICENCE or WHENCE file exists anywhere else in the rootfs. `source_offer.rs:149-160` installs only the generic `LICENSES/<id>.txt` texts (21 files).
- **Evidence:** `distro/builder/src/source_offer.rs:149-160`; `.artifacts/out/acorn/releases/release/A1e8E8G9C6alXhDL/rootfs-source/usr/share/licenses/MISSING.txt`. Alpine keeps package licence files in `-doc` subpackages, which are not locked.
- **Impact:** MIT, BSD, ISC, X11 and most firmware licences require the specific copyright notice and licence text. A generic template does not satisfy them, and the firmware ships with no licence at all. This is binary distribution without the notices the licences require.
- **Fix:** Take licence files for every package, including linux-firmware LICENCE.*/WHENCE, from the `-doc` subpackages or from aports/upstream, and install them per package. Fail the build while `MISSING.txt` is non-empty. Have the result reviewed by someone who knows licensing (`release-readiness.md:208`).

### B4. The one release signing key is an unencrypted file on the dev machine with no backup (OS-01; also LEV-04, high)

- **What is wrong:** All releases of both OSes are signed with one Ed25519 seed stored as plain base64, mode 0600, in `~/.config/levitate/release.key`, owned by the user that runs development and agent sessions. The offline backup has not been done. Installed systems trust only the keys baked into the image, and there is no revocation path.
- **Evidence:** `xtask/src/tasks/release.rs:95-111` (signing_key) and `:114-138` (keygen writes it unencrypted); the file exists (45 bytes, mode 600, dated 2026-11-15); `docs/release-readiness.md:16`, `:29`, `:171`, `:317` say the backup has not been done; `distro/keys/release` holds only `2026-11.pub`; `tools/recupdate/src/release.rs:153-187` trusts every `*.pub` in `/usr/share/levitate/release-keys`; `SECURITY.md:24-26` only covers replacement. A physical offline backup cannot be checked from the repository; the docs record it as not done.
- **Impact:** If the disk is lost, no installed system can ever receive a signed update again, and every user must reinstall. If the file leaks, and agents run shell commands on that machine, an attacker can sign a root-applied update that every installed system accepts, with no way to revoke the key.
- **Fix:** Back up the seed offline now. Keep it encrypted at rest (passphrase, age or a hardware token). Ship a second, offline backup key in `distro/keys/release` with the next release. Add a revocation field to the signed manifest and write a key-compromise runbook (see OS-10).

### B5. Released to stable without the mirrored GPL source the project's own rule requires (OS-02; also LEV-15 and ACO-06)

- **What is wrong:** `docs/release-engineering.md:320` says the listed source is mirrored next to each release before the release is promoted to stable. Both 1.0 releases are on the stable channels with no source archives. Source hashes are written as `unknown`.
- **Evidence:** `gh release view levitateos-1 -R LevitateOS/releases` lists only the ISO, base, boot, parts, recipes, `release.json(.sig)` and `SOURCES.txt`. The published LevitateOS `SOURCES.txt` has 697 lines with `unknown`; the AcornOS one has 539 of 541 entries with hash `unknown`. `distro/builder/src/source_offer.rs:38-45` gives a three-year written offer and points at Koji and aports URLs the project does not control. 357 LevitateOS group pins point at kojipkgs.fedoraproject.org. The AcornOS initramfs busybox is busybox.net's prebuilt 1.35.0 musl binary (`distro/builder/os-recipes/busybox-static.rhai:5-9`), for which no build config is held.
- **Impact:** For GPLv3/LGPLv3 software distributed over the network, a written offer alone (§6(b)) is meant for physical products. Under §6(d), links to third-party servers do not secure access to the corresponding source, and old Alpine apks are already returning 404 (ACO-05). For the busybox.net binary, the project cannot supply complete corresponding source at all. This is legal risk for the distributor.
- **Fix:** For each release, archive the exact SRPMs, aports trees and distfiles, and the kernel and XLibre sources with their configs, as release assets or in a source repository, and record their SHA-256 in `SOURCES.txt`. Build the initramfs busybox from source with a committed config. Have the offer reviewed before calling anything production.

## 3. Products

Severity order in every table: blocker, high, medium, low. "Verified" is the adversarial verifier's result: **confirmed**, or **partly** when part of the claim held. For partly items, the text shown is the verifier's corrected version. No finding in this audit was left unverified.

### 3.1 LevitateOS (Fedora/glibc)

**Verdict: Not ready.** LevitateOS is a well-engineered preview. Its inputs are pinned and signature-checked, the update chain is signed, and the A/B boot fallback is designed with care. But a stranger cannot live on it:

- The default A/B install cannot save Wi-Fi, passwords, printers or the time zone (B1).
- No security update has shipped since the 2026-11-18 lock, and nothing schedules one. Firefox's own updater is off, and the kernel follows a non-LTS line.
- No CPU microcode is loaded, there is no disk encryption, and Secure Boot must be turned off.
- The signing key is a single unprotected file (B4).

This audit also found two security defects that were not known before. The passwordless guest session, which is on by default, can change system network connections and the system clock, because the polkit rules sort in the wrong order. And the release live ISO carries a test hook that installs root SSH keys from any device labelled `BOOT_INJECT`.

| ID | Severity | Finding | Fix (short) | Verified |
|---|---|---|---|---|
| LEV-01 | blocker | `/etc` read-only on default A/B install; nothing redirects machine state (see B1) | Per-machine state on `/var` | confirmed |
| LEV-02 | high | Guest can change system network connections, time zone and clock: desktop polkit rules sort before the guest deny rule | Rename guest rule to sort first, or exclude guest in desktop rules | confirmed |
| LEV-03 | high | No security update since 1.0; packages, Firefox and kernel frozen at 2026-11-18 with no relock cadence | Scheduled relock, advisory watch, fast path for Firefox and kernel; publish 1.1 | confirmed |
| LEV-04 | high | Single release key is an unencrypted, un-backed-up file with no revocation path (see B4) | Offline key, backup key, revocation | confirmed |
| LEV-05 | high | No CPU microcode shipped or loaded early | intel/amd ucode plus early cpio | confirmed |
| LEV-06 | high | No disk encryption option | LUKS2 in recpart and recinit | confirmed |
| LEV-07 | high | UEFI only, Secure Boot must be off (unsigned systemd-boot/UKI, no shim) | Signed shim, signed UKI/systemd-boot, lockdown | partly |
| LEV-08 | medium | `recab update` silently overwrites un-booted changes in the other root, which is the documented way to change `/etc` (`tools/recab/src/update.rs:368-369`, `ab.rs:136-243`) | Detect pending edits and refuse or ask | confirmed |
| LEV-09 | medium | Update channel has no expiry or freshness check, so a replayed old channel hides updates forever (`tools/recupdate/src/release.rs:192-212`) | Signed valid-until, warn on stale channel | confirmed |
| LEV-10 | medium | Passwordless guest login on by default (`tools/reclogin/src/config.rs:34`, `dist/reclogin.conf:22-23`); not in the release notes | Default off, or ask at install | confirmed |
| LEV-11 | medium | SELinux is compiled in but ships no policy, so daemons run unconfined; module signatures not enforced; lockdown forced off | Ship and enforce a MAC policy; `MODULE_SIG_FORCE` | partly |
| LEV-12 | medium | No swap and no zram by default (`tools/recpart/src/plan.rs:52`) | zram-generator default | confirmed |
| LEV-13 | medium | Only 13 locales can be chosen; Polish, Japanese, Chinese, Korean, Turkish and Danish users cannot set their locale (`distro.toml:145-169`, `recsetup/target.rs:259`) | glibc-all-langpacks, or install the chosen langpack | confirmed |
| LEV-14 | medium | A/B roots fixed at 20 GiB, about 45 GiB minimum, no size choice (`tools/recpart/src/policy.rs:110-115`; issue 1 open) | Measured default plus size field | confirmed |
| LEV-15 | medium | GPL obligation rests on a written offer; SRPMs not mirrored, hashes `unknown` (see B5) | Mirror SRPMs and pinned RPMs with hashes | confirmed |
| LEV-16 | medium | Release notes omit read-only `/etc`, missing microcode, guest on by default, no swap, 13 locales (`levitateos-1.0.ts:27-35`) | Add them to the notes and download page | confirmed |
| LEV-17 | medium | CI never builds or boots an image; post-verification edits shipped unverified; actions pinned by tag (`.github/workflows/ci.yml:3-6`) | Nightly self-hosted product build and boot; SHA pins | confirmed |
| LEV-18 | low | Release live ISO ships test hooks: a `BOOT_INJECT` device installs root SSH keys while sshd runs and root has an empty password | Hooks only in test products; no sshd on release media | partly |
| LEV-19 | low | Live boot forces `video=1920x1080` on every connector (`distro/builder/src/release.rs:57-68`) | Drop on release media | confirmed |
| LEV-20 | low | Privacy page says zero telemetry but does not mention the daily update check to GitHub (`PrivacyPage.astro:25,37`) | Disclose it and how to turn it off | confirmed |
| LEV-21 | low | Website recommends LevitateOS for Steam, but the Steam recipe has never been run (`docs/website/src/lib/variants.ts:84`) | Run it or soften the claim | confirmed |

**Corrections from verification (partly items):**

- LEV-07: The Secure Boot claims are confirmed (`docs/content/src/pages.ts:39`, `distro.toml:114` systemd-boot-unsigned, `_shared/kconfig:603` `LOCK_DOWN_KERNEL_FORCE_NONE=y`). The claim "no CONFIG_MODULE_SIG" is wrong. The built config has `MODULE_SIG=y`, `MODULE_SIG_ALL=y` and `MODULE_SIG_SHA512=y`, so modules are signed. Only `MODULE_SIG_FORCE` and lockdown enforcement are missing.
- LEV-11: SELinux is compiled in (`CONFIG_SECURITY_SELINUX=y`, and the LSM list includes selinux and apparmor), but no policy package is locked (only libselinux, `levitate-rpm-lock.rhai:130`), so no MAC confinement is active. `LOCK_DOWN_KERNEL_FORCE_NONE=y` (`kconfig:603`). `MODULE_SIG_FORCE` is not set, so unsigned modules still load. `pam_selinux.so` lines are at `tools/reclogin/dist/pam/reclogin.levitateos:23,26`.
- LEV-18: The evidence holds. The original severity was inflated: the attack needs physical access to plant a labelled medium before boot, and the live session already gives anyone at the console a passwordless root shell. What the hook adds is remote root while the victim uses the live session on a network.
- LEV-21 (minor): `recipes/steam.rhai` was last changed on 2026-11-16 (9373409), not on 2026-11-18.

**Details (blocker and high):**

- **LEV-02 Guest polkit bypass.** `recipes/plasma.rhai:153` installs `usr/share/polkit-1/rules.d/50-levitateos-desktop.rules`. Its body (`recipes/look.rhai:201-208`) returns YES for `org.freedesktop.timedate1.set-timezone` and `org.freedesktop.NetworkManager.settings.modify.system` for any subject that is active and local. `plasma.rhai:156-157` adds `50-levitateos-plasma.rules`, which returns YES for `org.kde.kcontrol.kcmclock.save`. The guest allow-list, `50-reclogin-guest.rules` (`recipes/login-screen.rhai:116`; rule at `tools/reclogin/dist/guest/50-reclogin-guest.rules:65-73`), sorts after them, and in polkit the first non-undefined result wins. This contradicts `docs/reclogin-guest.md:72,77`. *Impact:* anyone at the keyboard, without a password, can add or edit system NetworkManager connections (DNS, proxy, VPN, auto-connect Wi-Fi) on a mutable install, and can set the system clock on any install. On A/B, saving connections and the time zone fails on the read-only `/etc`, but setting the clock still works. Owner decision 3 ("no new Wi-Fi" for guest) is silently not enforced. *Fix:* rename the guest rule to sort first (for example `10-reclogin-guest.rules`), or add `subject.user != "guest"` and a group check to the desktop and plasma rules. Add a test that evaluates the installed rules as the guest.
- **LEV-03 No security updates since 1.0.** `distro/builder/os-recipes/sources/levitate-rpm-lock.rhai:8` `locked_on() "2026-11-18"`. `recipes/firefox.pins:2-6` pins firefox-160.0-1.fc45, and `recipes/firefox.rhai:73` sets `DisableAppUpdate: true`. `releases.json` has serial 1 only. No workflow has a `schedule:`. `distro.toml:35` sets `kernel_line = "latest"` (7.3.4, non-LTS), which needs a manual bump every few weeks. No lock was regenerated after 2026-11-18. *Impact:* 19+ days of unpatched Fedora fixes, the browser included, with no mechanism other than a full manual release. *Fix:* automate relock and advisory watch, add a fast path for Firefox and the kernel, and publish 1.1 now.
- **LEV-04 Release key handling.** See B4. `tools/recupdate/src/release.rs:153-187` trusts every `*.pub` in the key folder, with no revocation list.
- **LEV-05 No microcode.** `distro/variants/levitate/distro.toml:175-177`: "No CPU microcode: nothing puts it in front of the initramfs yet." No ucode packages are in the locks. The only "microcode" hits are exclusion filters (`distro/builder/src/compose.rs:927-931`, `fedora-rpm-apps-build-root.rhai:20`). This is not in the release notes' limits. *Impact:* real Intel and AMD machines lack microcode mitigations (Downfall, Zenbleed, Inception and others) and errata fixes. *Fix:* add intel and amd ucode, and prepend an early microcode cpio in recinit/recuki for both the live and the installed initramfs.
- **LEV-06 No disk encryption.** recpart only detects LUKS (`tools/recpart/src/inspect.rs:6`, `types.rs:157/314/326`, `preflight.rs:344`) and never creates it. Only cryptsetup-libs is locked (`levitate-rpm-lock.rhai:33`). `levitateos-1.0.ts:30` says "No disk encryption yet." *Impact:* a lost laptop exposes all data. *Fix:* LUKS2 for state (and roots) in recpart, unlock in recinit, with a passphrase or TPM2.
- **LEV-07 Secure Boot and UEFI only.** See the correction above. *Impact:* many OEM laptops and dual-boot Windows machines (where BitLocker recovery triggers when Secure Boot is turned off) cannot install without weakening the platform, and the boot chain has no integrity. *Fix:* signed shim plus signed UKI/systemd-boot with a vendor key or MOK flow; enforce lockdown and module signing when Secure Boot is on.

**Strengths:**

- Every Fedora RPM is checked against repo checksums and Fedora 45's GPG key at lock time (`xtask/src/tasks/base.rs:1012-1043`), and group pins carry SHA-256.
- The update chain is signed end to end: Ed25519 over the exact channel bytes, schema/OS/serial checks, rollback refusal, https-only archives, and parts verified by hash.
- A/B uses a one-time boot pick with fallback. A root that does not finish starting is not made default.
- Installed defaults are sensible: root is locked, machine-id is empty, wheel uses sudo with a password, homes are 0700, passwords travel only through stdin, sshd is installed but not enabled, and firewalld runs with a restrictive zone.
- The kernel hardening baseline is reasonable (KASLR, stack protector, FORTIFY, init_on_alloc, Yama, Landlock, shadow stack), and laptop driver and firmware coverage is wide.
- Fedora branding is removed. Licence texts and the written offer are in the image, and `SOURCES.txt` is generated per release.
- The release notes are honest about the preview label, VM-only testing, Secure Boot, encryption, nouveau and codecs. SECURITY.md exists, and Firefox telemetry is off.
- The guest session design is careful (tmpfs home, sweep uid, sshd DenyUsers), apart from the rule-ordering bug.

**Not checked:**

- No build, boot or VM run. Everything was read from source.
- Whether journald keeps a persistent journal on installed systems.
- What else breaks because RPM scriptlets are never run (alternatives, caches, tmpfiles, presets) on a booted desktop.
- reclogin's PAM conversation, VT handover and guest cleanup races, in depth.
- Fedora Koji retention for the 357 kojipkgs pins, and Mozilla trademark terms for the modified Firefox policies.
- Whether the published ISO byte-matches the verified build.
- Real hardware: suspend, Wi-Fi, audio, GPU (nouveau), HiDPI, and the effect of `video=1920x1080` on real panels.
- Whether the key backup was made outside the repository after 2026-11-18.

### 3.2 AcornOS (Alpine/musl)

**Verdict: Not ready.** Install and boot work in VMs, and the supply-chain basics are good: hash pins, signed releases, and a kernel config that is checked strictly. But an installed 1.0 cannot be kept secure:

- No Acorn release has followed 1.0, and the Acorn update path has never run (B2).
- The locks already carry superseded OpenSSL, busybox, expat, gnutls, libxml2, glib and kernel versions, and some pins now return 404.
- The distro tracks Alpine v3.24. Its community repo (442 of 756 desktop packages, Firefox included) no longer gets fixes, because v3.25 is out.

On top of that: `/etc` is read-only on A/B (B1); the guest polkit ordering bug from LevitateOS applies here too; swap is never activated under OpenRC; the udev hardware database is missing; licence compliance is not met (B3, B5); and the public release notes claim a verified 1.0-to-1.1 update that never happened.

| ID | Severity | Finding | Fix (short) | Verified |
|---|---|---|---|---|
| ACO-01 | blocker | No security update in three weeks; no Acorn update ever tested (see B2) | Update scenario, re-lock, release serial 2, cadence | confirmed |
| ACO-02 | blocker | Generic licence templates, no copyright notices, no firmware licences; `MISSING.txt` lists 40 identifiers (see B3) | Per-package licence files; fail on `MISSING.txt` | partly |
| ACO-03 | blocker | `/etc` read-only on default A/B install (see B1) | Per-machine state on `/var` | confirmed |
| ACO-04 | high | Tracks Alpine v3.24; its community repo (desktop and Firefox) no longer gets fixes now that v3.25 is out | Rebase on v3.25; follow each Alpine stable | partly |
| ACO-05 | high | Pinned Alpine URLs already return 404: 1.0 cannot be rebuilt, some groups cannot be reinstalled | Mirror every locked apk; daily HEAD check in CI | confirmed |
| ACO-06 | high | GPL written offer not backed by held source: 539 of 541 hashes `unknown`; busybox.net binary has no source config | Archive distfiles per release; build busybox from source | confirmed |
| ACO-07 | high | Public 1.0 release notes claim a verified 1.0-to-1.1 Acorn update; none was ever run | Remove the claim; qualify HomePage text | confirmed |
| ACO-08 | high | Guest can change system NetworkManager settings: `50-acornos-desktop.rules` sorts before the guest deny list | Same fix as LEV-02 | confirmed |
| ACO-09 | high | No CPU microcode shipped or loaded early | intel-ucode/amd-ucode plus early cpio | confirmed |
| ACO-10 | high | No disk encryption, no Secure Boot, UEFI only | LUKS2; signed boot chain or key enrolment docs | confirmed |
| ACO-11 | high | Nothing verifies AcornOS on real hardware or a logged-in LXQt/XLibre session; CI builds no product | Session scenario; per-release hardware checklist | confirmed |
| ACO-12 | medium | OpenRC `swap` service never enabled, so fstab swap is ignored; no default swap or zram | Add `swap` to boot runlevel; zram service | partly |
| ACO-13 | medium | No udev hardware database: eudev-hwids not locked, no `hwdb.bin` built, so laptop hotkeys and sensor fixes are missing | Lock eudev-hwids; build hwdb as a root effect | confirmed |
| ACO-14 | medium | Daily update notice runs only at 02:00 through busybox crond, with no catch-up | Also check at boot or login | confirmed |
| ACO-15 | medium | No Bluetooth audio, no lock on suspend, English-only LXQt | pipewire-spa-bluez, xss-lock, lxqt `-lang` | confirmed |
| ACO-16 | medium | A/B needs about 45 GiB and refuses 40 GB disks (`policy.rs:110-115`) | Size from release; size field | confirmed |
| ACO-17 | low | Website says a failed root falls back automatically, but a hang needs a manual power-cycle (`HomePage.astro:89`, `boot.rs:6`) | Watchdog, or reword | confirmed |
| ACO-18 | low | Contract comments and todo contradict the code (XLibre "not installed", NVIDIA firmware "left out") | Update the comments | confirmed |
| ACO-19 | low | `/acorn/` loads an undisclosed shippibility.com badge; the privacy page also omits the daily channel fetch | Serve locally or disclose | confirmed |
| ACO-20 | low | os-release lacks `HOME_URL`, `BUG_REPORT_URL`, `SUPPORT_URL`; Alpine identity files remain | Add the fields; decide on Alpine files | confirmed |

**Corrections from verification (partly items):**

- ACO-02: see B3 (40 identifiers plus 3 header lines, not 43).
- ACO-04: AcornOS tracks Alpine v3.24 (`distro.toml:81`). 442 desktop-lock URLs and 13 base-lock URLs, elogind among them, point at v3.24/community. The v3.25 APKINDEX exists (HTTP 200). Under Alpine policy, community packages get no more fixes once the next stable is out. v3.24 still serves firefox-160.0-r0, which `recipes/firefox.pins:10` pins. The main repo stays supported, so the risk falls on the desktop/community packages. This overlaps with ACO-01, the blocker, and the root fix is the same (re-lock and release). The verifier did not check the v3.25 package versions.
- ACO-12: The OpenRC `swap` service is never enabled. `installed-system.rhai:83-86` `base_services` lacks it, and the shipped 1.0 `rootfs-source/etc/runlevels` has no swap in boot, sysinit or default, so the swap entries recstrap writes to fstab (`fstab.rs:122,134`) are never activated. The default layouts have no swap, and nothing sets up zram (`CONFIG_ZRAM=y` in `_shared/kconfig:52`). The stated requirement is "4 GB (8 GB with the desktop)" (`docs/content/src/pages.ts:40`), not 4 GB for the desktop, so the OOM impact is less sharp than first claimed.
- ACO-06 (minor): 541 entries in `SOURCES.txt`, not 551.
- ACO-13 (minor): eudev-dev is in the apps-build lock only.

**Details (blocker and high):**

- **ACO-01, ACO-02, ACO-03:** see B2, B3 and B1.
- **ACO-04 Alpine v3.24 community EOL.** Evidence and correction above. *Impact:* Firefox, LXQt, Qt, PipeWire, NetworkManager and the rest of the desktop get no security fixes from the branch AcornOS tracks. *Fix:* rebase on v3.25: re-lock base and desktop, regenerate group pins, rebuild the display-server and login-screen prebuilts, and release. Make "move to each new Alpine stable within weeks" part of the release policy and say so on `/acorn/`.
- **ACO-05 Pins already 404.** On 2026-12-07, 10 of 209 URLs in `acorn-apk-lock.rhai` returned 404, among them `apk-tools-static-3.0.9-r0` (the installer's own apk), busybox, libcrypto3/libssl3, glib, shadow and zstd-libs. So did 13 of 755 Alpine URLs in `recipes/*.pins` (printing, desktop-libs, xlibre, thumbnailers). `recipes/xlibre.rhai:44` downloads "from the install medium's cache or the distribution's mirror". No mirror fallback exists in `tools/recipe/src`. The verifier re-checked three of the 23 URLs. Partial mitigation: the release's `parts-*.tar.zst` hold the apks, and `recupdate fetch-parts` can restore the cache by hand. *Impact:* nobody can rebuild 1.0 from the repo, and removing and reinstalling a group (printing, xlibre, thumbnailers) later fails. *Fix:* mirror every locked apk to project-controlled storage, list the mirror first in the pins, and add a CI job that HEADs every pin.
- **ACO-06 GPL source not held.** See B5. *Fix:* archive every aports commit's distfiles and APKBUILDs plus the kernel and XLibre sources per release, and build the initramfs busybox from source.
- **ACO-07 False update claim.** `docs/website/src/releases/acornos-1.0.ts:24` says "Verified in virtual machines ... and an update from 1.0 to 1.1 through a signed release channel." That contradicts `docs/release-readiness.md:22`. Every acorn release log records serial 1. `HomePage.astro:89` also promises "Signed OS releases (1.0, 1.1, ...)" on `/acorn/`. *Fix:* remove the claim and qualify the update text until an Acorn update scenario passes.
- **ACO-08 Guest polkit bypass.** Same as LEV-02. `recipes/lxqt.rhai:117` writes `50-acornos-desktop.rules` from `look.rhai:201-207`. The guest rule from `login-screen.rhai:116` sorts after it. *Not checked:* whether NetworkManager also releases saved Wi-Fi secrets to holders of `settings.modify.system`.
- **ACO-09 No microcode.** `distro/variants/acorn/distro.toml:136-140`; 0 ucode packages in the locks; `docs/desktop-todo.md:40` unchecked.
- **ACO-10 No encryption, no Secure Boot.** `tools/recinit/src/modules.rs:46-49` "No LUKS/LVM..."; `tools/recuki/README.md:5` "recuki does not sign"; `tools/reciso/src/lib.rs:3`, `iso.rs:118` EFI-only. Stated in `acornos-1.0.ts:32-33`.
- **ACO-11 No session or hardware verification.** `.github/workflows/ci.yml:5-6`. `desktop-boot.sh:50-52` and `login.sh:65-83` check only the installer, the greeter and service state, with no LXQt, Xorg or PipeWire assertion. `acornos-1.0.ts:25` says "Not yet verified on bare-metal hardware." The self-compiled XLibre has never run on real Intel, AMD or NVIDIA hardware. *Fix:* add a scenario that logs a user in through reclogin and asserts Xorg, lxqt-session, pipewire and wireplumber, plus a real-hardware checklist (one Intel and one AMD laptop) per release.

**Strengths:**

- Every locked apk is pinned by URL and SHA-256, with apk's key checked at lock time.
- Releases are signed, with downgrade refusal. There is a negative test for a missing part.
- The kernel config is checked strictly (`linux-compile.rhai:47-61`), with broad laptop coverage and hardening.
- XLibre 25.1.11 is current, built from pinned commits, and listed in `SOURCES.txt`.
- OpenRC is handled with care: services are checked before they are enabled, recab has an OpenRC startup health check, and the hwclock adjfile is redirected.
- The package-script effects that matter are reproduced deliberately, and setuid modes are correct.
- Secure defaults: root locked, sshd not enabled, firewalld refusing incoming connections, audit on, doas limited to wheel.
- The release notes list most real limits.

**Not checked:**

- Booting any AcornOS image, in a VM or on hardware (LXQt, XLibre, PipeWire, Wi-Fi, suspend).
- Whether NetworkManager releases secrets to `settings.modify.system` holders.
- Whether elogind needs the OpenRC `cgroups` service.
- The CVE detail behind each superseded package.
- The published GitHub assets (only local release folders were read).
- The GUI apps on musl.
- Whether the setuid bits seen stripped in the live `filesystem.erofs` are real.
- The kernel prebuilt digest and module signing policy.

### 3.3 Shared OS platform (both distros)

This section covers the install and boot chain (recpart, recstrap, recsetup, recinit, recuki, reciso, the installer TUIs) and update and release engineering (recupdate, `xtask release`, signing, channels, the Updater app). Every finding here affects both LevitateOS and AcornOS.

**Verdict: Not ready.** The foundations are good:

- recpart's erase is bound to a reviewed plan and confirmed twice, and recstrap has guards.
- Passwords travel only through stdin.
- The installed initramfs is read-only and strict about PARTUUIDs.
- recupdate verifies before it parses, bounds its downloads and resumes conservatively.
- Error messages are clear throughout.

What stands in the way:

- The release key and the source mirror (B4, B5).
- A wrong-partition wipe path: the typed boot step accepts any unmounted partition as root B and then formats or empties it.
- Private vulnerability reporting is switched off although SECURITY.md sends reporters there.
- There is no revocation and no channel expiry.
- The standalone Recipe packages are unsigned.
- No UEFI boot entry is created, and there is no Secure Boot, encryption or microcode.
- No scenario drives the installer apps, creates a user or logs in with a password.
- AcornOS updates and the Updater app have never run.

| ID | Severity | Finding | Fix (short) | Verified |
|---|---|---|---|---|
| OS-01 | blocker | Single release signing key unencrypted, no backup (see B4) | Offline backup, encryption, second key | confirmed |
| OS-02 | blocker | Released to stable without mirrored GPL source; hashes `unknown` (see B5) | Mirror sources per release | confirmed |
| OS-03 | high | A/B boot step will mkfs or empty any unmounted partition passed as `--slot-b`, with no check that it is root B | Require same disk, ROOT_B label, GPT type and handoff match | confirmed |
| OS-04 | high | No UEFI `Boot####` entry; relies on the removable-media fallback path | Register an entry and put it first in BootOrder | confirmed |
| OS-05 | high | UEFI only and Secure Boot must be off; nothing in the boot chain is signed; no BIOS El Torito | shim plus signed loader/UKIs, or prominent docs | confirmed |
| OS-06 | high | No disk encryption anywhere in the install chain | LUKS2 in recpart and recinit | confirmed |
| OS-07 | high | The required boot-loader step has no app; it is a typed recsetup command with example devices | Add a Boot step; take devices from `/run/install/state.json` | partly |
| OS-08 | high | Install scenarios never drive the installer apps, create a user or log in with a password | PTY scenario through the apps, user creation, reclogin PAM login | confirmed |
| OS-09 | high | SECURITY.md sends reporters to GitHub private vulnerability reporting, which is switched off | Turn it on or publish an email | confirmed |
| OS-10 | high | No key revocation, no compromise procedure, no manifest expiry | Signed expiry, serial cap, revocation list, runbook | confirmed |
| OS-11 | high | Standalone Recipe packages (sudoers rule, privileged helper) are unsigned; SHA256SUMS comes from the same origin | Sign SHA256SUMS and packages; verify in install.sh | confirmed |
| OS-12 | high | Mutable update rewrites the running root in place; a power cut can leave a mixed userland the previous-kernel entry cannot rescue | Document live-ISO recovery; stage the base; recommend A/B | confirmed |
| OS-13 | high | AcornOS has no update scenario; neither `recab update` nor `recupdate apply` has ever run on it | Add and pass it before AcornOS 1.1 | confirmed |
| OS-14 | high | The Updater app has never been started | Run it on a mutable install against a local channel | confirmed |
| OS-15 | medium | Release live media honour any `BOOT_INJECT` device and install its SSH keys for root, with sshd enabled | Compile out of release initramfs; no sshd by default | partly |
| OS-16 | medium | Reusing an existing ESP overwrites its `EFI/BOOT/BOOTX64.EFI` (e.g. Windows' fallback) with no backup (`boot.rs:303-312`) | Keep a foreign fallback; rely on the Boot entry | confirmed |
| OS-17 | medium | CI runs no tests for the partition and install tools (`ci.yml:55-57`, `check.rs:21-33`) | `cargo test` in CI; privileged loop job | confirmed |
| OS-18 | medium | A/B needs at least 45 GiB with fixed 20 GiB roots; disk-plan passes no size (`plan-runner.ts:22-48`) | As in issue 1 | confirmed |
| OS-19 | medium | Default installs get no swap of any kind (`policy.rs:87-92`, `plan.rs:52`) | zram by default on both inits | confirmed |
| OS-20 | medium | Install does not check rootfs, kernel or initramfs against the hashes in `release-set.json` on the medium | Hash-check in recstrap; "check the medium" boot entry | confirmed |
| OS-21 | medium | An interrupted configuration step refuses any changed answer, and the way out is unclear (`progress.rs:117-121`) | Allow replace before irreversible steps; `--restart` | confirmed |
| OS-22 | medium | The mutable boot step accepts any filesystem mounted at `/boot` as the ESP (`init.rs:45-59`, `:114-125`) | Use the A/B vfat/ESP-type check for both modes | confirmed |
| OS-23 | medium | On A/B installs the password cannot be changed on the running system (see B1) | State on `/var` | confirmed |
| OS-24 | medium | No early CPU microcode on installed systems (`levitate/distro.toml:176-177`, `acorn/distro.toml:139-140`) | Early cpio in recab entries | confirmed |
| OS-25 | medium | Guest session on by default and the installer does not ask; guest stages never run (`reclogin` README:1043) | Default off, or ask in system-setup | confirmed |
| OS-26 | medium | `recab update` with nothing newer overwrites the other root, the only rollback (`update.rs:352-405`) | Stop when the serial is not higher | confirmed |
| OS-27 | medium | `release publish` resume skips remote assets of the same size without comparing content; same-serial republish allowed (`xtask release.rs:603-610`, `:656-659`) | Compare digests; require a higher serial | confirmed |
| OS-28 | medium | `release publish` never verifies its signature against the committed public key before pushing the channel (`release.rs:216-231`) | Verify against `distro/keys/release/*.pub` | confirmed |
| OS-29 | medium | Release builds only warn on uncommitted recipes and record no superproject or submodule commits | Fail on a dirty tree; record SHAs | partly |
| OS-30 | medium | CI checks licences, not advisories; no tests for the update code; Qt Updater never built in CI | `cargo deny` advisories; unit tests; CMake job; SHA pins | confirmed |
| OS-31 | medium | No free-space check before about 1 GB downloads; fetched release stays in `/var/cache` after success | statvfs checks; remove the cache after apply | partly |
| OS-32 | low | The ESP's fstab entry inherits fmask/dmask 0022, so ESP files are readable by every user | umask=0077 | partly |
| OS-33 | low | `recpart list-disks` offers the live system's loop devices as install targets (`preflight.rs:60-63`) | Hide loops; mark the installer medium | confirmed |
| OS-34 | low | A test-harness serial profile (`99-serial-test.sh`: no echo, no prompt on ttyS0) ships in every live medium | Only through the test channel | confirmed |
| OS-35 | low | The ISO's UKIs use the build host's systemd stub, not a pinned one (`tools/recuki/src/lib.rs:130-144`) | Pass `--stub` from the rootfs | confirmed |
| OS-36 | low | Installer is text-only, with no screen reader or braille support | speakup/espeakup and brltty on live media | confirmed |
| OS-37 | low | `fetch-parts --from` hashes a file, then reopens it to unpack (TOCTOU; `parts.rs:157-198`) | Hash and unpack from one handle | confirmed |
| OS-38 | low | `link_stays_inside` is lexical; a chain of in-archive links can point outside the cache (needs a signed part) | Refuse `..` or resolve against created links | confirmed |
| OS-39 | low | Offline, `recupdate check` and `notice` fail before reporting an interrupted apply, so the Updater does not offer "Finish the update" | Report `interrupted` without the network | partly |
| OS-40 | low | AcornOS daily notice depends on busybox crond's fixed time with no catch-up | Check at boot or login | confirmed |
| OS-41 | low | The Updater calls pkexec with the PATH-relative name `recupdate` (`kit/release.cpp:69-72`) | Absolute `/usr/bin/recupdate` | confirmed |
| OS-42 | low | The daily network job runs as full root with no systemd sandboxing (`recupdate-notice.service`) | Dedicated user, ProtectSystem, NoNewPrivileges | confirmed |
| OS-43 | low | Release docs no longer match reality (runbook status, "Nothing here is built"); GitHub release body has no notes or limits | Update the docs; pass real `--notes` | confirmed |

**Corrections from verification (partly items):**

- OS-07: The required boot-loader step has no app: the user types a recsetup command with partition devices, which the guide prints with example devices. system-setup does warn that the system is not bootable yet and points to the Boot guide step (`pages.tsx:928,941`, `setup-screen.tsx:297`). But nothing fills in the devices from the disk step's handoff.
- OS-15: Release live media honour any block device labelled `BOOT_INJECT`, with no command-line opt-in, and install its SSH keys as root's `authorized_keys`, with sshd enabled. Anyone who can attach or plant such a medium gets network root on the live session during the install. Physical access to the live session already gives passwordless root on the consoles (`live-overlay.rhai:22-35`), so the added exposure is the remote channel. Same root cause as LEV-18.
- OS-29: Release builds only warn about uncommitted `recipes/` changes (`distro/builder/src/update_release.rs:413-420`). The manifest records the recipes submodule HEAD as `recipes.revision` (`:334`, `:395-421`), but not the superproject commit, the builder or tool submodule SHAs, or a dirty flag. `identity()` (`:203-213`) has no source commit, and publish does not check repository state.
- OS-31: There is no free-space check (no statvfs in `tools/recupdate/src`). `fetch::into_cache` (`tools/recupdate/src/fetch.rs:78-115`) downloads into `/var/cache/recupdate/<serial>` and removes other serial folders only on the next fetch (`:103-114`). Neither `apply.rs` (`clear_intent` at `:313-314`) nor recab update removes anything after success. The boot step copies to the ESP without a space check. (Original line citations in `fetch.rs` were wrong.)
- OS-32: The ESP inherits vfat's default fmask=0022/dmask=0022, so kernels, initramfs and loader files are readable by every local user. A systemd-boot random seed would also be readable if systemd creates one on LevitateOS; recab itself writes none, and AcornOS has none.
- OS-39: `report()` and `notice()` both call `load_channel()` (network) before `build_report()` reads the intent record (`check.rs:14-18`, `:111-121`). The Updater builds its state from `available.json` (`tools/gui/kit/release.cpp:155-218`; `updater/window.cpp:83,92`), which `notice` does not refresh offline, so the Updater does not offer "Finish the update" after an offline interruption, although `recupdate apply` could resume from the cache (`apply.rs:205-224`).
- OS-24 (minor): the cited `compose.rs:927-931` filter applies only to the apps-build root. The distro.toml comments are the real evidence.
- OS-27 (minor): the manifest SHA-256 comes from `release.rs:509`, not `:470-476`.

**Details (blocker and high):**

- **OS-01, OS-02:** see B4 and B5.
- **OS-03 Slot-B wipe.** `tools/recstrap/src/bin/recsetup/plan.rs:606-624` checks only that slot B differs from slot A and is not the mounted root. `tools/recab/src/installation.rs:184-194` checks only that it is an unmounted block device. `installation.rs:218-223` falls back to `other::make_filesystem` on any mount error, and `other.rs:110-121` runs `mkfs.ext4 -F -q`. If B does mount as ext4, the sync removes everything the source lacks (`sync.rs:1-2`). The guide prints fixed example devices (`docs/content/src/install.ts:156-168`, `06-installation-boot.ts:74`). *Impact:* a typo or a copied example device on a dual-boot machine silently reformats or empties an NTFS volume, a data disk or another distro's root. *Fix:* require the same disk as root A, the ROOT_B label, the Linux GPT type and a match with `/run/install/state.json`. Never mkfs on a mount failure unless blkid shows no filesystem or the ROOT_B label. Fill the boot command from the state file.
- **OS-04 No firmware boot entry.** `tools/recab/src/boot.rs:288-315` copies only to `EFI/systemd/` and `EFI/BOOT/`. `init.rs:66-87` sets only LoaderEntry variables. No efibootmgr or BootOrder code exists. This was already noted in `docs/backend-audit.md:161-163`. *Impact:* on laptops with existing entries, the install looks like it failed; a second ESP's fallback is almost never scanned. *Fix:* register a `Boot####` entry on the ESP PARTUUID and put it first in BootOrder; test with a pre-populated OVMF NVRAM.
- **OS-05 Secure Boot.** `tools/reciso/src/lib.rs:283`, `iso.rs:112-119` (no BIOS El Torito), `recuki README:5`, `distro/builder/src/process.rs:392`. *Impact:* the ISO refuses to boot on most retail laptops until firmware settings are changed, and it cannot boot on BIOS-only machines.
- **OS-06 No FDE.** `tools/recinit/src/modules.rs:44-49`; recpart `policy.rs:29-37` offers only vfat, ext4 and swap; there is no cryptsetup step in `init_installed.template`.
- **OS-07 Typed boot step.** `tools/tui/apps/install/system-setup/src/app/runner.ts:48-59` never passes `--boot` or the slot flags; `06-installation-boot.ts:63-76`. See the correction above.
- **OS-08 Tests skip the user flow.** `testing/install-tests/src/scenarios/install.rs:60-82` runs `recpart apply` without `--expect`, `recstrap --force` and `recfstab >> fstab`. `install.rs:102-104` calls recsetup with no `--user`. `mod.rs:785-796` logs in as root on serial. `login.sh:62-83` only checks processes. The reclogin README (`:962-1098`) lists login, autologin and guest as never run. *Fix:* a PTY scenario through disk-plan, base-system and system-setup that creates an admin user, boots, logs in through reclogin with PAM, and uses sudo/doas.
- **OS-09 Vulnerability reporting off.** `SECURITY.md:9`; `gh api repos/LevitateOS/LevitateOS/private-vulnerability-reporting` returned `{"enabled":false}`; `release-readiness.md:29` runbook step 1 not done. *Impact:* reporters find no button and may file public issues.
- **OS-10 No revocation or expiry.** `tools/recupdate/src/release.rs:293` accepts any key in the folder. The Manifest (`:43-57`) has no expiry. `load_channel` (`:195-200`) accepts serial >= installed. *Impact:* without the key, a freeze (serving the old channel) hides security releases forever. With a stolen key, a manifest with serial `u64::MAX` locks out all genuine releases. *Fix:* signed expiry and periodic re-signing, a cap on serial jumps, a revocation list in the signed base, and a compromise runbook in SECURITY.md.
- **OS-11 Unsigned standalone Recipe.** See REC-03; same evidence (`tools/recipe/scripts/web-install.sh:603-663`, `xtask/src/tasks/recipe_release.rs:24-30`, `:1073`).
- **OS-12 Mutable power loss.** `tools/recupdate/src/apply.rs:288-297` runs `recipe --system apply-release` on `/`. `boot.rs:12-17` keeps only the previous kernel entry, which boots the same root. `release-engineering.md:146-150` accepts this. No live-ISO recovery procedure is documented, although `--root DIR` makes one possible. *Fix:* document chroot recovery, consider staging the base, and show the risk in the Updater.
- **OS-13 Acorn update never tested.** `release-readiness.md:22`. No update scenario exists in `testing/` or xtask. AcornOS uses a different notice path (crond).
- **OS-14 Updater never run.** `tools/gui/updater/README.md:83`: "Not run: the app was never started ... it compiled and nothing more." Only two commits. The 2026-11-18 verification used the CLI.

**Strengths:**

- recpart refuses to apply unless the plan rebuilt from the live disk equals the reviewed plan. disk-plan always passes `--expect` and binds the typed token to it, and preflight refuses mounted, held or swapped disks.
- recpart's apply order is safe for resizes, with a dry run of ntfsresize and rollback of mounts.
- recstrap is defensive: guards, space estimates, EROFS validity, post-extraction checks.
- Passwords never appear in argv or JSON, and recsetup's progress file is opened safely and holds no secrets.
- recab init guards the A/B structure: distinct PARTUUIDs, root A read-only during the copy, compare and verify afterwards.
- The installed initramfs fails safely and explains itself before the shell. The systemd-boot editor is disabled.
- Storage and input drivers are built into the kernel.
- recupdate checks the Ed25519 signature over the exact bytes before parsing, caps downloads, verifies hashes before renaming, and refuses unsafe archive members. The mutable apply uses a lock, an intent record and precondition checks. A/B update never touches the booted root.
- The publish flow is resumable, refuses oversize assets, moves the channel pointer last and refuses a lower serial.
- Both 1.0 releases are live with signed channels that match the committed key. The website offers verification commands.

**Not checked:**

- No ISO, VM or hardware was booted.
- reclogin was not audited line by line (PAM ordering, greeter sandbox, guest sweep, X privileges).
- Which chpasswd runs on AcornOS, and its hash algorithm.
- recpart's manual-layout validation in full (BitLocker, hibernated NTFS).
- recab's sync engine internals.
- The installer TUIs on small terminals.
- Whether erofs images carry checksums.
- Whether the published 1.0 ISOs actually contain the `BOOT_INJECT`-capable initramfs.
- Whether the key backup exists.
- ureq Range handling across GitHub CDN redirects.
- RAM use of fetch-parts on the live medium.
- RUSTSEC status of `Cargo.lock` (cargo-deny and cargo-audit not available).
- The contents of the website release-notes pages.

### 3.4 Recipe (engine, CLI, catalog, Recipe GUI)

**Verdict: Not ready.** The engine is carefully built:

- Downloads need hash pins and are written atomically.
- Catalog indexes are validated strictly.
- The user store switches generations atomically.
- System changes refuse to overwrite admin edits.
- The root guard is tight and well documented.

Every catalog recipe compiles, every payload is pinned by SHA-256 over https, and network allow-lists match the sources. But Recipe is not yet a package manager strangers can trust with root:

- Catalog indexes, which are code that system installs run, come unsigned from a moving GitHub branch with no rollback protection.
- The standalone packages are unsigned, and they ship a passwordless sudoers rule that `RECIPE_SUDOERS_GROUP=none` does not remove.
- The tarball install aborts on the read-only-`/usr` distros the installer sends to it.
- The runtime that HEAD depends on has no recorded end-to-end install.
- Standalone users have no update path.
- AcornOS group pins point at a mirror that deletes superseded packages.
- Nothing refreshes pins for security fixes.
- The GUI's core flows never ran against the real `recipe`, its Stop cannot stop a pkexec run, and the GUI and recipes repos have no licence.

| ID | Severity | Finding | Fix (short) | Verified |
|---|---|---|---|---|
| REC-01 | high | Catalog indexes trusted on TLS alone; no signature or rollback protection; default source is branch master | Sign index.json; pin key; monotonic serial | partly |
| REC-02 | high | Catalog trust rests on TLS and the GitHub account; commits unsigned; remote recipes installed as root through pkexec | Same as REC-01; branch protection, signed commits | partly |
| REC-03 | high | Standalone release packages unsigned; SHA256SUMS from the same origin | Sign SHA256SUMS and packages | confirmed |
| REC-04 | high | Tarball install fails on read-only-`/usr` systems the installer routes to it, leaving a partial install uninstall refuses to remove | Stage under the prefix; incremental manifest or rollback | confirmed |
| REC-05 | high | Public-lifecycle runtime doc trail still says unverified; catalog, OS part and standalone installs have no recorded result; 52 commits unreleased | Run and record the five steps; then release | partly |
| REC-06 | high | Root-run image preparation follows symlinks (R14 still open; R13 fixed) | `openat2 RESOLVE_BENEATH` in `prepare_root` | partly |
| REC-07 | high | AcornOS group pins point at Alpine's live mirror, which deletes superseded packages | Mirror pinned apks; HEAD check in CI | confirmed |
| REC-08 | high | Nothing tracks or alerts on security fixes for the pinned set; Firefox updater off | Scheduled pin and advisory checks; SLA | partly |
| REC-09 | high | Recipe GUI's Stop and "Stop it and close" cannot stop a pkexec run, yet the window says it stopped | Privileged cancel path; hide Stop meanwhile | confirmed |
| REC-10 | high | Recipe GUI's install, update, remove and system flows never ran against the real `recipe` or polkit; no CI builds it | Real-engine integration story; CI build | confirmed |
| REC-11 | high | desktop-apps (tools/gui) and recipes repos carry no licence file, yet binaries claim MIT OR Apache-2.0 | Add licence files and SPDX headers | confirmed |
| REC-12 | medium | `RECIPE_SUDOERS_GROUP=none` does not remove the sudoers rule the packages already contain; the message says otherwise | Make the rule opt-in | partly |
| REC-13 | medium | Push CI runs no Recipe tests; the 147 e2e tests run only on manual dispatch | Run non-root e2e on push; gate releases | partly |
| REC-14 | medium | Ginux-side runs: no storage cap, any address on granted ports, shared uid 65534, TOCTOU-bypassable path checks (`docs/runtime-limits.md`) | Quota'd state root; document as not a boundary | confirmed |
| REC-15 | medium | A system receipt schema change forces an OS reinstall; no migration | Forward migrations; N-1 to N test | partly |
| REC-16 | medium | Changes on a non-A/B root are applied in place: removals first, then writes, with no journal (`src/system.rs:1516-1686`) | Journal plus rescue path | confirmed |
| REC-17 | medium | Standalone Recipe has no update channel or notice | Signed repos or `recipe self-update` | confirmed |
| REC-18 | medium | The installer in the repo expects a release layout (guard, allowlist) that the only release, 0.2.0, lacks | Version install.sh with the release | confirmed |
| REC-19 | medium | Static binaries ship without third-party licence notices; package licence tag omits Ginux's Apache-2.0 (`recipe_release.rs:20,520-525`) | Generate THIRD-PARTY-LICENSES; combined tag | confirmed |
| REC-20 | medium | Every Ginux run expands the 1.3 GB image on filesystems without reflinks (ext4) | Measure; overlay lower layers | confirmed |
| REC-21 | medium | No PDF viewer, image viewer (LevitateOS), media player, office suite or mail client in the catalog | Layer-4 recipes | confirmed |
| REC-22 | medium | codecs (RPM Fusion), Steam launcher and Antigravity pinned by trust on first use (`codecs.rhai:19-23`, `steam.rhai:11-13`, `antigravity.rhai:8-9`) | Verify signatures at pin time | confirmed |
| REC-23 | medium | Adding a source, including a home folder, as a system source gives no trust warning (`client.cpp:514-522`) | Warn; refuse non-root-owned folders for system scope | confirmed |
| REC-24 | medium | GUI offers a differing older catalog version of a remote-source system package as an "Update" | Compare by version order | partly |
| REC-25 | medium | Recipe GUI barely accessible to screen readers; no translations (`kit/parts.cpp` ClickLabel) | Real buttons, accessible names, translations | confirmed |
| REC-26 | medium | No NVIDIA proprietary driver recipe; Steam's documented requirement unmet (`steam.rhai:64`) | Write it, or state it plainly | confirmed |
| REC-27 | medium | Steam and codecs recipes never run; codecs overrides libavcodec system-wide (`codecs.rhai:25-31`) | Run on hardware or mark experimental | confirmed |
| REC-28 | low | `profile.sh` puts Recipe's bins before `/usr/bin`, so packages can shadow distro commands (by design) | Warn on collisions; document | partly |
| REC-29 | low | Tarball install.sh and release notes describe the old 330 MB first-run flow | Update the strings | confirmed |
| REC-30 | low | User packages may contain no symlinks and only `bin/`, `share/`, `lib/` (`packages.rs:658-668`) | Allow in-package relative links, libexec | confirmed |
| REC-31 | low | Standalone Recipe is x86_64-only (`web-install.sh:483-487`) | State it; aarch64 later | confirmed |
| REC-32 | low | `recipe hash` emits ANSI colour when piped; `NO_COLOR` not honoured | Check for a tty; honour `NO_COLOR` | partly |
| REC-33 | low | `docs/ci.md` describes pins and dispatch inputs that do not exist | Update it | confirmed |
| REC-34 | low | Sudoers rule installed without a syntax check where visudo is absent; tarball never checks it | Require `visudo -c` | confirmed |
| REC-35 | low | muse (Meta current-only channel) and gxx (Rocky 10.2 tree) pin URLs upstream retires | Mirror or add fallback URLs | partly |
| REC-36 | low | codex, opencode, pi and muse rely on the user to stop self-updates; only claude-code enforces it | Launcher pattern | confirmed |
| REC-37 | low | GUI catalog reads have no timeout or cancel (`client.cpp:76-101`) | Per-query timeout with Try again | confirmed |
| REC-38 | low | GUI calls pkexec with PATH-relative `recipe`; polkit action bound to `/usr/bin/recipe` | Absolute path | confirmed |
| REC-39 | low | `desktop-runtime.pins` records no licence for 111 packages; codex, pi and opencode install no licence text | Record RPM License; fetch LICENSE | confirmed |
| REC-40 | low | Pin generator hard-codes the maintainer's home path and leaves 57 MB of untracked RPMs in the checkout | Relative KEY, temp rpmdb, `.gitignore` | confirmed |
| REC-41 | low | AcornOS Firefox gets a hard-coded "LevitateOS" toolbar bookmark (`firefox.rhai:79`) | Derive from os facts | confirmed |
| REC-42 | low | `docs/recipe-catalog.md` AI-tools table is stale | Update or generate it | partly |
| REC-43 | low | Recipes CI builds the checker from the tip of recipe master and checks only the index | Pin the commit; scheduled URL checks | confirmed |

**Corrections from verification (partly items):**

- REC-01: Catalog indexes are trusted on TLS alone. `tools/recipe/src/bin/recipe/runtime.rs:19` sets the default source to `raw.githubusercontent.com/LevitateOS/recipes/{rev}/{path}` on branch master. `fetch()` (`sources.rs:361`) and `fetch_index()` (`sources.rs:386`) do no signature check. `catalog.rs:395-449` `published()` checks only shape, names, per-file sha256 and a 40/64-hex commit. `refresh()` (`sources.rs:583-609`) keeps whatever it fetched, with no check that it is newer, so a rollback is possible. `system.rs:415-455` `allowed()` lets a system package own `etc/` and `usr/`. This is a real gap for a manager that installs as root. It is comparable to TLS-trusted git catalogs (Homebrew, AUR), so it was rated high, not blocker.
- REC-02: The remote index and recipe files are authenticated only by HTTPS and the GitHub account (`sources.rs:347`, `:589-600`). On release systems, system groups come from the signed release copy instead (`sources.rs:20-26`), so the Firefox example does not run from the remote index there. But every other remote recipe runs from an unsigned index, including ones installed system-wide as root through the GUI's pkexec path (`client.cpp:415-421`) and every user-scope install.
- REC-05: The doc trail still records the runtime as unverified (`CHANGELOG.md:21` "Unbuilt, never run."; `docs/ginux-public-lifecycle-migration.md:646`). Verification steps 3-5 (catalog install, OS part build, standalone Fedora/Ubuntu install) have no recorded result, and 52 commits since 0.2.0 are unreleased. Later commits show that e2e tests were run and adjusted (4757fcd, 99c6743, 57ff5e5) and that digests were derived (2675479), so "never run" is stale for the e2e step.
- REC-06: R13 (whiteout symlink traversal) is fixed in the pinned fork: tools/ginux a69db030 adds `safe_whiteout_dir` (`crates/ginux-oci/src/lib.rs:499-525`), and it is an ancestor of pin 2dfc377b. `docs/runtime-limits.md:147-156` is stale on R13. R14 is still open: `tools/ginux/scripts/ginux-host-instance-helper.sh:635-675` `prepare_root` runs as root and does `mkdir -p`, `cp /etc/resolv.conf`, `chown -R` and `install -D` inside the image tree, all of which follow symlinks the image may contain. A hostile image passed by a root caller or the OS builder can overwrite host files. Group members are protected by the digest allowlist.
- REC-08: Nothing tracks or alerts on security fixes for the pinned package set. System groups (Firefox, NSS, codec dependencies) are updated only through a new OS release (`release-engineering.md` section 8 item 7). No release has followed 1.0, no scheduled job checks pins or advisories, and Firefox's updater is off, so browser and library CVEs stay unpatched until the maintainer cuts a release by hand. Catalog apps such as antigravity (`desktop-runtime.pins`, generated 2026-11-18) and rec-apps/xlibre (pins moved by hand) have no freshness check either.
- REC-12: The RPM, deb and apk always contain `/etc/sudoers.d/recipe-ginux` (`xtask recipe_release.rs:228-233`, `runtime.rs:697-703`). `RECIPE_SUDOERS_GROUP=none` (`web-install.sh:57-59`, message at `:376`) only skips the installer's own write. The opt-out therefore does not work, and the message is misleading. The rule grants the admin group (who "may become root anyway", `data/sudoers-recipe-ginux:13`) a passwordless sandbox restricted by the guard, not passwordless root.
- REC-13: Push CI runs no Recipe tests (`tools/recipe/.github/workflows/ci.yml`, shared `rust-ci.yml@00996159`). The 147 `#[test]` cases in `tests/`, including non-root ones such as `tests/e2e/guard.rs`, do not run on push. The absence of unit tests is a deliberate project rule, not a defect.
- REC-15: `src/system.rs:69-100` refuses any receipt schema other than 2 and tells the user to reinstall, and no migration exists. Schema 2 has been current since adca810 (2026-11-18), and no change is pending, so this is a latent hazard for the next format change, not a present breakage.
- REC-24: For system software from a remote source (not the release's own groups, which are excluded by `origin != 'system'`), `client.cpp:340` offers an "Update" whenever the catalog version string differs, including when it is older.
- REC-28: `data/profile.sh` prepends Recipe's profile bins before `$PATH` by design ("a user's own software wins"). Accidental shadowing on standalone hosts is a real UX and support issue. The security framing is weak, because a malicious recipe already runs code at install.
- REC-32: Only `recipe hash` (`commands.rs:801-823`) emits colour unconditionally. List and result output switch to JSON when stdout is not a tty.
- REC-35: Only muse and gxx are affected, and no recipe currently depends on gxx, so today the impact is those two recipes failing to download.
- REC-42: The AI-tools table is stale (antigravity shows not done; opencode and claude-code shown as glibc-only). The recipe-gui README's "not finished" note is accurate, not drift.

**Details (high):**

- **REC-01 and REC-02 Unsigned catalog.** See the corrections. *Impact:* anyone who can push to LevitateOS/recipes master, or who controls the raw GitHub endpoint, can ship a recipe that runs as root at the next system install, and a replayed older index rolls users back without notice. *Fix:* sign `index.json` with Ed25519 (as release channels already are), pin the public key in the binary, verify before `keep()`, refuse older or expired indexes, and protect the branch.
- **REC-03 Unsigned standalone packages.** `tools/recipe/scripts/web-install.sh:603-628` compares against a SHA256SUMS from the same release. `:644-645` says "The packages are not signed yet". It installs with `zypper --no-gpg-checks`, `tdnf --nogpgcheck` and `apk add --allow-untrusted` (`:650-663`). `recipe_release.rs:293` writes SHA256SUMS unsigned. *Impact:* whoever can change the release assets or the website's install.sh gets root on every installing machine, because the package installs a sudoers rule and a root helper. *Fix:* sign SHA256SUMS and the native packages with a key pinned in install.sh.
- **REC-04 Tarball on read-only `/usr`.** `web-install.sh:107-132` sends ostree, Atomic, SteamOS and Bazzite systems to the tarball. `runtime.rs:617-625` stages root-run files at fixed `/usr` paths regardless of prefix. The tarball install.sh (`recipe_release.rs:794-860`) runs `set -eu` and writes its manifest only at the end, and uninstall exits when the manifest is missing (`:907-910`). `web-install.sh:344` computes a path the tarball does not contain. This applies to the next release built from HEAD. *Fix:* stage under the prefix, write the manifest incrementally or roll back on error, and test on an image-based distro.
- **REC-05 Runtime unverified.** See the correction. *Fix:* run and record catalog install, OS part build, and standalone installs on Fedora 44 and Ubuntu 24.04 before the next release; update the CHANGELOG and migration status.
- **REC-06 R14.** See the correction. *Fix:* resolve beneath the instance root (`openat2 RESOLVE_BENEATH`) in `prepare_root`, in the fork and upstream, and update `docs/runtime-limits.md`.
- **REC-07 Alpine pin rot.** `xtask/src/tasks/apk_lock.rs:17` and `:329` use live branch URLs. The Fedora side pins Koji to avoid this (`base.rs:682-689`). 755 rows point at dl-cdn v3.24. The only fallback is the install medium's cache (`offline_cache.rs:7-8`). See ACO-05 for observed 404s. *Fix:* a content-addressed project mirror, listed first or as a fallback in the pins, plus a daily HEAD check.
- **REC-08 No security refresh.** See the correction. Evidence: the `.pins` headers are locked 2026-11-16/18; the last recipes commit is b90fc71 (2026-11-18); recipes CI runs only `index --check`; `firefox.rhai:73`. *Fix:* scheduled generator `--check` runs and `recipe updates --upstream`, advisory tracking, and a documented security SLA.
- **REC-09 GUI Stop under pkexec.** `tools/gui/kit/run.cpp:70-73` sends SIGTERM from the user, and `run.cpp:48-51` kills in the destructor. pkexec runs recipe as uid 0 (`client.cpp:415-421`), so the signals fail with EPERM. `window.cpp:999` says "If you close the window now it is stopped", and `:1051-1056` closes after 8 s anyway. `docs/gui-ux-gaps.md:262` R13 is still open. *Impact:* the user believes a system change stopped while root keeps writing, and may power off mid-write. *Fix:* a cancel path through the same polkit action, or a system service; until then, hide Stop for root runs and reword the dialog.
- **REC-10 GUI never run against the real engine.** `tools/gui/recipe/README.md:464-506`: offscreen against a Python stand-in only; system-software work "compiled, nothing more"; no pkexec run. `tools/gui` has no `.github`, and no superproject workflow builds it. The app ships through `rec-apps.rhai:60-82`.
- **REC-11 No licence in desktop-apps and recipes.** `git ls-files | grep -i licen` is empty for both repos. `rec-apps.rhai:36` declares "MIT OR Apache-2.0" and installs no licence text. *Impact:* the public repos are legally all-rights-reserved, which contradicts the licence the shipped binaries claim. *Fix:* add LICENSE-MIT/LICENSE-APACHE and SPDX headers, and install the texts under `usr/share/licenses/rec-apps`. Same root cause as RAB-04 and RDS-02.

**Strengths:**

- Payload downloads need a full SHA-256 pin, stage next to the destination, verify before an atomic rename, and handle resume carefully.
- Remote index validation is strict (safe file names, per-file sha256 and size, https only with a careful loopback exception).
- The user package store is generation-based with a single symlink switch under a lock. Setuid files, symlinks and special files cannot enter a profile.
- System changes keep admin edits (`NAME.recipe-new`), confine writes beneath the root, flush with syncfs and can resume.
- The passwordless path goes through a small, strict root guard (`src/bin/recipe-ginux-guard.rs:248-517`).
- Host-side runs are confined (seccomp, path rules, transient uid).
- The runtime image is content-addressed.
- Limits and residual risks are documented candidly.
- Release tooling records provenance and refuses dirty inputs.
- All 73 recipes compile. 1,731 pin rows all have sha256, size and https. Network allow-lists match the sources.
- The musl/glibc split is explicit. Proprietary items are flagged.
- The GUI uses argument lists (no shell), reads asynchronously, and compiles stories out of OS builds.

**Not checked:**

- Whether e2e or managed-integration suites passed on HEAD (no logs).
- Which install.sh is live at levitateos.org, and what the 0.2.0 assets contain.
- The guard's import/config code beyond line 560, the launch code, network endpoint pinning and library rewriting.
- Ginux internals (R2 syscall coverage, SELinux interaction).
- Real installs on Fedora, Ubuntu, Silverblue/SteamOS or Alpine.
- Rhai resource bounds.
- `cargo audit` on 234 crates.
- Disk-full and power-loss behaviour.
- Non-UTF-8 paths.
- Whether pinned URLs other than the AcornOS sample currently resolve.
- Whether prebuilt archives match the current sources.
- Group install runtime behaviour.
- The GUI on a real desktop (rendering, Orca, polkit prompt).
- The installed path of `recipe` in the images.

### 3.5 recab (A/B root manager, CLI and GUI)

**Verdict: Not ready.** The copy and boot-switch engine is among the most careful code in the project:

- It inventories and plans before it writes, including capacity.
- It removes the other root's entry first and verifies the copy by digest.
- File access is descriptor-confined with `RESOLVE_IN_ROOT`.
- Boot defaults are written durably.
- There is a VM scenario.

What it guarantees around that engine falls short:

- On A/B, `/etc` is read-only (B1).
- Rollback covers only user-space emergencies, timeouts and kernel panics. A bad kernel or initramfs from `recab update` waits forever at the initramfs shell, and a "degraded" boot becomes the permanent default, while the CLI and GUI promise that the previous root starts again.
- No NVRAM boot entry is ever created.
- The GUI repository has no licence.
- Update and copy can overwrite the last known-good root when the booted root is not yet proven, and `recab update` reinstalls the same serial.

| ID | Severity | Finding | Fix (short) | Verified |
|---|---|---|---|---|
| RAB-01 | blocker | `/etc` on the locked read-only root; nothing redirects machine state (see B1) | Per-machine state on `/var` | confirmed |
| RAB-02 | high | An updated root that fails inside the initramfs waits at an emergency shell forever: no automatic rollback for kernel or initramfs regressions | Add `rd.emergency=reboot` to trial entries, or boot counting | confirmed |
| RAB-03 | high | recab never registers a `Boot####` NVRAM entry; relies on the `EFI/BOOT` fallback | Register an entry; write `EFI/BOOT` only if empty or ours | partly |
| RAB-04 | high | The recab GUI (desktop-apps repo) has no licence; links Qt (LGPL) | Add a licence; Qt notice in the images | confirmed |
| RAB-05 | medium | copy and update overwrite the boot default when the booted root is not yet the default, so the promised fallback points at the broken root (`ab.rs:136-245`, `update.rs:352-405`) | Refuse while booted != default, or `--force` | confirmed |
| RAB-06 | medium | A root that boots "degraded" becomes the boot default (`init_system.rs:268`, `ab.rs:307-313`); GUI promise does not cover it | Must-pass units; reword | confirmed |
| RAB-07 | medium | `boot-other` and update step 5 check only ESP files, not whether the other root is healthy or mounted (`ab.rs:263-277`) | Require mounted or fsck-clean; `other_healthy` in status | confirmed |
| RAB-08 | medium | recab and Recipe use different locks, so `recab copy` can run while Recipe writes the other root | Share `/run/lock/recab.lock` | confirmed |
| RAB-09 | medium | `recab update` at the same serial wipes the other root and reinstalls | Refuse unless the serial is higher, or `--reinstall` | confirmed |
| RAB-10 | medium | The ESP's systemd-boot is written only at install, never updated | Update it after a proven boot, keep the old one | confirmed |
| RAB-11 | low | `recab started` can reboot in a loop when the default root's entry is missing and firmware falls back to the same failing root | Reboot only when another bootable default exists | partly |
| RAB-12 | low | REQUIREMENTS.md, "the whole contract", omits `recab update`; README says update never ran | Add REQ entries; fix the status | confirmed |
| RAB-13 | low | Refusals caused by the destination root never fall back to recreating it, so copy stays stuck (`ab.rs:181-191`) | Recreate, or `copy --fresh` | confirmed |
| RAB-14 | low | `boot-other` and update need writable EFI variables, with no menu-pick guidance (`boot.rs:168-172`) | Tell the user to pick in the menu | confirmed |
| RAB-15 | low | recab has no automated tests; CI runs only check and clippy | Host tests of entry, efivars, sync | partly |
| RAB-16 | low | The root binary honours stand-in environment overrides for the programs it runs (`update.rs:22-24`, `:110-114`) | Test-build feature only | confirmed |
| RAB-17 | low | Copy failures inside update are not marked partial; update and boot-other JSON have no schema | Classify as PartialUpdate; schemas | confirmed |
| RAB-18 | low | The GUI can be closed during a copy or update without warning, killing pkexec's child | Ask before closing | confirmed |
| RAB-19 | low | The GUI refuses any status schema other than exactly 11 (`status.cpp:8-11`) | Accept >= 11 | confirmed |

**Corrections from verification (partly items):**

- RAB-03: recab never registers a `Boot####` NVRAM entry or touches BootOrder. It copies systemd-boot to `EFI/systemd/` and the `EFI/BOOT/BOOT<ARCH>.EFI` fallback (`boot.rs:289-316`), and it sets only LoaderEntryDefault and LoaderEntryOneShot (`init.rs:64-80` point_firmware, `boot.rs:176-179`). This was already recorded as open in `docs/backend-audit.md:161-163` (rated medium there), so it was known before. Same problem as OS-04.
- RAB-11: started reboots on Emergency or TimedOut whenever `default_slot() != Some(booted)` (`ab.rs:314-323`), and that includes None. When the default names a foreign bootable entry, that OS boots and nothing loops. A loop needs the default root's entry or files to be missing and the firmware to fall back to the same failing root, which mostly happens after RAB-05. This is a narrow chained edge case.
- RAB-15: recab has no `#[test]`, no `cfg(test)` and no `tests/` folder. `xtask check` runs only check and clippy (`check.rs:20-31`). The behavioural check is the VM scenario `other_root.rs`. The original claim that `daily-driver-audit.md:105` recorded 34 recab tests was wrong: it counts 34 commits.
- RAB-17 and RAB-19 (minor): the `error.rs` and `status.cpp` line citations were wrong; the substance holds.

**Details (blocker and high):**

- **RAB-01:** see B1.
- **RAB-02 Initramfs failure hangs.** `REQUIREMENTS.md:55-56`. `init_installed.template:28-36`: `fail()` reboots only when `rd.emergency=reboot` is on the command line (`recinit/src/live.rs:49-52`, template `:56`). recab's entries carry only `ro rootwait panic=10` (`entry.rs:17`). `other_root.rs:11-15` has to cut the power itself. `update.rs:382-387` installs exactly the kernel and initramfs that can fail here. *Impact:* a bad kernel or initramfs leaves an unattended or remote machine stuck until someone power-cycles it. *Fix:* the hook already exists, so add `rd.emergency=reboot` to trial (non-default) entries, or use systemd-boot boot counting (`-b+3`) with `recab started` renaming the entry on success.
- **RAB-03:** see the correction and OS-04. *Impact:* on disks with Windows or another Linux, the existing entry keeps winning; some firmware never scans the fallback path on internal disks; on a shared ESP another OS's fallback loader is replaced.
- **RAB-04 No licence for the GUI.** `git -C tools/gui ls-files` has no LICENSE or COPYING file. `desktop-apps.rhai:19-20` builds recab-gui into both images. Qt's LGPL obligations (relinking, notice) are not stated. *Fix:* add a licence and record the Qt notice in the images' licence bundle. Same root cause as REC-11 and RDS-02.

**Strengths:**

- Full inventory and capacity planning before writes. The entry is removed before the first write and written back last. The copy is verified by digest afterwards.
- Descriptor-relative, `O_NOFOLLOW`, `RESOLVE_IN_ROOT` file access.
- Durable loader.conf, then the EFI variable. Variables are written only when they change.
- Entries use `editor 0`, `panic=10`, and `nosuid,nodev` on the other root.
- The update boot archive check is strict.
- Stable error classes and exit codes. A clean stdout/stderr split.
- No AI calls. Stand-ins are compiled out. The app installs only on A/B images.
- A real end-to-end VM scenario exists.
- The GUI asks before every destructive action and shows the exact command.

**Not checked:**

- Nothing was built or run.
- Real UEFI firmware behaviour, Secure Boot and BIOS machines.
- Copy and compare duration on full roots.
- ESP permissions for `recab status` as a normal user.
- recupdate internals.
- desktop-apps CI.
- AcornOS OpenRC `recab-started` with efivarfs.
- GUI accessibility and translations.
- Interaction with Ginux and Recipe's re-apply after a copy.

### 3.6 recdirstat (disk usage app, tools/gui/disk)

**Verdict: Not ready.** The core design is sound:

- The scanner is read-only.
- It does not follow symlinks and does not cross filesystems.
- Hard links are counted once.
- The window deletes nothing.

But its one action, "Copy for agent", exists so that something else deletes what it lists, and that makes the mess rules safety-critical. An in-source CMake project is labelled "Build leftovers, safe to remove" and ticked by default. Stop cannot end a comparison running under pkexec. A kept comparison is never marked out of date when the other root is rewritten, which is the main case it exists for. A dead network mount makes the scan hang, and closing the window then waits forever. The repo has no licence and no CI. By its own README, the app has never run on a real desktop, against real lsblk, or against a real A/B recab.

| ID | Severity | Finding | Fix (short) | Verified |
|---|---|---|---|---|
| RDS-01 | high | Stop and closing the window cannot end a comparison that runs through pkexec | Stop through a privileged path (stdin pipe or helper) | confirmed |
| RDS-02 | high | desktop-apps repo has no CI and no licence file, yet binaries ship as "MIT OR Apache-2.0" | Licence files; CI building and running the disk story | confirmed |
| RDS-03 | high | Never run on a real desktop, against real lsblk, or against a real A/B recab compare | Run on hardware or a real A/B VM; record results | confirmed |
| RDS-04 | medium | An in-source CMake project is labelled "Build leftovers / safe to remove" as a whole, ticked by default and handed over as "safe to remove" | Require no CMakeLists.txt beside the cache; else "check first" | partly |
| RDS-05 | medium | A kept comparison is never marked out of date after the other root changes; only the booted slot is compared (`systems.cpp:477`, `window.cpp:495-499`) | Key on an other-root generation; else show "as of" | confirmed |
| RDS-06 | medium | Ships as a hand-pinned prebuilt with a fixed version 0.1 and no source commit; no signature | Embed git describe; generate pins; sign | partly |
| RDS-07 | medium | Scan has no timeout or Stop, stats mount points before the device check, and closing waits without limit (`scan.cpp:51-55`, `window.cpp:168-175`) | Skip mount points from mountinfo; Stop; bounded wait | confirmed |
| RDS-08 | low | "Check first" findings start ticked and go into the hand-over (each marked "check first") | Tick only sure findings by default | partly |
| RDS-09 | low | File names go into the agent hand-over unquoted, so a crafted name can inject instructions (`pages.cpp:420-431`) | Quote and escape every path | confirmed |
| RDS-10 | low | The disk page shows "0 B so far" for the whole scan (`window.cpp:79-85`) | Refresh from the tick | confirmed |
| RDS-11 | low | "Used" counts ext4 reserved blocks, about 5%, as used "outside the folders read" (`disk.cpp:163-164`, `:437-441`) | Use `f_bfree`; show reserved separately | confirmed |
| RDS-12 | low | Taking a picked place off the list leaves inner findings coloured as mess (`mess.cpp:197-209`, `window.cpp:352-358`) | Re-run rules for the subtree | confirmed |
| RDS-13 | low | No "read as administrator" path when `recab status` fails for the user (`window.cpp:474`) | Same fallback as the recab app | confirmed |
| RDS-14 | low | Kept comparison written without atomic replace; failures ignored (`window.cpp:600-610`) | QSaveFile and commit | confirmed |
| RDS-15 | low | A never-suggest file that does not parse is read as empty and then overwritten (`rules.cpp:18-37`) | Keep as `.bad` and tell the user | confirmed |
| RDS-16 | low | The map is mouse-only, almost nothing has accessible names, and no translations load | Keyboard and accessible map; names; translations | confirmed |
| RDS-17 | low | Three names: Recdirstat, disk-gui and disk; the desktop Comment mentions roots on single-root installs | One name; neutral Comment | confirmed |

**Corrections from verification (partly items):**

- RDS-04: An in-source CMake project (CMakeCache.txt in the source root) is labelled "Build leftovers / safe to remove" as a whole, source included (`scan.cpp:75-76`, `mess.cpp:143-146`, `add()` defaults `sure=true` at `mess.cpp:36-37`). It is ticked by default (`pages.cpp:258`) and handed to the agent as "Rules: safe to remove" (`pages.cpp:426`). The prompt asks the agent for a judgement, not a deletion (`pages.cpp:430`), and in-source builds are a minority layout, so this is medium rather than high. The verdict is still wrong and misleading.
- RDS-06: Recdirstat ships as a hand-pinned prebuilt tarball checked only by a SHA-256 in `rec-apps.rhai` (`:21-22`, `:51-64`). The binary reports a fixed version 0.1 (`main.cpp:17`, `CMakeLists.txt:2`) and records no source commit, and the pins are moved by hand. Integrity rests on the recipes repo's digest, which is a separate control point from the prebuilt releases, and the artifact has no signature.
- RDS-08: "Check first" findings start ticked and go into the hand-over by default. Each one is marked "Rules: check first" in the text (`pages.cpp:425-427`), but the default could be sure-only.
- RDS-01, RDS-03, RDS-14, RDS-15 (minor): several README and source line citations were off. The verifier re-located the content and it holds.

**Details (high):**

- **RDS-01 Stop under pkexec.** `window.cpp:34` makes pkexec the default helper, and `window.cpp:550-551` runs `pkexec recab compare --json --machine-events`. Stop calls `Run::stop` (`kit/run.cpp:70-73`, SIGTERM from the user), and `~Run` kills (`run.cpp:48-51`); both fail with EPERM against a uid-0 process. The Stop button disables after one press (`systems.cpp:576-579`), and the result is dropped (`window.cpp:577-578`). stdin is closed at once (`run.cpp:67`). The README says "Stop ends it". *Impact:* a root recab keeps reading both roots, with the other root mounted, for minutes after Stop or after the app is closed. *Fix:* have recab exit when a pipe closes and close it on Stop, or use a helper that can signal its root child; test with a privilege-dropping stand-in.
- **RDS-02 No CI, no licence.** See REC-11 and RAB-04. The stories (`--shots`) run only by hand. *Fix:* licence files and a CI job that builds with `-DLEVITATE_STORIES=ON` against Qt 6.5+ and runs the disk story offscreen in both A/B and single-root modes.
- **RDS-03 Never run for real.** `disk/README.md:27-33`, `:386-392`, `:408-410`; `docs/daily-driver-audit.md:44`. LVM, LUKS and btrfs layouts, and a failing lsblk, were never tried. "Check for updates" compiled only.

**Strengths:**

- Read-only scanner with `O_NOFOLLOW`, `AT_SYMLINK_NOFOLLOW`, one filesystem, hard links once and `st_blocks` sizes.
- Deletes nothing. Recipe folders cannot be handed over.
- `.local/share`, `.config` and `.var` are excluded from build rules.
- Rich text is HTML-escaped. Release links are limited to http/https.
- recab output is schema-checked.
- A/B detection is sound.
- Stories are compiled out of shipped builds. The Before page shows the exact command.

**Not checked:**

- Building or running it.
- Memory and time on very large homes.
- Stack depth of the recursive walk on musl.
- Whether `recab status` works unprivileged, and whether `recab compare` unmounts when interrupted.
- Whether the shipped prebuilt matches f525d5d.
- False positives under `/var/lib/recipe`.
- LUKS, LVM and btrfs in the lsblk table.
- The kit's other pages in full.
- Website screenshots against the real UI.

## 4. Cross-cutting findings

These came from the completeness critic, and each was checked by its own verifier. They affect both distributions as a whole rather than one product.

| ID | Severity | Finding | Fix (short) | Verified |
|---|---|---|---|---|
| X-01 | high | No support period, end-of-life date or plan for moving off Fedora 45 / Alpine 3.24 | Publish a support policy; `SUPPORT_END`; tested base-upgrade path | partly |
| X-02 | medium | No backup or snapshot of user data: `/home` lives on the shared STATE partition outside A/B protection, and no backup tool ships | Default backup tool; docs; snapshot hook | confirmed |
| X-03 | medium | The login screen (reclogin) has no screen reader support and English-only text, so blind users cannot reach the Orca-enabled desktop | Speech output or accessible fallback; message catalogs; font fallback | confirmed |
| X-04 | medium | Installer TUI, recsetup/recab/recupdate messages and the login screen have no translation support | One catalog mechanism for Rust and TS | confirmed |
| X-05 | medium | No input method framework: Chinese, Japanese and Korean users cannot type their language (CJK fonts do ship) | fcitx5 with CJK engines | confirmed |
| X-06 | medium | Device and UEFI firmware updates unreachable: fwupd has no front end and no refresh is enabled (`recipes/firmware-updates.rhai:22-23,40` is AcornOS-only) | fwupd-refresh on both OSes; surface in Updater; docs | confirmed |
| X-07 | medium | Printing is driverless-only: no gutenprint, foomatic or hplip; AcornOS also lacks ipp-usb (`recipes/printing.rhai:41-42`) | Add driver packages and ipp-usb | confirmed |
| X-08 | medium | Public docs say updates were never run and give no update procedure, which contradicts the 1.0 release notes | "Updating your system" page; fix status lines | partly |
| X-09 | low | No TRIM on SSDs: no fstrim timer or cron and no discard option, while A/B rewrites whole roots | fstrim.timer / weekly periodic job | confirmed |
| X-10 | low | Trademark clearance of "LevitateOS" and "AcornOS" never done (`docs/release-readiness.md:212`) | Basic trademark search; brand-use policy | confirmed |

**Corrections from verification (partly items):**

- X-01: There is no support period, end-of-life date or plan for moving off the base release. `SECURITY.md:5` gives no time frame. os-release has no `SUPPORT_END` (`distro/builder/src/pipeline/source.rs:44-53`, `profile/src/lib.rs:194-206`). No doc plans a move to Fedora 46 or Alpine 3.25. All locks pin Fedora 45 (`releases/45` and kojipkgs fc45 builds) and Alpine v3.24.
- X-08: The public docs still say updates are "written and have not been built or run yet" (`docs/content/src/content/04-architecture/03-atomic-updates.ts:57`, `05-rec-tooling/03-recab.ts:38`). That contradicts the 1.0 release notes (`levitateos-1.0.ts:24`). The only update guidance is a short paragraph ("Updating the System", `03-atomic-updates.ts:53-57`), with no step-by-step procedure, no recovery after an interruption and no rollback. There is no desktop page.

**Details (high):**

- **X-01 No support or EOL policy.** *Impact:* each base reaches end of life upstream, and Alpine 3.24's community repo is already frozen (ACO-04). Users get no date by which to move, and with no documented path to a new base, "the latest release" eventually cannot be produced. *Fix:* publish how long each release line gets fixes, what happens at the base's EOL, and the target time to patch; set `SUPPORT_END`; write and test the Fedora N to N+1 and Alpine 3.x to 3.y upgrade as a recab update.

**Recurring themes across products:**

- **Release cadence and freshness:** LEV-03, ACO-01, ACO-04, REC-08, X-01. Everything is frozen at the 1.0 lock, and nothing schedules a refresh.
- **Signing and trust roots:** B4/OS-01, OS-10, LEV-09, REC-01/02, REC-03/OS-11, RDS-06.
- **Mirroring and licences:** B3, B5, ACO-05, REC-07, REC-11/RAB-04/RDS-02, REC-19, REC-39.
- **Never run for real:** OS-08, OS-13, OS-14, ACO-11, REC-05, REC-10, RDS-03, REC-27, LEV-21.
- **pkexec runs that cannot be stopped:** REC-09, RDS-01, RAB-18.
- **Docs that claim more than was done:** ACO-07, X-08, ACO-17, LEV-16, OS-43, RAB-12.

## 5. Suggested order of work

The list is ordered by dependency, with blockers and cheap high-value fixes first. Items in the same step can be done in parallel.

1. **Protect the signing key (B4: OS-01, LEV-04).** Make an offline backup now, encrypt the key at rest, and generate a second offline key to ship in the next release. Every later release depends on this.
2. **Turn on private vulnerability reporting (OS-09).** It takes minutes.
3. **Correct the public claims (ACO-07, X-08, LEV-16, ACO-17, OS-43, LEV-20, ACO-19, LEV-21, RAB-12).** Remove the false AcornOS update claim, list the real limits, and disclose the daily update check.
4. **Small security fixes that need no design:** guest polkit ordering (LEV-02, ACO-08); guest off by default (LEV-10, OS-25); remove `BOOT_INJECT`, sshd and the serial profile from release media (LEV-18, OS-15, OS-34); slot-B validation (OS-03); absolute pkexec paths (OS-41, REC-38); sudoers rule made opt-in (REC-12, REC-34).
5. **Licence and source compliance, before any further release (B3, B5):** per-package licence files on AcornOS (ACO-02); source mirroring with hashes (OS-02, LEV-15, ACO-06); busybox from source; licence files in desktop-apps and recipes (REC-11, RAB-04, RDS-02); third-party notices (REC-19, REC-39).
6. **Project-controlled binary mirror (ACO-05, REC-07, REC-35)** plus a daily pin-liveness CI job (REC-43). This must come before the AcornOS rebase, so that the new pins do not rot too.
7. **Release pipeline hardening:** verify the signature against the committed key before publishing (OS-28); compare digests and require a higher serial (OS-27); record provenance and fail on a dirty tree (OS-29); add channel expiry, a revocation list and a compromise runbook (OS-10, LEV-09); add the Ed25519 check in CI and advisories (OS-30).
8. **Update-path correctness:** stop `recab update` when nothing is newer (OS-26, RAB-09); guard copy and update while booted != default (RAB-05); warn about pending edits in the other root (LEV-08); share the lock between recab and Recipe (RAB-08); free-space checks and cache cleanup (OS-31); report interrupted applies offline (OS-39).
9. **Prove updates:** add the AcornOS update scenario and run it on both install modes (OS-13). Run the Updater app (OS-14). Document live-ISO recovery for mutable installs (OS-12).
10. **Rebase AcornOS on Alpine v3.25 and publish AcornOS serial 2 (ACO-04, ACO-01).** Relock LevitateOS and publish 1.1 (LEV-03). Write the support and EOL policy and set `SUPPORT_END` (X-01). Then automate the cadence: scheduled relock, advisory and pin checks, and Firefox and kernel fast paths (REC-08).
11. **Per-machine state for A/B (B1: LEV-01, ACO-03, RAB-01, OS-23).** This is the largest design item. It needs a decision first, then recinit and recab changes and a scenario. Until it lands, consider making mutable the default.
12. **Boot robustness:** add `rd.emergency=reboot` to trial entries, or boot counting (RAB-02); register a `Boot####` entry and keep foreign fallback loaders (OS-04, RAB-03, OS-16); treat degraded boots and unhealthy other roots carefully (RAB-06, RAB-07, RAB-11); update systemd-boot (RAB-10); add the boot step to the installer app (OS-07); check the ESP in mutable mode (OS-22); check the medium against `release-set.json` (OS-20).
13. **Recipe supply chain:** sign the catalog index with rollback protection (REC-01, REC-02); sign the standalone packages (REC-03, OS-11); fix the tarball layout (REC-04); add a signed standalone update channel (REC-17); version install.sh with each release (REC-18); fix R14 (REC-06); record runtime verification on Fedora, Ubuntu and an image-based distro, then release (REC-05); add TOFU verification (REC-22) and source trust warnings (REC-23); compare versions by order (REC-24).
14. **GUI stop and correctness fixes:** a privileged cancel path for pkexec runs (REC-09, RDS-01, RAB-18); the recdirstat CMake rule and default ticks (RDS-04, RDS-08); stale comparisons (RDS-05); scan hangs (RDS-07); quoting in the hand-over (RDS-09); read timeouts (REC-37).
15. **Tests and CI:** a user-flow install scenario with reclogin login (OS-08); a logged-in session scenario (ACO-11); `cargo test` and non-root e2e on push (OS-17, REC-13); fast recab host tests (RAB-15); CI builds and stories for desktop-apps (RDS-02, REC-10); a nightly product build and boot (LEV-17).
16. **Hardware reach:** microcode (LEV-05, ACO-09, OS-24); swap/zram on both inits (LEV-12, ACO-12, OS-19); udev hwdb (ACO-13); full locales (LEV-13); A/B root sizing (LEV-14, ACO-16, OS-18); TRIM (X-09); fwupd refresh (X-06); printer drivers (X-07); a notice catch-up on AcornOS (ACO-14, OS-40); then **at least one real Intel and one real AMD laptop run per OS (ACO-11, RDS-03, REC-10)**.
17. **Encryption and Secure Boot (LEV-06, LEV-07, OS-05, OS-06, ACO-10)** and MAC hardening (LEV-11).
18. **Daily-driver completeness:** user data backup (X-02); daily apps (REC-21); NVIDIA (REC-26); Steam and codecs run on hardware (REC-27); Bluetooth audio and lock on suspend (ACO-15).
19. **Accessibility and languages:** login screen (X-03); installer (OS-36); translations (X-04, REC-25, RDS-16); input methods (X-05).
20. **Remaining low items** in each table, and trademark clearance (X-10).

## 6. How this audit was made

- Eight area auditors each covered one area: levitate-os, acorn-os, install-boot, update-release, recipe-engine, recipe-catalog, recab and recdirstat. Each looked through several lenses: security, correctness, data safety, hardware reach, release and supply chain, and UX and docs.
- One adversarial verifier per area re-read the cited code for every finding and returned **confirmed**, **partly** (with a corrected text where part of the claim was wrong), or **refuted**.
- A completeness critic looked for gaps across all areas and produced the cross-cutting findings. A separate verifier checked those.
- The audit was read-only. Nothing was built, booted or installed, and no VM or real hardware was used. A few read-only network checks were made: HEAD requests against Alpine mirror URLs, a fetch of the Alpine v3.24/v3.25 indexes, and read-only `gh api` / `gh release view` calls against the LevitateOS GitHub repositories.
- Every finding was verified. None is left **unverified**.
- Items marked **partly** are shown with the verifier's corrected text in each product's "Corrections" list. Where a partly item had no corrected text (LEV-07, LEV-11, LEV-18), the correction is taken from the verifier's reason.
- "Known before" means the problem was already recorded in the project's own docs (`docs/release-readiness.md`, `docs/daily-driver-audit.md`, `docs/backend-audit.md`, READMEs). About half of the findings were known before. The findings first raised by this audit include the guest polkit ordering, the `BOOT_INJECT` hook in release media, the slot-B wipe path, the false AcornOS update claim, the Alpine v3.24 community EOL, the missing udev hwdb and OpenRC swap, the unsigned catalog index, the pkexec Stop defect, the tarball read-only-`/usr` failure and the recdirstat CMake false positive.

## Appendix: refuted findings

No finding was refuted. Every area's verifier returned **confirmed** or **partly** for every finding, and the cross-cutting verifier did the same. The partly items, with their corrections, are listed in the "Corrections from verification" part of each product section.
