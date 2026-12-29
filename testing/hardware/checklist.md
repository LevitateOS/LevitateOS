# Hardware checklist

Copy this file, fill one copy per machine, and record it with the collector's report:

    sh testing/hardware/collect.sh > <machine>.collect.txt     # on the installed system
    cargo xtask gate record-hardware <os> <version> <machine> <filled copy> <machine>.collect.txt

Give every line a result: `- [pass] …`, `- [fail] … (what happened)` or
`- [n/a] … (why)`. A relock release needs only the "Boot and login" section
(`record-hardware --relock`). Machines: `testing/hardware/machines.toml`.

- OS and version:
- Machine (id from machines.toml):
- Date and who checked:

## Boot and login

- [ ] Boot the release ISO from USB in UEFI mode; the install screen shows at the native resolution.
- [ ] Install with the install screen, A/B.
- [ ] The installed system boots; log in through reclogin with the created user.
- [ ] The desktop starts (Plasma on LevitateOS, LXQt on XLibre on AcornOS); the panel shows; an app opens.

## Network

- [ ] Wi-Fi: connect to a WPA2 network; it is still saved after a reboot.

## Sound

- [ ] Sound out through the speakers.
- [ ] Sound out through headphones.
- [ ] The volume keys work.
- [ ] The microphone records.

## Power and screens

- [ ] Suspend by closing the lid, and resume.
- [ ] Suspend from the menu, and resume.
- [ ] The brightness keys work.
- [ ] An external screen by HDMI or USB-C.

## Bluetooth

- [ ] Pair a device.
- [ ] Bluetooth audio.

## The apps against the real system

- [ ] Recipe: install a program "for everyone" through the real polkit password prompt.
- [ ] Recab: boot the other root and come back.
- [ ] Recdirstat: the disk page, and a real A/B compare after the Recipe change.
- [ ] Firewall page (in Recab with two roots, in the Updater with one; a menu search for "firewall" finds it): after a change by an AI (`firewall_change`), one by the page, and one by hand in `/etc/recfirewall.toml` with `sudo recfirewall load` (or `doas recfirewall load` on AcornOS), its Open rows and status sentence say the same as `sudo recfirewall state` (or `doas`).
- [ ] Firewall page: it reads without a password and marks what takes root "Not looked at yet"; **Look** asks once and keeps the password for a few minutes; each **Open it** and **Close it** asks again; a "no" changes nothing.
- [ ] Firewall page: a port that a program listens on shows under "Wants to be reached"; opened "Private addresses" from there, another device on the network connects; "A device cannot connect" names the cause when closed again.
- [ ] Firewall: connect and disconnect WiFi, a cable and a VPN; `sudo recfirewall state` (or `doas` on AcornOS) stays `matches` and locked, and what is open stays reachable.

## LevitateOS only (n/a on AcornOS)

- [ ] `recipe --system install codecs` into the other root, boot it, play an H.264 video in Firefox and in the video player.
- [ ] `recipe --system install steam`, start Steam, log in, run one native game and one Proton game.

## AcornOS only (n/a on LevitateOS)

- [ ] XLibre on Intel graphics.
- [ ] XLibre on AMD graphics.
- [ ] NVIDIA (nouveau): n/a unless the machine has it.

## EmberOS only (n/a on LevitateOS and AcornOS)

- [ ] Boot the release ISO from USB in UEFI mode; the install screen shows at the native resolution.
- [ ] Install with the install screen, A/B, with the default server software set.
- [ ] The installed system boots to a text login; log in on the console and over SSH after enabling `sshd`.
- [ ] `NetworkManager` brings up the wired Ethernet link and `nmcli` shows it.
- [ ] `sudo recfirewall state` says that the rules match the file and are locked; SSH is open to everyone and TCP 9090 is closed.
- [ ] recweb's Firewall page: after a change by an AI, one on the page and one by hand in the file, it says the same as `sudo recfirewall state`; a change needs administrator access; closing 9090/tcp warns that it is the port the page came in on. The Network page has no zones or services any more.
- [ ] `recweb` starts on its socket when port 9090 is opened for private addresses (`sudo recfirewall change open 9090/tcp --from private --why "Web console"`); log in and run a command from the browser.
- [ ] `recmcp` is present; an agent connects to the EmberOS MCP server and `sudo recmcp allow change` works for one change.
- [ ] `restic` backs up a home folder to a separate disk, restores a file, and `restic check` passes.
- [ ] `auditctl -s` reports auditing enabled; `grep audit=1 /proc/cmdline`; `/var/log/audit/audit.log` receives records.
- [ ] PAM lockout (`pam_faillock`) locks an account after five failed logins and unlocks after the configured interval.
- [ ] SSH root login with a password is refused; key-based root login works; `sshd -T` shows the hardening values.
- [ ] `cat /sys/module/module/parameters/sig_enforce` is `Y`, `/proc/sys/kernel/kexec_load_disabled` is `1`, and `/sys/kernel/security/lockdown` shows `[integrity]`.
- [ ] Update from the previous published EmberOS release through the signed channel, on both A/B and mutable installs; reboot and keep a file in `/home`.
- [ ] `recab copy`, `recab boot-other`, and returning to the first root work; a failed start returns to the last working root.
- [ ] A power loss during an update leaves a bootable system.
