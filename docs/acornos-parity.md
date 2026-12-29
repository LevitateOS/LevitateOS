# AcornOS parity with LevitateOS

Status: **in progress** (2026-12-29). Source-level audit and code work only — no AcornOS image, ISO, kernel, or package build has been run for this effort.

Rules applied to every row:
1. **No KDE software on AcornOS.** No Plasma, no KDE apps, no KDE services, no packages that pull in KDE Frameworks libraries (`kf6-*`).
2. **Do not copy something just because LevitateOS has it.** Every row is marked `needed`, `done another way`, or `left out, because ...`. A difference with a good reason is finished, not a gap.
3. **Our own programs (`tools/*`) and security must be fully equal**, including the explicit state tables in [`tools/recab/docs/states.md`](../tools/recab/docs/states.md) and [`tools/reclogin/docs/states.md`](../tools/reclogin/docs/states.md).
4. **Account for every addition** in §8 (what it is for, what it pulls in, and disk/size cost).
5. **Fixed decisions (do not change):** Firefox ESR stays; `support_end = "2027-07-01"` stays; UDP from port 3702 stays closed; crash recorder sends nothing out; suspend when idle on battery stays off on purpose.

> Existing AcornOS base pins note: Alpine's `lxqt` / `lximage-qt` pull in a few small standalone Qt/KF6 libraries (`breeze-icons`, `karchive`, `kidletime`, `kimageformats`, `kwindowsystem`, `layer-shell-qt`, `libkscreen`, `solid-libs`) as upstream LXQt dependencies. We add **no** new KDE apps, services, or Frameworks libraries.

---

## 1. Base & Variant Contract

| Feature | LevitateOS | AcornOS | Verdict | What is missing | Really run |
| --- | --- | --- | --- | --- | --- |
| Variant identity & support end | Fedora 45, `support_end = "2027-07-01"`, dark green | Alpine v3.25, `support_end = "2027-07-01"`, dark brown | done another way | None (fixed decision). | Read in `distro/variants/acorn/distro.toml`. |
| Init, libc, packages, privilege | systemd, glibc, rpm, sudo-rs | OpenRC, musl, apk, doas + sudo-rs (for AI marks & Recipe guard) | done another way | None by design. | Read in `distro.toml` and `alpine-apk-package-effects.rhai`. |
| Kernel line & config | Latest stable (`7.3.x`), `_shared/kconfig` + `levitate/kconfig` | LTS (`6.18.x`), `_shared/kconfig` + `acorn/kconfig` | done another way | Missing `CONFIG_I2C_CHARDEV=m` (needed for DDC/CI external monitor brightness). | Read kconfig files. |
| Kernel module compression | `CONFIG_MODULE_COMPRESS_ZSTD=y` (`kmod`) | Uncompressed modules (BusyBox `modprobe`) | left out, because BusyBox `modprobe` does not read `.ko.zst` and adding `kmod` changes base packages without an immediate relock/build; evaluate before next relock. | Optional future footprint saving. | Read `acorn/kconfig` and `acorn/distro.toml`. |
| CPU microcode | `microcode_ctl`, early initramfs archive | `amd-ucode` + `intel-ucode`, early initramfs archive (`src/microcode.rs`) | done another way | None in source (added in `bd0960c2`). | Not built/run on AcornOS. |
| Hardware firmware | GPU (AMD/Intel/NVIDIA), WiFi, BT, SOF audio | Same, Alpine split packages (72 MB Marvell switch fw stripped) | done another way | None. | Not built/run on AcornOS. |
| udev hardware database (`hwdb.bin`) | Compiled in base (`rpm-effects.rhai`) | Only compiled in `root-effects.rhai` (after Recipe system install) | needed | Compile `usr/lib/udev/hwdb.bin` in `alpine-apk-package-effects.rhai` so base and live ISO have it. | Not run. |
| CA trust bundle & local CAs | `update-ca-trust` + `p11-kit-trust` in base | `ca-certificates-bundle` in base; `ca-certificates` (`update-ca-certificates`) only in desktop lock; `p11-kit-trust` only in `firefox` | needed | Move `ca-certificates` into base (if relock not required; else note for next relock) so `/etc/ca-certificates/local/` works on base-only systems. | Not run. |
| Locales & keymaps | `glibc-all-langpacks`, `kbd` | `musl-locales` + `musl-locales-lang`, `kbd` + `kbd-legacy` + `kbd-openrc` | done another way | `etc/profile.d/20locale.sh` forces `LC_COLLATE=C`; `system-setup.sh` rejects uncompressed `.map` keymaps that `recsetup` lists. | Not run. |
| `/etc/fstab` & `/tmp` | systemd `tmp.mount` tmpfs on both A/B and mutable | Stale Alpine `/dev/cdrom` and `/dev/usbdisk` in `/etc/fstab`; no `tmpfs /tmp` on mutable | needed | Clean stale entries from `/etc/fstab` and consider `tmpfs /tmp` on mutable installs. | Not run. |
| Licence harvesting & cache | RPM `%license` files | `distro/builder/src/licence_files.rs` + `distro/variants/acorn/licence-files.toml` | needed | Two bugs in `licence_files.rs`: cache key hashes nonexistent `*-lock.toml`, and `INDEX.txt` is never written to cache dir (nor framed with `@@@ INDEX.txt`). 32 gaps in stale `.artifacts/sources/acorn/licences.json` await fresh source collection after Dec 26–27 locks. | Read `licence_files.rs`. |
| Core utilities | Rust `uutils` coreutils only (GNU dropped) | Rust `uutils` default + GNU coreutils retained (`mv` cross-fs setuid, `pinky`/`users`/`who`, `stdbuf`) | left out, because musl `uutils` still lacks those behaviours (`core-utilities.rhai`). | Documented upstream limitation. | Read `core-utilities.rhai`. |

---

## 2. Our Own Programs (`tools/*`)

| Feature | LevitateOS | AcornOS | Verdict | What is missing | Really run |
| --- | --- | --- | --- | --- | --- |
| `recab` explicit states | `docs/states.md` U1–U6, O1–O12 | Same `src/states.rs`, init-agnostic | done another way | None — exact same state table. | Read `src/states.rs` and `docs/states.md`. |
| `recab` OpenRC startup & shutdown | `recab-started.service` (`Conflicts=shutdown.target`) | `recab-started.openrc`, `openrc_failed()`, `local_mount_missing()` | needed | `recab-started.openrc:24` trap exits `1` on shutdown; `openrc_failed()` misses failed non-runlevel dependency services; `local_mount_missing()` canonicalizes against host `/`. | Not run on AcornOS. |
| `recboot` & `rec-power` | `recboot-refresh.service` (`ConditionPathIsDirectory=/sys/firmware/efi`), systemd `shutdown` | `recboot-refresh.openrc`, `rec-power` | needed | `recboot-refresh.openrc` trap exits `1` on stop/shutdown and lacks early `/sys/firmware/efi` check; `rec-power` sleeps `delay_secs` before `fork()` so `shutdown +5` blocks the terminal. | Not run on AcornOS. |
| `recupdate` | `recupdate-notice.timer`, `recupdate-after-update.service` (journald) | `recupdate-notice.periodic` (hourly cron), `recupdate-after-update.openrc` | needed | `recupdate-notice.periodic` blocks `run-parts` with synchronous 0–10 min `sleep`; `recupdate-after-update.openrc` writes unrotated `/var/log/recupdate-after-update.log` instead of `logger` and assumes `ionice`. | Not run on AcornOS. |
| `recfirewall` | `recfirewall.service` (full systemd hardening, `Type=notify`) | `recfirewall.openrc` (caps dropped, `no_new_privs`) | needed | `grep -lsF` NUL-unsafe under BusyBox `grep`; `sleep 0.1` polling adds boot latency; lacks seccomp/AF hardening inside `hold.rs` matching `recfirewall.service`. | `testing/recfirewall` tests OpenRC `start_post` in netns (not rerun yet). |
| `recagent` commands & OpenRC backend | systemd units, `usermod`, `look.rs` upstream resolv fallback | `recagent.openrc`, `unit.rs`, `walls.rs`, `openrc.rs`, `sudo-rs` | needed | Hardcoded `usermod -aG wheel` in `launch.rs:84` and `watch.rs:534` (Alpine has `addgroup`); `walls.rs` lacks upstream resolv fallback if a loopback DNS stub is used (`.local` known open point); `recmcp events`/`tell` OpenRC sandboxing weaker than systemd (`Rights::None` lacks ro rootfs/private tmp; `Rights::Files` can read `/home`). | Not run on AcornOS. |
| `recagent` `.local` mDNS in `look` walls | Blocked (`RestrictNetworkInterfaces=~lo`, `IPAddressDeny=multicast`, no `AF_UNIX`) | Blocked (BPF drops `lo` + multicast, no `AF_UNIX`) | needed (partial) | Keep `lo` and multicast blocked for security; add upstream `resolv.conf` fallback in `walls.rs` so internet DNS still works when a local stub is configured. `.local` resolution itself stays blocked inside `look` by design. | Read `look.rs` and `walls.rs`. |
| `recweb` | `recweb.service` + `recweb.socket` (on-demand), systemd/journald UI | No `recweb.openrc`; UI hardcodes `systemctl`, socket activation, and `journalctl` | needed | Add `data/recweb.openrc` (`--idle-exit-secs 0`), make offline banner/service commands/stop warning/logs copy/`PREFIXES` init-aware, update `main.rs` & `README.md`. Keep `web-console` out of AcornOS default desktop set. | Not run on AcornOS. |
| `recpart` | `statfs64` | `statfs64` (deprecated LFS64 on musl 1.2.4+) | needed | Switch `src/passphrase.rs:175-178` to `libc::statfs`. | Not run on AcornOS. |
| `recstrap` / `recsetup` | `.map.gz` & `.map`, `kxkbrc` | `target.rs` lists `.map.gz` & `.map`; `system-setup.sh` only accepts `.map.gz` | needed | Allow uncompressed `.map` in `distro/builder/guest/installed/system-setup.sh:82`. | Not run on AcornOS. |
| `recinit`, `recuki`, `reciso`, `recguest` | Supported | Supported (init/libc-agnostic, `systemd-efistub`, `rec-power`, musl trust store) | done another way | None (minor host-only dnf hint in `reciso`/`recuki`). | Read sources. |
| `recipe` | `sudo`, `SYSTEM_ONLY` blocks systemd units | `sudo-rs` + `doas` fallback; musl/apk support | needed | `ginux.rs:407-449` should fall back to `doas` when `sudo` exists but refuses; `packages/desktop.rs` `SYSTEM_ONLY` should also block `etc/init.d/` and `share/wayland-sessions/`. | Not run on AcornOS. |
| `tools/gui` (Recipe, Recab, Updater, Recdirstat, Firewall) | Qt 6 glibc; `RecabClient` uses `systemctl`/`loginctl --no-ask-password reboot` | Qt 6 musl (with 8 MiB scanner stack fix); `UpdaterClient` always `pkexec /sbin/reboot`; `disk` hardcodes `sudo` | needed | Add `loginRebootProgram()` to `UpdaterClient`; use `doas` in `disk/src/systems.cpp:365` on `doas` systems. | Not run on AcornOS. |
| `tools/tui` (`disk-plan`, `base-system`, `system-setup`, `boot-setup`) | Bun glibc | Bun musl | needed | `system-setup` renders blank preview card for `C.UTF-8` (`localeFormats()` regex); `boot-setup` says `"units"` / `"both OSes"`. | Not run on AcornOS. |
| `reclogin` explicit states & OpenRC/XLibre | `docs/states.md` S1–S9, A0–A8, H1–H7; systemd/logind/Wayland | Same state machines; OpenRC/elogind/XLibre | needed | Check `git status` first (another agent edited earlier). Gaps: clean `/var/lib/crashes` for guest uid `60600` on logout; add `/usr/share/xkeyboard-config-2/rules/evdev.xml` fallback (+ Landlock); add `pam_loginuid.so` to `reclogin-guest.acornos`; check `/etc/locale.conf` loading in OpenRC sessions. | Read sources. |
| `recmcp` | systemd, journald, sudo, `kde_*` tools | OpenRC, syslog `/var/log/messages`, doas + sudo-rs in mark, `kde_*` hidden | needed | Check `git status` first. Gaps: `grant.rs` writes only `/etc/doas.d/` while `starter()` uses `sudo -n` inside a mark (breaks non-`wheel` user with a grant inside a mark); `README.md:32-33` omits AcornOS. | Read sources. |

---

## 3. Installer & First Start

| Feature | LevitateOS | AcornOS | Verdict | What is missing | Really run |
| --- | --- | --- | --- | --- | --- |
| Disk partitioning & LUKS2 | `disk-plan` + `recpart` + `recinit` | Same (`cryptsetup`, `e2fsprogs-extra`, `ntfs-3g-progs`) | done another way | None (see `recpart` `statfs` fix above). | Not run on AcornOS 1.2. |
| Base & desktop install | `base-system` + `recstrap` | Same | done another way | None. | Not run on AcornOS 1.2. |
| System setup (users, locale, keymap, autologin, guest) | `system-setup` + `recsetup` | Same (BusyBox `adduser`/`deluser`, `doas`, `/etc/reclogin.conf`) | needed | `.map` keymap mismatch in `system-setup.sh`; `C.UTF-8` preview card in `tools/tui`. | Not run on AcornOS 1.2. |
| Boot setup & A/B verification | `boot-setup` + `recsetup --boot ab` | Same (`--init openrc`) | done another way | Minor wording in `boot-setup` (`"units"` / `"both OSes"`). | Not run on AcornOS 1.2. |
| First boot desktop groups & services | `DESKTOP_SESSION_GROUPS`, systemd units | Same groups, OpenRC runlevels | done another way | Verify `rtkit`, `power-profiles-daemon`, `fwupd` activation on OpenRC. | Not run on AcornOS 1.2. |

---

## 4. Desktop & Catalog Recipes (NO KDE on AcornOS)

| Feature | LevitateOS | AcornOS | Verdict | What is missing | Really run |
| --- | --- | --- | --- | --- | --- |
| Desktop environment | Plasma 6 (Wayland) | LXQt (XLibre / X11) + Openbox + `picom` | done another way | None by design. | Not run on AcornOS 1.2. |
| Display server | Xwayland (inside `plasma`) | XLibre 25.1 prebuilt (`recipes/xlibre.rhai`) | done another way | None (current as of 2026-12-27). | Not run on AcornOS 1.2. |
| Login screen (`login-screen.rhai`) | `login-screen-b77a22bfea21c698` (2026-12-28, incl. `reclogin-page`) | `login-screen-852b1799d5bf2c6e` (2026-12-27, no `reclogin-page`) | needed (build-time) | Needs musl prebuilt rebuild/publish at next AcornOS image build, then move `reclogin-page` + `page.{html,css}` to `PLACED`. | Not run. |
| Desktop apps (`rec-apps.rhai`) | `desktop-apps-5e3aae940d47492f` (2026-12-28) | `desktop-apps-d8697d6c33db8627` (2026-12-27) | needed (build-time) | Needs musl prebuilt rebuild/publish at next AcornOS image build. | Not run. |
| Bluetooth | `bluez`, `bluedevil`, `bluetooth.service`, `mpris-proxy.service` | `bluez`, `blueman`, `pipewire-spa-bluez`, `bluez-obexd`, OpenRC `bluetooth` | needed | Add `/etc/xdg/autostart/mpris-proxy.desktop` (`mpris-proxy` is already in `acorn-apk-desktop-lock.rhai`). | Not run. |
| Sound | PipeWire + WirePlumber (systemd user sockets), `rtkit` | PipeWire + WirePlumber (`rec-audio-session`), `rtkit` | done another way | Check whether `rtkit` D-Bus `.service` activates cleanly on OpenRC without `rtkit` OpenRC service enabled. | Not run. |
| Printing (network & CUPS) | `cups`, `cups-filters`, `avahi`, `nss-mdns`, `print-manager` | `cups`, `cups-filters`, `avahi`, `system-config-printer` | done another way | musl has no NSS (`nss-mdns`); CUPS discovers printers via Avahi D-Bus. Typing `http://printer.local` in browsers/CLI fails (known open point). | Not run. |
| Printing (USB driverless) | `ipp-usb` | Not packaged in Alpine v3.25 | left out, because Alpine v3.25 has no `ipp-usb` package (known open point; compiling as a prebuilt is a separate future decision). | Upstream Alpine gap. | Not run. |
| Scanning | `sane-backends`, `skanlite` (comments out `epsonds` `net autodiscovery`) | `sane-backends`, `sane-airscan`, `simple-scan` | needed | Add `configure()` in `recipes/simple-scan.rhai` to comment out `net autodiscovery` in `etc/sane.d/epsonds.conf` if present. | Not run. |
| Screen lock | `kscreenlocker` styled by `lockscreen.rhai` | `xscreensaver` styled dark brown + `lock_command` + `power_actions_after_lock_delay=1000` + `4755` `xscreensaver-auth` | done another way | Confirm `/etc/pam.d/xscreensaver` exists before locking down `/etc/pam.d/other`. Blank background instead of photo (XScreenSaver limit). | Not run. |
| Notifications | Plasma notifications, `libnotify` | `lxqt-notificationd`, `libnotify` (in `desktop-libs`) | done another way | Confirm `lxqt-notificationd` autostarts on booted AcornOS. | Not run. |
| Power & hibernation | PowerDevil, `upower`, `power-profiles-daemon`, no hibernation | `lxqt-powermanagement`, `upower`, `power-profiles-daemon`, no hibernation, idle battery suspend intentionally off | done another way | Check `power-profiles-daemon` D-Bus activation on OpenRC. Battery charge thresholds: left out, because LXQt has no UI for them and no small daemon is worth adding for one laptop setting. | Not run. |
| Screen sharing & portals | `xdg-desktop-portal-kde` (Wayland ScreenCast) | `xdg-desktop-portal` + `xdg-desktop-portal-lxqt` (`FileChooser`) | left out, because XLibre/X11 browsers capture screens directly over X11, libadwaita reads `90_acornos.gschema.override`, and adding `xdg-desktop-portal-gtk` is not needed for screen sharing on X11. | Revisit if an X11 app requires portal `Settings`/`ScreenCast`. | Not run. |
| Accessibility | Orca, `speech-dispatcher`, `espeak-ng` | Orca, `speech-dispatcher`, `espeak-ng`, `onboard`, `Meta+Alt+S` shortcut | done another way | High-contrast/large-text/speech on `reclogin` is not implemented yet on either OS. | Not run. |
| Languages (OS / LXQt / Qt / GTK) | 13 glibc packs | `musl-locales` + `lang` + `qt6-qttranslations` | done another way | `musl-locales` covers fewer locales than glibc; verify `reclogin` passes `/etc/locale.conf` into LXQt session. | Not run. |
| Languages (Firefox ESR & LibreOffice) | Fedora langpacks / OnlyOffice | Firefox ESR has no langpacks in `firefox.pins`; LibreOffice has `en_us` only | left out (known open point), because pinning dozens of `-l10n`/`-lang` APKs bloats the base/parts; wait for per-language Recipe/optional pack design. | Documented known open point. | Not run. |
| File types (`mimeapps.list`) | Plasma defaults | Browser/PDF: `firefox-esr`, files: `pcmanfm-qt`, image: `lximage-qt`, archive: `lxqt-archiver`, text: `mousepad` | done another way | None (`desktop-todo.md` was stale). | Not run. |
| Themes & branding | Breeze + LevitateOS palettes, Konsole dark | Generic LXQt `dark`, `Onyx` (bright inactive titlebars!), no selectable palette file | needed | Create `AcornOS` Openbox theme, `/usr/share/lxqt/palettes/AcornOS*`, and `acornos-{dark,light}` LXQt themes with `wallpaper.cfg` from `os.look` (0 new packages). | Not run. |
| Panel Recipe launcher | Recipe pinned on panel & Kickoff favourites | Upstream `quicklaunch` defaults (no Recipe pinned) | needed | Pin `org.levitateos.recipe.desktop`, `pcmanfm-qt.desktop`, `org.mozilla.firefox-esr.desktop` in `panel.conf` `[quicklaunch]`. | Not run. |
| Start button icon (mode-aware) | Fixed ink/paper SVG | Fixed paper SVG | left out, because AcornOS starts dark and switching modes is rare; symbolic SVG needs an identity mark decision. | Minor polish. | Not run. |
| Firmware updates (`fwupd`) | `fwupd` (transitive via `plasma`, no timer) | `fwupd` + `fwupd-openrc` + `fwupd-polkit` in `firmware-updates` | needed (check) | Check D-Bus vs OpenRC activation and disable `AutomaticReports` if config file is shipped; `fwupd-efi` capsule updates not yet wired on either OS. | Not run. |
| Thunderbolt (`bolt`) | `bolt` + `plasma-thunderbolt` GUI | `bolt` + OpenRC service (`boltctl` CLI) | done another way | No KDE GUI settings module (CLI `boltctl` covers it; no Plasma/KF6). | Not run. |
| Screenshot / recording | Spectacle (images + video) | Screengrab (images) | left out, because no small musl-native LXQt recorder is needed in the default image; users can install `mpv`/tools via Recipe if wanted. | Minor difference. | Not run. |
| Default app equivalents | Konsole, Dolphin, KWrite, Ark, KCalc, Plasma System Monitor, Skanlite, drkonqi, Firefox | QTerminal, PCManFM-Qt, Mousepad, LXQt-Archiver (+7zip/unzip), Qalculate-Qt, qps + Resources, Simple Scan, crash-record, Firefox ESR + LXImage-Qt | done another way | None (AcornOS also includes LXImage-Qt and Resources by default). | Not run. |
| Office / media / image catalog recipes | `onlyoffice`, `haruna`, `gwenview`, `codecs` | `libreoffice`, `mpv`, `lximage-qt` (default), Alpine codecs built in | done another way | None. | Not run. |
| CLI & dev catalog recipes | 15 static tools + `claude-code`, `opencode`, `backup`, `chromium`, `dev-c`, `dev-node`, `dev-rust`, 5 build tools | Same 27 recipes | done another way | None. | Not run. |
| `chrome`, `spotify`, `steam`, `lib32` | glibc / proprietary | Not offered on musl | left out, because upstream ships glibc-only proprietary binaries (and `product-handoff.md` §2.5 forbids glibc shims for Steam). | Upstream impossible on musl. | Read recipes. |
| `pi` | glibc Bun binary | Not offered on musl | left out, because upstream publishes glibc-only release tarball today (revisit if upstream publishes `linux-x64-musl`). | Upstream-blocked today. | Read `recipes/pi.rhai`. |
| `antigravity` / `desktop-runtime` | Carried glibc Electron app | Not offered on musl | left out, because its 272 MiB `language_server` is not rewritten by `carry_libraries` (Ginux 256 MiB limit) and carried-glibc shims are not wanted on AcornOS. | Upstream/architectural limit. | Read `recipes/antigravity.rhai`. |
| `web-console` (`recweb`) | Not in LevitateOS desktop set | Not in AcornOS desktop set (EmberOS only) | left out, because desktops do not ship the server web console (recweb OpenRC support is still fixed in `tools/recweb` for parity). | By design. | Read `recipes/web-console.rhai`. |

---

## 5. Security

| Feature | LevitateOS | AcornOS | Verdict | What is missing | Really run |
| --- | --- | --- | --- | --- | --- |
| Kernel hardening & kconfig | `_shared/kconfig` + `KMALLOC_PARTITION_CACHES` | `_shared/kconfig` + `RANDOM_KMALLOC_CACHES` | done another way | None. | Read kconfig. |
| Kernel sysctl (`50-default.conf`) | `pid_max=4194304`, `rp_filter=2`, `promote_secondaries=1`, `ping_group_range=0 2147483647`, `sysrq=16`, `kptr_restrict=1`, `protected_fifos/regular=1` | Missing `pid_max`, loose `rp_filter`, `promote_secondaries`, and `ping_group_range` | needed | Add those four sysctl keys to `50-default.conf` in `installed-system.rhai`. | Not run. |
| Firewall (`recfirewall`) | `recfirewall` (locked, SSH open, mDNS in, WS-Discovery 3702 closed) | Same binary & rules (OpenRC `boot` runlevel) | needed | Add in-process hardening in `recfirewall hold` (matching `recfirewall.service`). | Not run on AcornOS. |
| Accounts, `doas` & `sudo-rs` | `sudo-rs` (`04111`), `%wheel` | `doas` (`04755`) + `sudo-rs` (`04755`, `/etc/sudoers` `0440`) | needed | Tighten `/usr/bin/sudo` to `04111` (matching `sudo.rhai:167`). Note: Alpine's `doas` lacks PAM so it bypasses `pam_faillock` (documented upstream limit). | Not run on AcornOS. |
| PAM stacks (`faillock`, `pwquality`, `loginuid`) | `faillock`, `pwquality`, `loginuid`, `yescrypt`, `pam_keyinit`, fail-closed `other`, explicit `passwd` | `faillock`, `pwquality`, `loginuid`, `sha512` (musl has no `yescrypt`), NO `pam_keyinit` on `login`/`sshd`, fail-OPEN `/usr/lib/pam.d/other`, NO `etc/pam.d/passwd` | needed | Add explicit `etc/pam.d/passwd` (and `xscreensaver` if needed), lock down `etc/pam.d/other` to `pam_deny.so`, add `pam_keyinit.so force revoke` to `login`/`sshd`. Password hash stays `sha512` (musl `crypt_r` lacks `yescrypt`). | Not run on AcornOS. |
| Agent walls & service sandboxing | `recagent` systemd units + `look.rs` | `recagent` `walls.rs` + OpenRC service (unrestricted root launcher) | needed | Tighten `Rights::None`/`Rights::Files` in `recagent` `watch.rs`/`unit.rs` and add `recfirewall hold` self-hardening. | Not run on AcornOS. |
| Polkit directory & rules | `/etc/polkit-1/rules.d` (`0750 root:polkitd`) via tmpfiles | Never pre-created (OpenRC ignores tmpfiles) | needed | Pre-create `etc/polkit-1/rules.d` `0750 root:polkitd` in `alpine-apk-package-effects.rhai`. | Not run on AcornOS. |
| Audit rules & `/run/audit` | `auditd` + rules + `/run/audit` (`0700`) via tmpfiles | `auditd` + OpenRC rules (includes nonexistent `/etc/gshadow`); `/run/audit` is `0755` | needed | Drop `/etc/gshadow` watch on OpenRC (`audit-rules.rhai:46`); set `/run/audit` `0700 root:root`. (`augenrules` left out because Alpine does not ship it and rules compile at build time.) | Not run on AcornOS. |
| Setuid/setgid surface | No `bbsuid`, non-setuid `ping` | `bbsuid` (crontab/traceroute/vlock), setuid `ping` | left out, because Alpine's base packages supply `bbsuid` and `ping` as packaged (`ping_group_range` fix added anyway; dropping `busybox-suid` requires replacing `crontab`/`traceroute`/`vlock`). | Minor surface difference. | Audited all base APKs. |
| Signature checks | SHA-256 + GPG at lock/SRPM + signed release channel | SHA-256 + RSA APK signature verification at install + signed release channel | done another way | Equal or stricter. | Read builder recipes. |
| Crash records & `pstore` | `systemd-coredump` / `drkonqi`, sends nothing out | `crash-record` (`elfutils` + `musl-dbg`, `/var/lib/crashes`, 14d/1 GiB, sends nothing out), `pstore-save` | needed | Fix `pstore-save` (`after udev-settle` -> `after udev-trigger`, load `efi_pstore` module). | Not run on AcornOS. |

---

## 6. Speed & Footprint

| Feature | LevitateOS | AcornOS | Verdict | What is missing | Really run |
| --- | --- | --- | --- | --- | --- |
| Boot parallelism & logger | systemd parallel + journald | `rc_parallel="YES"`, `rc_logger="YES"`, `rc_ulimit="-Hn 524288"` | done another way | None. | Read `installed-system.rhai`. |
| Login shell speed (`bash -lc`) | Optimized in `rpm-effects.rhai` | `etc/profile.d/debuginfod.sh` (from `elfutils`/`libdebuginfod`) forks 6 wasted subprocesses per `bash -lc`! | needed | Guard or remove `/etc/profile.d/debuginfod.sh` when `/etc/debuginfod` does not exist. | Verified in APK. |
| Shutdown speed (`killprocs`) | Immediate SIGTERM then stop | `kill_delay=2` sleeps 2 s **twice** (4 s unconditionally) in OpenRC `killprocs` | needed | Reduce `kill_delay` safely (e.g. `1`) or document why `2` is kept. | Verified in `openrc` APK. |
| `backlight-state` boot ordering | `systemd-backlight` | `after udev-settle` (dead dep — `udev-settle` not enabled!) | needed | Change to `after udev-trigger` in `installed-system.rhai`. | Read `installed-system.rhai`. |
| `recfirewall` boot wait | `Type=notify` (instant) | `sleep 0.1` polling loop | needed | Check immediately and tighten poll interval (`sleep 0.02`). | Read `recfirewall.openrc`. |
| `recupdate` hourly cron | systemd timer (non-blocking) | Synchronous 0–10 min `sleep` blocks `run-parts` | needed | Background delayed run with `flock -n`. | Read `recupdate-notice.periodic`. |
| Eager `getty.tty2..6` | 1 eager (`tty1`), rest on demand via logind | 6 eager `supervise-daemon` + `getty` pairs (`tty1..6`) | left out, because OpenRC/elogind does not auto-spawn gettys on VT switch (reducing count would break VT switching to tty3–6). | Keep documented. | Read `installed-system.rhai`. |
| Eager `polkit` daemon | D-Bus activated | Enabled in `default` runlevel | left out until tested on booted AcornOS (D-Bus activation on OpenRC has not been verified yet). | Check on next image. | Read `installed-system.rhai`. |
| Zram swap | zstd zram `min(RAM, 8 GiB)` prio 100 | Same (`zram-swap` OpenRC service) | done another way | None. | Read `installed-system.rhai`. |
| Python `.pyc` | Fixed in `2a8a584` | Already PEP 552 checked-hash in Alpine | done another way | None. | Verified in APK. |
| Licence harvest build cache | Not needed (RPMs ship licences) | Always misses (`licence_files.rs` bugs) | needed | Fix cache key and `INDEX.txt` persistence/framing. | Read `licence_files.rs`. |

---

## 7. Testing & Documentation (excluding `docs/website/`)

| Feature | LevitateOS | AcornOS | Verdict | What is missing | Really run |
| --- | --- | --- | --- | --- | --- |
| `testing/gate.toml` | All cells | All cells except `update` and `firewall-update` (await public 1.2 release with firewalld/update path) | done another way | Update stale comment at line 117 (`sudo-rs` beside `doas`). | Read `testing/gate.toml`. |
| `testing/install-tests` `runtime.sh` | Checks `visudo -c` and all `recagent` pieces | Skips all `recagent` & `visudo -c` checks | needed | Enable checks on OpenRC (skipping only `/etc/pam.d/sudo-session`). | Not run. |
| `testing/install-tests` MCP scenarios | Hardcoded `"levitate"` & `"sudo recmcp allow"` | Same hardcoding breaks on AcornOS (`"acorn"` / `"doas"`) | needed | Derive server name & `host.root(...)`; add `"apk add"` to `recmcp_agent.rs` forbidden list. | Not run. |
| `testing/install-tests` `session.sh` | Checks `secret-tool` (`org.freedesktop.secrets`) on Plasma | Skips `org.freedesktop.secrets` on LXQt | needed | Add `secret-tool` / `gnome-keyring-daemon` check for LXQt. | Not run. |
| `testing/install-tests` `machine_state.rs` | Checks persistent journal across restart | `check_journal` is a silent no-op on OpenRC | needed | Verify `/var/log/messages` persists and has expected permissions. | Not run. |
| `testing/hardware/checklist.md` & `testing/recfirewall/README.md` | Up to date | Stale `ACO-15` Bluetooth audio warning; `sudo`-only hints | needed | Update lines 41, 48, 51 in `checklist.md` and mention `doas` in `recfirewall/README.md`. | Read files. |
| `README.md`, `tools/recmcp/README.md`, `docs/content/`, `docs/` | Current | Stale Alpine 3.24, SDDM, firewalld, missing `recagent`/`sudo-rs`/`crash-record` notes | needed | Update all stale references (never touch `docs/website/`). | Read files. |

---

## 8. Additions Log

Every file, setting, package, or kernel option added during this effort is recorded here with its purpose, what it pulls in, and disk/size cost.

| Addition | Purpose | Pulls in | Size cost |
| --- | --- | --- | --- |
| *(populated as Steps 2–6 land)* | | | |
