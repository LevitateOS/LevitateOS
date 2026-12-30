# AcornOS parity with LevitateOS

Status: **released as AcornOS 1.4 and AcornOCI 1.4 on 2026-12-30.** The release tests of `testing/gate.toml` (install, start, login, desktop, update) passed on the image, and the published download passed its own check (a cold fetch, both install modes). The table below is the audit of 2026-12-29, from before that image: "unbuilt" and "not run on AcornOS" there mean that no test of its own has looked at that row since.

Rules applied to every row:
1. **No KDE software on AcornOS.** No Plasma, no KDE apps, no KDE services, no new packages that pull in KDE Frameworks libraries (`kf6-*`).
2. **Do not copy something just because LevitateOS has it.** Every row is marked `done another way`, `done (unbuilt)`, `needed (build/upstream)`, or `left out, because ...`. A difference with a good reason is finished, not a gap.
3. **Our own programs (`tools/*`) and security must be fully equal**, including the explicit state tables in [`tools/recab/docs/states.md`](../tools/recab/docs/states.md) and [`tools/reclogin/docs/states.md`](../tools/reclogin/docs/states.md).
4. **Account for every addition** in §8 (what it is for, what it pulls in, and disk/size cost).
5. **Fixed decisions (do not change):** Firefox ESR stays; `support_end = "2027-07-01"` stays; UDP from port 3702 stays closed; crash recorder sends nothing out; suspend when idle on battery stays off on purpose.

> Existing AcornOS pins note: Alpine's `lxqt` / `lximage-qt` pull in a few small standalone Qt/KF6 libraries (`breeze-icons`, `karchive`, `kidletime`, `kimageformats`, `kwindowsystem`, `layer-shell-qt`, `libkscreen`, `solid-libs`) as upstream LXQt dependencies. This effort added **zero** KDE apps, services, or packages.

---

## 1. Base & Variant Contract

| Feature | LevitateOS | AcornOS | Verdict | What is missing | Really run |
| --- | --- | --- | --- | --- | --- |
| Variant identity & support end | Fedora 45, `support_end = "2027-07-01"`, dark green | Alpine v3.25, `support_end = "2027-07-01"`, dark brown | done another way | None (fixed decision). | Read `distro/variants/acorn/distro.toml`. |
| Init, libc, packages, privilege | systemd, glibc, rpm, sudo-rs | OpenRC, musl, apk, doas + sudo-rs (for AI marks & Recipe guard) | done another way | None by design. | Read `distro.toml` and `alpine-apk-package-effects.rhai`. |
| Kernel line & config | Latest stable (`7.3.x`), `_shared/kconfig` + `levitate/kconfig` | LTS (`6.18.x`), `_shared/kconfig` + `acorn/kconfig` (+ `CONFIG_I2C_CHARDEV=m`) | done (unbuilt) | Needs next AcornOS kernel build for `i2c-dev` (DDC/CI brightness). | Read kconfig files. |
| Kernel module compression | `CONFIG_MODULE_COMPRESS_ZSTD=y` (`kmod`) | Uncompressed modules (BusyBox `modprobe`) | left out, because BusyBox `modprobe` does not read `.ko.zst` and adding `kmod` requires a base relock/build; evaluate before a future relock. | Optional future footprint saving. | Read `acorn/kconfig` and `acorn/distro.toml`. |
| CPU microcode | `microcode_ctl`, early initramfs archive | `amd-ucode` + `intel-ucode`, early initramfs archive (`src/microcode.rs`) | done (unbuilt) | Added in `bd0960c2`; needs image build + boot. | Not built/run on AcornOS. |
| Hardware firmware | GPU (AMD/Intel/NVIDIA), WiFi, BT, SOF audio | Same, Alpine split packages (72 MB Marvell switch fw stripped) | done another way | None. | Not built/run on AcornOS. |
| udev hardware database (`hwdb.bin`) | Compiled in base (`rpm-effects.rhai`) | Compiled in base (`alpine-apk-package-effects.rhai:hardware_database`) and `root-effects.rhai` | done (unbuilt) | Needs image build + boot. | Not run on AcornOS. |
| CA trust bundle & local CAs | `update-ca-trust` + `p11-kit-trust` in base | `ca-certificates-bundle` in base; `ca-certificates` (`update-ca-certificates`) in desktop lock; `p11-kit-trust` in `firefox` | needed (relock) | Add `"ca-certificates"` (and optionally `"p11-kit-trust"`) to `acorn/distro.toml` base packages during the next AcornOS relock (not edited now to keep `acorn-apk-lock.rhai` consistent). | Not run. |
| Locales & keymaps | `glibc-all-langpacks`, `kbd` | `musl-locales` + `musl-locales-lang`, `kbd`, `kbd-legacy`, `kbd-openrc`; `LC_COLLATE=C` stripped from `20locale.sh`; `.map` & `.map.gz` accepted in `system-setup.sh` | done (unbuilt) | Needs image build + boot. | `sh -n` on `system-setup.sh` passed. |
| `/etc/fstab` & `/tmp` | systemd `tmp.mount` tmpfs | Obsolete `/dev/cdrom` and `/dev/usbdisk` removed from `etc/fstab` in `installed-system.rhai` | done (unbuilt) | `tmpfs /tmp` on mutable left out to avoid breaking large `/tmp` writes on small-RAM systems; `bootmisc` `wipe_tmp="YES"` cleans it at boot. | Not run on AcornOS. |
| Licence harvesting & cache | RPM `%license` files | `licence_files.rs` fixed: hashes real `lock_path(preseed_recipe(...))` files, writes `INDEX.txt` to `.artifacts/sources/<distro>/INDEX.txt`, frames cached records with `@@@ INDEX.txt\n` | needed (build-time) | 32 gaps in stale `.artifacts/sources/acorn/licences.json` await fresh source collection after Dec 26–27 locks; add any genuinely licence-less origins to `licence-files.toml` during next build. | `cargo check -p distro-builder` passed. |
| Core utilities | Rust `uutils` coreutils only | Rust `uutils` default + GNU coreutils retained (`mv` cross-fs setuid, `pinky`/`users`/`who`, `stdbuf`) | left out, because musl `uutils` still lacks those behaviours (`core-utilities.rhai`). | Upstream limitation. | Read `core-utilities.rhai`. |

---

## 2. Our Own Programs (`tools/*`)

| Feature | LevitateOS | AcornOS | Verdict | What is missing | Really run |
| --- | --- | --- | --- | --- | --- |
| `recab` explicit states | `docs/states.md` U1–U6, O1–O12 | Same `src/states.rs`, init-agnostic | done another way | None — exact same state table. | `cargo check -p recab` passed; not run on AcornOS. |
| `recab` OpenRC startup & shutdown | `recab-started.service` (`Conflicts=shutdown.target`) | `recab-started.openrc` trap marks inactive and exits `0`; `local_mount_missing()` resolves relative to `target.root` | done (unbuilt) | `openrc_failed()` misses failed non-runlevel dependency services (OpenRC clears `/run/openrc/failed/` on runlevel exit — inherent OpenRC limit unless queried live). | `cargo check -p recab` & `sh -n` passed; not run on AcornOS. |
| `recboot` & `rec-power` | `recboot-refresh.service` (`ConditionPathIsDirectory=/sys/firmware/efi`), systemd `shutdown` | `recboot-refresh.openrc` has `start_pre` EFI check & clean exit `0` trap; `rec-power` sleeps `delay_secs` after `fork()`/`setsid()` | done (unbuilt) | Needs image build + boot. | `cargo check -p recboot` & `sh -n` passed; not run on AcornOS. |
| `recupdate` | `recupdate-notice.timer`, `recupdate-after-update.service` | `recupdate-notice.periodic` backgrounds random sleep with `flock -n /run/recupdate-notice.lock`; `recupdate-after-update.openrc` logs via `logger` and guards `ionice` | done (unbuilt) | Needs image build + boot. | `cargo check -p recupdate` & `sh -n` passed; not run on AcornOS. |
| `recfirewall` | `recfirewall.service` (full systemd hardening, `Type=notify`) | `recfirewall.openrc` (`grep -alsF`, `sleep 0.02` poll) + `hold.rs` in-process seccomp/AF/namespace/personality hardening when not under systemd | done (unbuilt) | Verify `hold.rs` seccomp + `nft` on real OpenRC AcornOS boot. | `cargo check -p recfirewall` & `sh -n` passed; not run on AcornOS. |
| `recagent` commands & OpenRC backend | systemd units, `usermod`, `look.rs` upstream resolv fallback | `system::add_admin()` (`addgroup` on OpenRC); `walls.rs` `upstream_resolv()` fallback; `unit.rs` hides `/var/home` & `/home` in `without_rights()` and uses ro rootfs + fresh `/tmp` for `Rights::None` (`recmcp events`) | done (unbuilt) | Launcher daemon itself runs as root on OpenRC (no systemd unit sandbox; documented in `docs/ai-accounts.md`). Needs image build + `agent-mark` run. | `cargo check -p recagent` passed; not run on AcornOS. |
| `recagent` `.local` mDNS in `look` walls | Blocked (`RestrictNetworkInterfaces=~lo`, `IPAddressDeny=multicast`, no `AF_UNIX`) | Blocked (BPF drops `lo` + multicast, no `AF_UNIX`), with `upstream_resolv()` fallback for internet DNS if a loopback stub is used | done another way (known open point) | `.local` resolution itself stays blocked inside `look` by design for security; internet DNS now survives a loopback stub. | `cargo check -p recagent` passed; not run on AcornOS. |
| `recweb` | `recweb.service` + `recweb.socket` | `data/recweb.openrc` (`--idle-exit-secs 0`), `words::is_systemd()` & `service_command()`, init-aware offline banner/stop warning/logs copy/`PREFIXES`, updated `main.rs` & `README.md` | done (unbuilt) | Not in AcornOS default desktop set (by design). | `cargo check -p recweb` & `sh -n` passed; not run on AcornOS. |
| `recpart` | `statfs` | Switched `libc::statfs64` -> `libc::statfs` in `src/passphrase.rs` (removes musl LFS64 hazard) | done (unbuilt) | None. | `cargo check -p recpart` passed; not run on AcornOS. |
| `recstrap` / `recsetup` | `.map.gz` & `.map`, `kxkbrc` | `system-setup.sh` accepts both `.map.gz` and `.map` | done (unbuilt) | Needs image build + install run. | `sh -n` passed; not run on AcornOS. |
| `recinit`, `recuki`, `reciso`, `recguest` | Supported | Supported (init/libc-agnostic, `systemd-efistub`, `rec-power`, musl trust store) | done another way | None (minor host-only `dnf` hint in `reciso`/`recuki`). | Read sources. |
| `recipe` | `sudo`, `SYSTEM_ONLY` blocks systemd units | `ginux.rs` falls back to `doas` if `sudo` exists but refuses; `SYSTEM_ONLY` also blocks `etc/init.d/` and `share/wayland-sessions/` | done (unbuilt) | None. | `cargo check -p levitate-recipe` passed; not run on AcornOS. |
| `tools/gui` (Recipe, Recab, Updater, Recdirstat, Firewall) | Qt 6 glibc; `RecabClient` uses `systemctl`/`loginctl --no-ask-password reboot` | Qt 6 musl (8 MiB scanner stack fix); `UpdaterClient` now has `loginRebootProgram()`; `disk/src/systems.cpp` uses `doas` when `/etc/doas.conf` exists | done (unbuilt) | Needs full Qt6 build in AcornOS apps-build root. | `g++ -fsyntax-only` passed on `updater/src/client.cpp` and `disk/src/systems.cpp`. |
| `tools/tui` (`disk-plan`, `base-system`, `system-setup`, `boot-setup`) | Bun glibc | Bun musl; `system-setup` previews `C.UTF-8` cleanly via `en-US` Intl tag; `boot-setup` says `"every OS"` / `"service files"` | done (unbuilt) | Needs image build + install run. | `tsc --noEmit` passed for both apps. |
| `reclogin` explicit states & OpenRC/XLibre | `docs/states.md` S1–S9, A0–A8, H1–H7 | Same state machines; `guest.rs` sweeps `/var/lib/crashes` `*.txt` for user `60600`; `keyboard.rs` + `sandbox.rs` support `/usr/share/xkeyboard-config-2/rules/evdev.xml` fallback; `session.rs` loads unset `LANG`/`LC_*` from `/etc/locale.conf`; `reclogin-guest.acornos` adds `pam_loginuid.so` | done (unbuilt) | Landlock confirmed to skip missing paths (`sandbox.rs:367`). Needs musl prebuilt rebuild at next image build. | `cargo check -p reclogin` passed; not run on AcornOS. |
| `recmcp` | systemd, journald, sudo, `kde_*` tools | OpenRC, syslog `/var/log/messages`, doas + sudo-rs in mark, `kde_*` hidden; `README.md` updated to include AcornOS | done another way | Note: `grant.rs` writes `/etc/doas.d/` while `starter()` uses `sudo -n` in a mark. `recagent` refuses marks for non-`wheel` users, so this only triggers if someone leaves `wheel` while a mark runs — which is intentionally supposed to revoke root immediately (`docs/ai-accounts.md` §4). | Read sources. |

---

## 3. Installer & First Start

| Feature | LevitateOS | AcornOS | Verdict | What is missing | Really run |
| --- | --- | --- | --- | --- | --- |
| Disk partitioning & LUKS2 | `disk-plan` + `recpart` + `recinit` | Same (`cryptsetup`, `e2fsprogs-extra`, `ntfs-3g-progs`) | done another way | None (`recpart` `statfs` fixed). | Not run on AcornOS 1.2. |
| Base & desktop install | `base-system` + `recstrap` | Same | done another way | None. | Not run on AcornOS 1.2. |
| System setup (users, locale, keymap, autologin, guest) | `system-setup` + `recsetup` | Same (BusyBox `adduser`/`deluser`, `doas`, `/etc/reclogin.conf`) | done (unbuilt) | `.map` keymap and `C.UTF-8` preview fixed. | Not run on AcornOS 1.2. |
| Boot setup & A/B verification | `boot-setup` + `recsetup --boot ab` | Same (`--init openrc`) | done (unbuilt) | Wording updated. | Not run on AcornOS 1.2. |
| First boot desktop groups & services | `DESKTOP_SESSION_GROUPS`, systemd units | Same groups, OpenRC runlevels | done another way | Verify `power-profiles-daemon` and `fwupd` D-Bus activation on booted AcornOS. | Not run on AcornOS 1.2. |

---

## 4. Desktop & Catalog Recipes (NO KDE on AcornOS)

| Feature | LevitateOS | AcornOS | Verdict | What is missing | Really run |
| --- | --- | --- | --- | --- | --- |
| Desktop environment | Plasma 6 (Wayland) | LXQt (XLibre / X11) + Openbox + `picom` | done another way | None by design. | Not run on AcornOS 1.2. |
| Display server | Xwayland | XLibre 25.1 prebuilt (`recipes/xlibre.rhai`) | done another way | None (current as of 2026-12-27). | Not run on AcornOS 1.2. |
| Login screen (`login-screen.rhai`) | `login-screen-b77a22bfea21c698` (2026-12-28) | `login-screen-852b1799d5bf2c6e` (2026-12-27, no `reclogin-page`) | needed (build-time) | Rebuild/publish musl `login-screen` prebuilt at next AcornOS image build, then move `reclogin-page` + `page.{html,css}` to `PLACED`. | Not run. |
| Desktop apps (`rec-apps.rhai`) | `desktop-apps-5e3aae940d47492f` (2026-12-28) | `desktop-apps-d8697d6c33db8627` (2026-12-27) | needed (build-time) | Rebuild/publish musl `desktop-apps` prebuilt at next AcornOS image build. | Not run. |
| Bluetooth | `bluez`, `bluedevil`, `mpris-proxy.service` | `bluez`, `blueman`, `pipewire-spa-bluez`, `bluez-obexd`, OpenRC `bluetooth`, `/etc/xdg/autostart/mpris-proxy.desktop` | done (unbuilt) | Needs image build + Bluetooth headset test. | Not run. |
| Sound | PipeWire + WirePlumber, `rtkit` | PipeWire + WirePlumber (`rec-audio-session`), `rtkit` enabled in OpenRC if init script exists | done (unbuilt) | Needs image build + audio test. | Not run. |
| Printing (network & CUPS) | `cups`, `cups-filters`, `avahi`, `nss-mdns`, `print-manager` | `cups`, `cups-filters`, `avahi`, `system-config-printer` | done another way (known open point) | musl has no NSS (`nss-mdns`); CUPS discovers printers via Avahi D-Bus. `http://printer.local` in browsers/CLI fails. | Not run. |
| Printing (USB driverless) | `ipp-usb` | Not packaged in Alpine v3.25 | left out, because Alpine v3.25 has no `ipp-usb` package (known open point). | Upstream Alpine gap. | Not run. |
| Scanning | `sane-backends`, `skanlite` | `sane-backends`, `sane-airscan`, `simple-scan` (+ `configure()` commenting out `epsonds.conf` `net autodiscovery`) | done (unbuilt) | Needs image build + scan test. | Not run. |
| Screen lock | `kscreenlocker` (`lockscreen.rhai`) | `xscreensaver` styled dark brown + `lock_command` + `power_actions_after_lock_delay=1000` + `4755` `xscreensaver-auth` + `etc/pam.d/xscreensaver` guard | done (unbuilt) | Blank background instead of photo (XScreenSaver limit). | Not run. |
| Notifications | Plasma notifications, `libnotify` | `lxqt-notificationd`, `libnotify` (in `desktop-libs`) | done another way | Confirm `lxqt-notificationd` autostarts on booted AcornOS. | Not run. |
| Power & hibernation | PowerDevil, `upower`, `power-profiles-daemon`, no hibernation | `lxqt-powermanagement`, `upower`, `power-profiles-daemon`, no hibernation, idle battery suspend intentionally off | done another way | Check `power-profiles-daemon` D-Bus activation on OpenRC. Battery charge thresholds: left out, because LXQt has no UI for them and no small daemon is worth adding for one laptop setting. | Not run. |
| Screen sharing & portals | `xdg-desktop-portal-kde` (Wayland ScreenCast) | `xdg-desktop-portal` + `xdg-desktop-portal-lxqt` (`FileChooser`) | left out, because XLibre/X11 browsers capture screens directly over X11, libadwaita reads `90_acornos.gschema.override`, and adding `xdg-desktop-portal-gtk` is not needed for X11 screen sharing. | Revisit if an X11 app requires portal `Settings`/`ScreenCast`. | Not run. |
| Accessibility | Orca, `speech-dispatcher`, `espeak-ng` | Orca, `speech-dispatcher`, `espeak-ng`, `onboard`, `Meta+Alt+S` shortcut | done another way | High-contrast/large-text/speech on `reclogin` is not implemented yet on either OS. | Not run. |
| Languages (OS / LXQt / Qt / GTK) | 13 glibc packs | `musl-locales` + `lang` + `qt6-qttranslations` + `reclogind` `/etc/locale.conf` loader | done (unbuilt) | `musl-locales` covers fewer locales than glibc. | Not run. |
| Languages (Firefox ESR & LibreOffice) | Fedora langpacks / OnlyOffice | Firefox ESR has no langpacks in `firefox.pins`; LibreOffice has `en_us` only | left out (known open point), because pinning dozens of `-l10n`/`-lang` APKs bloats the base/parts until optional per-language packs exist. | Known open point. | Not run. |
| File types (`mimeapps.list`) | Plasma defaults | Browser/PDF: `firefox-esr`, files: `pcmanfm-qt`, image: `lximage-qt`, archive: `lxqt-archiver`, text: `mousepad` | done another way | None. | Not run. |
| Themes & branding | Breeze + LevitateOS palettes | Custom `AcornOS` Openbox `themerc`, selectable `/usr/share/lxqt/palettes/AcornOS*`, custom `acornos-{dark,light}` LXQt themes with `wallpaper.cfg` and QSS overrides (`recipes/lxqt.rhai`) | done (unbuilt) | Needs image build + visual check of copied LXQt theme QSS selectors. | Not run. |
| Panel Recipe launcher | Recipe pinned on panel & Kickoff favourites | `panel.conf` `[quicklaunch]` pins `org.levitateos.recipe.desktop`, `pcmanfm-qt.desktop`, `org.mozilla.firefox-esr.desktop` | done (unbuilt) | Needs image build + visual check. | Not run. |
| Start button icon (mode-aware) | Fixed ink/paper SVG | Fixed paper SVG | left out, because AcornOS starts dark and switching modes is rare; symbolic SVG needs an identity mark decision. | Minor polish. | Not run. |
| Firmware updates (`fwupd`) | `fwupd` (transitive, no timer) | `fwupd` + `fwupd-openrc` + `fwupd-polkit` in `firmware-updates` | done another way | D-Bus activated (left out of boot runlevel to keep idle RAM low); verify D-Bus activation on booted AcornOS. | Not run. |
| Thunderbolt (`bolt`) | `bolt` + `plasma-thunderbolt` GUI | `bolt` + OpenRC service (`boltctl` CLI) | done another way | No KDE settings module (CLI `boltctl` covers it; no Plasma/KF6). | Not run. |
| Screenshot / recording | Spectacle (images + video) | Screengrab (images) | left out, because no small musl-native LXQt recorder is needed in the default image. | Minor difference. | Not run. |
| Default app equivalents | Konsole, Dolphin, KWrite, Ark, KCalc, Plasma System Monitor, Skanlite, drkonqi, Firefox | QTerminal, PCManFM-Qt, Mousepad, LXQt-Archiver (+7zip/unzip), Qalculate-Qt, qps + Resources, Simple Scan, crash-record, Firefox ESR + LXImage-Qt | done another way | None. | Not run. |
| Office / media / image / CLI / dev recipes | `onlyoffice`, `haruna`, `gwenview`, `codecs`, 27 shared recipes | `libreoffice`, `mpv`, `lximage-qt`, Alpine codecs built in, same 27 shared recipes | done another way | None. | Not run. |
| `chrome`, `spotify`, `steam`, `lib32` | glibc / proprietary | Not offered on musl | left out, because upstream ships glibc-only proprietary binaries (and `product-handoff.md` §2.5 forbids glibc shims for Steam). | Upstream impossible on musl. | Read recipes. |
| `pi` | glibc Bun binary | Not offered on musl | left out, because upstream publishes glibc-only release tarball today (revisit if upstream publishes `linux-x64-musl`). | Upstream-blocked today. | Read `recipes/pi.rhai`. |
| `antigravity` / `desktop-runtime` | Carried glibc Electron app | Not offered on musl | left out, because its 272 MiB `language_server` is not rewritten by `carry_libraries` (Ginux 256 MiB limit) and carried-glibc shims are not wanted on AcornOS. | Upstream/architectural limit. | Read `recipes/antigravity.rhai`. |
| `web-console` (`recweb`) | Not in desktop set | Not in desktop set (EmberOS only) | left out, because desktops do not ship the server web console (OpenRC support fixed in `tools/recweb`). | By design. | Read `recipes/web-console.rhai`. |

---

## 5. Security

| Feature | LevitateOS | AcornOS | Verdict | What is missing | Really run |
| --- | --- | --- | --- | --- | --- |
| Kernel hardening & kconfig | `_shared/kconfig` + `KMALLOC_PARTITION_CACHES` | `_shared/kconfig` + `RANDOM_KMALLOC_CACHES` | done another way | None. | Read kconfig. |
| Kernel sysctl (`50-default.conf`) | `pid_max=4194304`, `rp_filter=2`, `promote_secondaries=1`, `ping_group_range=0 2147483647`, `sysrq=16`, `kptr_restrict=1`, `protected_fifos/regular=1` | Same (`installed-system.rhai:openrc_parity`) | done (unbuilt) | Needs image build + boot. | Not run. |
| Firewall (`recfirewall`) | `recfirewall` (locked, SSH open, mDNS in, WS-Discovery 3702 closed) | Same binary + `hold.rs` in-process seccomp/AF/namespace/personality hardening on OpenRC | done (unbuilt) | Needs image build + `firewall` scenario. | `cargo check -p recfirewall` passed. |
| Accounts, `doas` & `sudo-rs` | `sudo-rs` (`04111`), `%wheel` | `doas` (`04755`) + `sudo-rs` (`04111`, `/etc/sudoers` `0440`) | done (unbuilt) | Alpine's `doas` lacks PAM so it bypasses `pam_faillock` (upstream limit). | Not run. |
| PAM stacks (`faillock`, `pwquality`, `loginuid`, `keyinit`, fail-closed `other`) | All enabled, `yescrypt` | `faillock`, `pwquality`, `loginuid`, `pam_keyinit` on `login`/`sshd`, explicit `etc/pam.d/passwd` & `xscreensaver`, fail-closed `etc/pam.d/other`, `sha512` (musl `crypt_r` lacks `yescrypt`) | done (unbuilt) | Verify no packaged Alpine tool relies on fail-open `/usr/lib/pam.d/other` during next boot. | Not run. |
| Agent walls & service sandboxing | `recagent` systemd units + `look.rs` | `recagent` `walls.rs` + tightened `without_rights()` (`/home` hidden) & `as_account_isolated()` (ro rootfs + fresh `/tmp`) + `recfirewall hold` seccomp | done (unbuilt) | Launcher daemon itself runs as root on OpenRC (`docs/ai-accounts.md`). | `cargo check -p recagent` passed. |
| Polkit directory | `/etc/polkit-1/rules.d` (`0750 root:polkitd`) | Pre-created `0750 root:polkitd` in `alpine-apk-package-effects.rhai` | done (unbuilt) | Needs image build + boot. | Not run. |
| Audit rules & `/run/audit` | `auditd` + rules + `/run/audit` (`0700`) | `auditd` + OpenRC rules (`/etc/gshadow` watch removed) + `/run/audit` `0700 root:root` in `recipe-system-setup` | done (unbuilt) | `augenrules` left out because Alpine does not ship it and rules compile at build time. | Not run. |
| Setuid/setgid surface | No `bbsuid`, non-setuid `ping` | `bbsuid` (crontab/traceroute/vlock), setuid `ping` | left out, because Alpine's base packages supply them (`ping_group_range` fix added anyway). | Minor surface difference. | Audited all base APKs. |
| Signature checks | SHA-256 + GPG + signed release channel | SHA-256 + RSA APK signature check at install + signed release channel | done another way | Equal or stricter. | Read builder recipes. |
| Crash records & `pstore` | `systemd-coredump` / `drkonqi`, sends nothing out | `crash-record` (`/var/lib/crashes`, 14d/1 GiB, sends nothing out), `pstore-save` (`after udev-trigger`, `modprobe -q efi_pstore`) | done (unbuilt) | Needs image build + boot. | Not run. |

---

## 6. Speed & Footprint

| Feature | LevitateOS | AcornOS | Verdict | What is missing | Really run |
| --- | --- | --- | --- | --- | --- |
| Boot parallelism & logger | systemd parallel + journald | `rc_parallel="YES"`, `rc_logger="YES"`, `rc_ulimit="-Hn 524288"` | done another way | None. | Read `installed-system.rhai`. |
| Login shell speed (`bash -lc`) | Optimized in `rpm-effects.rhai` | `login_shells()` guards `etc/profile.d/debuginfod.sh` with `[ -d /etc/debuginfod ] \|\| return 0` (saves 6 subprocess forks per `bash -lc`) | done (unbuilt) | Needs image build + timing check. | Not run. |
| Shutdown speed (`killprocs`) | Immediate SIGTERM then stop | `kill_delay=1` (saves 2 s on every reboot vs `kill_delay=2`, since OpenRC sleeps twice) | done (unbuilt) | Needs image build + reboot timing. | Not run. |
| `backlight-state` boot ordering | `systemd-backlight` | `after udev-trigger` (replaces dead `after udev-settle`) | done (unbuilt) | Needs image build + boot. | Not run. |
| `recfirewall` boot wait | `Type=notify` | `sleep 0.02` poll in `start_post` (down from `0.1`) | done (unbuilt) | Needs image build + boot. | `sh -n` passed. |
| `recupdate` hourly cron | systemd timer | Detached background subshell with `flock -n /run/recupdate-notice.lock` (never blocks `run-parts`) | done (unbuilt) | Needs image build + cron run. | `sh -n` passed. |
| Eager `getty.tty2..6` | 1 eager (`tty1`), rest on demand | 6 eager `supervise-daemon` + `getty` pairs | left out, because OpenRC/elogind does not auto-spawn gettys on VT switch. | Keep documented. | Read `installed-system.rhai`. |
| Eager `polkit` daemon | D-Bus activated | Enabled in `default` runlevel | left out until tested on booted AcornOS. | Verify on next image. | Read `installed-system.rhai`. |
| Zram swap | zstd zram `min(RAM, 8 GiB)` prio 100 | Same (`zram-swap` OpenRC service) | done another way | None. | Read `installed-system.rhai`. |
| Python `.pyc` | Fixed in `2a8a584` | Already PEP 552 checked-hash in Alpine | done another way | None. | Verified in APK. |
| Licence harvest build cache | Not needed (RPMs) | Fixed cache key + `.artifacts/sources/<distro>/INDEX.txt` | done (unbuilt) | Needs next AcornOS build to populate cache. | `cargo check -p distro-builder` passed. |

---

## 7. Testing & Documentation (excluding `docs/website/`)

| Feature | LevitateOS | AcornOS | Verdict | What is missing | Really run |
| --- | --- | --- | --- | --- | --- |
| `testing/gate.toml` | All cells | All cells except `update` and `firewall-update` (await public 1.2 release); stale line 117 comment updated | done another way | Re-enable `update` cells after AcornOS 1.2 publishes. | Read `testing/gate.toml`. |
| `testing/install-tests` `runtime.sh` | Checks `visudo -c` and all `recagent` pieces | Now checks `visudo -c` and all `recagent` pieces on OpenRC too (skipping only `sudo-session`) | done (unbuilt) | Needs AcornOS VM run on infra. | `sh -n` passed. |
| `testing/install-tests` MCP scenarios | Derived from `variant.id` & `host.root(...)` | Same; `"apk add"` added to `recmcp_agent.rs` forbidden list | done (unbuilt) | Needs AcornOS VM run on infra. | `cargo check -p install-tests` passed. |
| `testing/install-tests` `session.sh` | `secret-tool` on Plasma | `secret-tool` (`gnome-keyring` / `org.freedesktop.secrets`) on LXQt | done (unbuilt) | Needs AcornOS desktop VM run on infra. | `sh -n` passed. |
| `testing/install-tests` `machine_state.rs` | Checks persistent journal | Checks `/var/log/messages` exists & is non-empty on OpenRC | done (unbuilt) | Needs AcornOS VM run on infra. | `cargo check -p install-tests` passed. |
| `testing/hardware/checklist.md` & `testing/recfirewall/README.md` | Current | Removed stale `ACO-15`; added `doas` beside `sudo` | done | None. | Read files. |
| `README.md`, `tools/recmcp/README.md`, `docs/content/`, `docs/` | Current | Updated `README.md`, `tools/recmcp/README.md`, `docs/content/` (`04-variants.ts`, `14-recsetup.ts`, `01-rec-tooling-overview.ts`, `01-faq.ts`, `02-installation.ts`, `07-post-installation.ts`), `docs/{desktop-todo,desktop-theming,support-policy,reclogin,reclogin-guest,ai-accounts}.md` | done | `docs/release-engineering.md` and `docs/release-runbook.md` skipped because another agent had uncommitted edits in them (their stale `alpine3.24` examples remain to clean up after that agent commits). | `docs/content` `tsc --noEmit` passed. |

---

## 8. Additions Log

Every addition made during this effort — zero new packages added!

| Addition | Purpose | Pulls in | Size cost |
| --- | --- | --- | --- |
| `tools/recweb/data/recweb.openrc` | OpenRC service script for `recweb` (`--idle-exit-secs 0`, `logger`) | Nothing | ~0.7 KB |
| `tools/recfirewall/src/hold.rs` `harden_in_process()` | Seccomp/AF/namespace/personality hardening on OpenRC matching `recfirewall.service` | Nothing (`libc`) | ~2 KB binary |
| `tools/recagent/src/walls.rs` `upstream_resolv()` | Keeps internet DNS working inside `look` if a loopback DNS stub is configured | Nothing | ~1 KB binary |
| `tools/recagent/src/unit.rs` `/home` hiding & `as_account_isolated()` | Brings `recmcp tell` and `recmcp events` OpenRC isolation closer to systemd | Nothing | ~1 KB binary |
| `recipes/lxqt.rhai` `AcornOS` Openbox `themerc` | Eliminates `Onyx`'s bright-grey inactive titlebars in dark mode | Nothing | ~3 KB |
| `recipes/lxqt.rhai` `/usr/share/lxqt/palettes/AcornOS*` | Selectable Qt palettes in LXQt Appearance settings | Nothing | ~1 KB |
| `recipes/lxqt.rhai` `acornos-{dark,light}` LXQt themes | Branded LXQt theme copies with `wallpaper.cfg` and QSS palette overrides | Copies existing `dark`/`light` theme dirs (~100 KB total) | ~100 KB |
| `recipes/lxqt.rhai` `[quicklaunch]` pinning | Pins Recipe, PCManFM-Qt, and Firefox ESR on the default panel | Nothing | ~0.3 KB |
| `recipes/lxqt.rhai` `etc/pam.d/xscreensaver` guard | Ensures locking down `/etc/pam.d/other` cannot break screen unlock | Nothing | ~0.1 KB |
| `recipes/bluetooth.rhai` `mpris-proxy.desktop` | Enables Bluetooth headset/car media buttons on LXQt | Nothing (`mpris-proxy` already in lock) | ~0.2 KB |
| `recipes/simple-scan.rhai` `configure()` | Comments out `epsonds.conf` `net autodiscovery` (matches `skanlite.rhai`) | Nothing | 0 B |
| `recipes/audio.rhai` OpenRC `rtkit` enable | Ensures PipeWire gets real-time priority without relying on D-Bus activation | Nothing (`rtkit-openrc` already in pins) | ~0.1 KB |
| `alpine-apk-package-effects.rhai` `hardware_database()` | Compiles `usr/lib/udev/hwdb.bin` into the base image and live ISO | Nothing (`eudev-hwids` already in base) | ~1.5 MB uncompressed (already generated after Recipe install) |
| `alpine-apk-package-effects.rhai` `login_shells()` | Guards `debuginfod.sh` (saves 6 forks/`bash -lc`) & strips `LC_COLLATE=C` | Nothing | ~0.1 KB |
| `alpine-apk-package-effects.rhai` `etc/pam.d/passwd`, fail-closed `other`, `pam_keyinit`, `etc/polkit-1/rules.d` | Closes fail-open PAM fallback, isolates session keyrings, matches polkit dir perms | Nothing | ~0.5 KB |
| `installed-system.rhai` sysctl keys + `modprobe efi_pstore` + `/run/audit` `0700` | Matches systemd `pid_max`, loose `rp_filter`, `ping_group_range`, `pstore-save`, audit dir perms | Nothing | ~0.5 KB |
| `distro/variants/acorn/kconfig` `CONFIG_I2C_CHARDEV=m` | Enables `/dev/i2c-*` for DDC/CI external monitor brightness (matches `levitate/kconfig`) | Nothing | ~15 KB kernel module |
