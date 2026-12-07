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
- [ ] Bluetooth audio (AcornOS: note the limit of ACO-15).

## The apps against the real system

- [ ] Recipe: install a program "for everyone" through the real polkit password prompt.
- [ ] Recab: boot the other root and come back.
- [ ] Recdirstat: the disk page, and a real A/B compare after the Recipe change.

## LevitateOS only (n/a on AcornOS)

- [ ] `recipe --system install codecs` into the other root, boot it, play an H.264 video in Firefox and in the video player.
- [ ] `recipe --system install steam`, start Steam, log in, run one native game and one Proton game.

## AcornOS only (n/a on LevitateOS)

- [ ] XLibre on Intel graphics.
- [ ] XLibre on AMD graphics.
- [ ] NVIDIA (nouveau): n/a unless the machine has it.
