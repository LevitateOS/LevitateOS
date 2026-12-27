# Disk encryption (LUKS2) for A/B and mutable installs

Findings covered: LEV-06 (high), OS-06 (high), ACO-10 (high; only its encryption part, the Secure Boot and UEFI-only part is designed in `12-uefi-boot-chain-and-secure-boot`).

Design only. Nothing here was built, booted or run. Every "works" below is a claim for the scenarios in "Verification" to prove.

## Problem (what is true today)

### Nothing in the install chain creates or opens an encrypted volume

- recpart makes three filesystems only: vfat for the ESP, ext4 for every Linux role, swap (`tools/recpart/src/policy.rs:29-37`, `types.rs:80-91`). Apply runs `wipefs`, `sfdisk`, `mkfs.*` and `mount` straight on the partition devices (`exec.rs:293-370`). There is no encryption flag in the CLI (`cli.rs`), the plan (`types.rs:121-155`) or the handoff (`handoff.rs:9-63`).
- recpart only recognises LUKS so it can warn that a container on the bare disk will be erased (`inspect.rs:6`, `types.rs:157`, `:314`, `:326`) and tells the user to `cryptsetup close` busy holders (`preflight.rs:344`).
- The installed initramfs finds `root=` by tag, fsck's it and mounts it as the filesystem it is (`tools/recinit/templates/init_installed.template:92-144`). On A/B it finds `/var` and the other root by the PARTUUIDs in the slot marker and requires them to be ext4 (`:149-224`, the ext4 check at `:166`). There is no unlock step anywhere in the template.
- The initramfs only carries `blkid` and `e2fsck` from the rootfs (`tools/recinit/src/install.rs:59`) plus busybox applets (`:62-87`). The comment says why: "No LUKS/LVM/xfs/btrfs modules: nothing in the initramfs or the installer uses them" (`tools/recinit/src/modules.rs:46-49`, also `tools/recinit/README.md:53`, `:103`).
- Neither rootfs has `cryptsetup`. LevitateOS locks only `cryptsetup-libs` (pulled in by something else, `distro/builder/os-recipes/sources/levitate-rpm-lock.rhai:33`). AcornOS has `cryptsetup-libs` only in the desktop lock (`acorn-apk-desktop-lock.rhai:62`), not in the base lock. Neither `distro.toml` package list names `cryptsetup` (`distro/variants/levitate/distro.toml:90-146`, `distro/variants/acorn/distro.toml:90-150`).
- The 1.0 release notes say so: "No disk encryption yet." (`docs/website/src/releases/levitateos-1.0.ts:30`, `docs/website/src/releases/acornos-1.0.ts:30`).

### What already supports encryption

- The kernel is ready. `CONFIG_BLK_DEV_DM=y` and `CONFIG_DM_CRYPT=y` (`distro/variants/_shared/kconfig:154-155`), AES with AES-NI, XTS and SHA-256 built in (`:582-586`), the user-space crypto API that cryptsetup uses (`:590-594`), and TPM 2.0 drivers (`:534-536`). No module has to be added to `INSTALL_MODULES`.
- recinit can already copy any rootfs program into the initramfs with its ELF interpreter and libraries, whatever the libc (`tools/recinit/src/install.rs:168-203`). Adding `cryptsetup` is one entry in `ROOTFS_TOOLS`.
- Every tool names partitions by GPT PARTUUID: the boot entry's `root=PARTUUID=` (`tools/recab/src/entry.rs:142`), the slot marker `A PARTUUID=<var> PARTUUID=<other>` (`tools/recinit/src/installed.rs:5-6`, `tools/recab/src/immutable.rs:18-22`), the installation record (`tools/recab/src/installation.rs:34-36`). A PARTUUID names the partition, and stays the same when the partition holds a LUKS container. So no identity scheme has to change.
- `usr/lib/recab/` is recab's own folder in each root. Recipe never writes it in a release or a system change (`tools/recipe/src/release.rs:243-244`, `tools/recipe/src/system.rs:446`), and `recab copy` copies it like any other file except the slot marker (`tools/recab/src/inventory.rs:201`).

### What would break today if a root were simply put inside LUKS

- `target_root::partuuid` reads `blkid PARTUUID` of a device (`tools/recstrap/target-root/src/lib.rs:254-256`). For `/dev/mapper/<name>` it returns nothing. Callers that pass a mount source would then fail: the ESP and booted-root lookups (`tools/recab/src/boot.rs:330`, `:364`), `recab init` (`init.rs:46`, `:102`, `installation.rs:135`), the state check (`immutable.rs:45-48`) and recsetup (`tools/recstrap/src/bin/recsetup/plan.rs:752-760`).
- Several checks compare a partition's `rdev` with a mount's `st_dev`: `recab copy` (`tools/recab/src/ab.rs:143`), `recab init` (`installation.rs:149-150`), the mount lookup (`other.rs:52-65`) and recsetup's `RootMount::require` (`plan.rs:805-827`). With dm-crypt in between these never match.
- `recab copy` mounts, makes writable (`BLKROSET`) and, when needed, runs `mkfs.ext4` on the partition itself (`tools/recab/src/other.rs:67-121`, `ab.rs:139-216`). On an encrypted root that would destroy the LUKS header.
- recab writes fstab lines as `PARTUUID=<root>` and `PARTUUID=<state> /var ext4` (`tools/recab/src/fstab.rs:15`, `immutable.rs:130`). On an encrypted partition these name the container, not the filesystem.

### Corrections to the audit

- The audit is right on all three findings. Two details: the kernel side is not missing (see above; `docs/daily-driver-audit.md:206` "recinit loads no LUKS or LVM modules" is true but does not matter, dm-crypt is built in). The AcornOS release-notes lines are `acornos-1.0.ts:29-30`, not `:32-33`.

## Constraints and prior decisions

- No AI calls. No Flatpak. Recipe and Ginux are unaffected.
- AcornOS stays small and musl. `cryptsetup` is in Alpine main, built for musl, and its libraries are already in the desktop lock. It is the only new package for either OS. No systemd component is used, so the same design works under systemd (LevitateOS) and OpenRC (AcornOS).
- The installed initramfs stays one generic archive per kernel, built with the image. Nothing machine-specific can be put inside it.
- recab: nothing old stays, and its contract stays small. The additions here are listed as owner decisions.
- The intended A/B scenario (copy A to B, change B, reboot into B) must keep working without a passphrase prompt on the running system.
- LevitateOS 1.0 and AcornOS 1.0 are installed. An unencrypted disk must keep booting with the new initramfs. This is not a compatibility switch: encryption is a per-install choice and both kinds of disk are normal.
- Refusals give the fact and the way forward, and have an override.
- Proof is local VM scenarios on libvirt session domains, with fail-before checks inside them, plus runtime self-checks in the tools. The repository bans unit tests; CI runs quick checks only (compile, typecheck).
- recab is not in `base.tar.zst`. The live medium carries it (`distro/builder/src/pipeline/live_tools.rs:35-47`, `ToolLayer::Overlay`) and `recsetup --boot ab` copies it into the target (`tools/recstrap/src/bin/recsetup/plan.rs:22`, `:626-637`). An update keeps whatever recab the root already has. See "Installed 1.0 systems".
- Secure Boot, signed boot files and TPM measurement belong to `12-uefi-boot-chain-and-secure-boot`.

## Options considered

1. **Encrypt only `/var`.** It holds homes, root's home, and after `01-per-machine-state` also the computer's settings. Rejected as the whole answer. In 1.0 the documented way to change settings is to edit `/run/recab/other/etc` (`docs/content/src/content/01-getting-started/07-post-installation.ts:33`), so Wi-Fi keys and password hashes live in the roots. Until topic 01 lands, and for every root that ever held such edits, the roots must be encrypted too. The cost of also encrypting the roots is small (see the key file below). Kept as owner decision D1.
2. **One LUKS container with LVM inside** (the Fedora/Debian installer default). Rejected. It replaces the GPT partitions that recab, recpart, the slot marker and the boot entries all depend on with logical volumes, adds `lvm2` to both OSes and to the initramfs, and buys nothing the three-partition layout lacks.
3. **A separate passphrase per partition.** Rejected. Three prompts per boot, and `recab copy` would need a passphrase on the running system to reach the other root.
4. **The same passphrase on every partition, typed once and replayed by the initramfs.** Rejected. The initramfs would hold the passphrase in a shell variable and pipe it to `cryptsetup`, and `recab copy` still could not open the other root without asking.
5. **systemd-cryptsetup / systemd-cryptenroll and `crypttab` in the initramfs or the booted system.** Rejected. The initramfs is busybox, not systemd (`init_installed.template:1-6`), AcornOS has no systemd, and the root must be open before the installed init starts.
6. **TPM2 automatic unlock in this step.** Deferred (D4). Without a signed and measured boot chain the initramfs on the ESP can be replaced, and a TPM policy over the firmware PCRs alone would release the key to a replaced initramfs. Policies over PCRs that measure the kernel and initramfs change at every A/B update. It needs `12-uefi-boot-chain-and-secure-boot` first, and TPM tooling in the initramfs on both libcs.
7. **dm-integrity / authenticated encryption.** Rejected. Still marked experimental in cryptsetup, slower, and it does not stop the real gap (unsigned boot files on the ESP), which is topic 12.
8. **Chosen: one LUKS2 container per Linux partition, unlocked once by passphrase, the rest by a key file kept inside the encrypted root.**

## Design

### 1. What is encrypted, and what it protects

- A/B: root A, root B and `/var` (the `state` role) are each one LUKS2 container. The ESP is never encrypted (the firmware reads it).
- Mutable: the one root is a LUKS2 container.
- Protects: all data on a machine that is powered off, or lost while off. Does not protect: the kernel and initramfs on the ESP against replacement (topic 12), a running or suspended machine (keys are in memory), or someone who knows the passphrase.
- Encryption is chosen per install. An unencrypted install behaves exactly as today.

### 2. On-disk layout

Each encrypted partition:

```
GPT partition (PARTUUID unchanged, type 0FC63DAF... Linux filesystem)
└─ LUKS2 header, label = LUKS_<role label> (LUKS_ROOT_A, LUKS_ROOT_B, LUKS_STATE, LUKS_ROOT)
   keyslot 0: passphrase        argon2id, cryptsetup's benchmark on the install machine
   keyslot 1: recovery key      argon2id
   keyslot 2: disk key (A/B)    pbkdf2, 1000 iterations (a 64-byte random key needs no stretching)
   └─ /dev/mapper/luks-<partuuid>   ext4, label = role label
```

Every open and test with the disk key names `--key-slot 2`. Without it cryptsetup tries slots 0 and 1 first and runs argon2id twice (seconds and up to 1 GiB each) before it reaches slot 2.

- Cipher: cryptsetup 2.8 defaults for LUKS2 (`aes-xts-plain64`, 512-bit key, 4096-byte sectors when the device allows). They are written explicitly in the command so a change of upstream default does not change new installs silently.
- Discards: allowed and stored in the header (`--allow-discards --persistent`), see D7.
- Mapping name: `luks-<partuuid>` (lower case). Any tool derives it from the PARTUUID without reading anything else.
- The ext4 inside keeps the role label. The LUKS header gets a different label (`LUKS_ROOT_A`), so `blkid -t LABEL=ROOT_A` names exactly one device, the open filesystem. A shared label would give two matches, and the template's `find_device` treats two matches as fatal (`init_installed.template:79-85`).

The disk key (A/B only):

```
<each root>/usr/lib/recab/disk.key     64 random bytes, mode 0400, owner root
```

It opens `/var` and the other root, so the user types one passphrase per boot. It sits inside the encrypted root, so it is only readable after the root was unlocked with the passphrase or the recovery key. Both roots hold the same file: `recab copy` carries it, and Recipe never touches `usr/lib/recab/`. The passphrase and the recovery key are also on `/var` and both roots, so a rescue from the live medium needs only the passphrase.

The disk key never changes on its own. Root on the running system can read it, and a copy of it opens all three partitions until it is replaced. That is no new exposure on a running system (root there reads all data anyway), but it outlives a passphrase change. The recovery docs give the live-medium procedure to replace it (D10): unlock root A with the passphrase and read the old key; make a new key; on each of the three partitions add the new key in slot 3 (authorized by the old key, `--key-slot 2`), kill slot 2, add the new key back in slot 2 (authorized by slot 3) and kill slot 3; then write the new file into both roots, which are writable from the live medium. The same docs name `cryptsetup luksHeaderBackup` for each partition.

The recovery key: 256 random bits written as 64 characters of the modhex alphabet (`cbdefghijklnrtuv`). The keyslot holds the 64 letters only, with no separator. The screen shows them in 8 groups of 8 split by spaces, with the line "Type only the letters; the spaces are there to help you read." Modhex has no digits and none of the letters that move between QWERTY, QWERTZ and AZERTY (a, q, w, z, y, m), so the key types the same whatever the keymap. A `-` separator would not: it sits on a different key on QWERTZ and AZERTY. It is shown once at install and stored nowhere. D3.

### 3. Install (recpart)

New flags on `recpart plan` and `recpart apply`:

```
recpart apply --disk /dev/nvme0n1 --mode ab --encrypt [--passphrase-file FILE] --confirm DESTROY
```

- Without `--passphrase-file`, apply asks on the terminal twice (no echo). The passphrase never appears on a command line or in JSON.
- With `--passphrase-file FILE`:
  - recpart strips exactly one trailing `\n` (an interactive prompt never delivers one, so a passphrase ending in a newline could never be typed at boot). A NUL byte or another newline left inside is refused: "The passphrase file holds a line break or a NUL byte inside the passphrase; it could not be typed at the boot prompt. Write the passphrase on one line."
  - recpart copies the passphrase into its own `/run/recpart/passphrase-<disk>` (0600) and never deletes the caller's file. The caller owns it. The disk-plan TUI writes it to `/run/install/passphrase` (tmpfs, mode 0600, made with `O_EXCL`) and deletes it as soon as apply returns, success or failure.
  - When FILE is readable by group or others, or is not on tmpfs or ramfs, recpart prints a warning with the fact and goes on: "warning: FILE is readable by other users / is on a disk; the passphrase may stay there. Delete it after the install." A warning, not a gate.
- Refusals:
  - passphrase shorter than 8 characters: "Use at least 8 characters; a sentence of four or five words is easier to type at boot. To use a shorter one anyway, add `--short-passphrase`." An empty passphrase is refused even then, since cryptsetup cannot unlock with it at the prompt; the way forward is to leave out `--encrypt`.
  - a manual layout (`--layout`) with an encrypted install and a `swap` partition: "An encrypted install keeps swap in a swap file inside the encrypted filesystem. Use `swap_file` instead of a swap partition, or leave out `--encrypt`."
  - a manual layout with a `home` or `other` partition that recpart formats: "The installed initramfs opens only the root, `/var` and the other root. Keep this partition as it is (`keep`) and set it up after installation, or leave out `--encrypt`." (D9.)
- The plan gains `encryption: { "format": "luks2", "roles": ["root_a","root_b","state"] }` (or `null`), and each created partition in `summary` gains `"encrypted": true`. `PLAN_SCHEMA_VERSION` goes to 2; the TUI types are regenerated with `cargo xtask gen`. No dual form.
- Apply, in the Format phase, for each encrypted partition, after `VerifyPartitions` (`exec.rs:323`):

```
cryptsetup luksFormat --type luks2 --batch-mode --cipher aes-xts-plain64 --key-size 512 \
    --pbkdf argon2id --label LUKS_ROOT_A --key-file /run/recpart/passphrase-nvme0n1 /dev/nvme0n1p2
cryptsetup luksAddKey --key-file /run/recpart/passphrase-nvme0n1 /dev/nvme0n1p2 /run/recpart/recovery-nvme0n1
cryptsetup luksAddKey --key-file /run/recpart/passphrase-nvme0n1 --pbkdf pbkdf2 \
    --pbkdf-force-iterations 1000 /dev/nvme0n1p2 /run/recpart/disk-nvme0n1.key        # A/B only
cryptsetup open --allow-discards --persistent \
    --key-file /run/recpart/passphrase-nvme0n1 /dev/nvme0n1p2 luks-<partuuid>
mkfs.ext4 -F -L ROOT_A /dev/mapper/luks-<partuuid>
```

  (`--persistent` on `open` stores the discard flag in the header, so every later open has it.) Root B is formatted and opened too, but not mounted, as today.
- Mounts use the mapper devices. The apply result's `mount_map` names the mapper as the device. `recfstab` writes a dm-crypt source as its `/dev/mapper/luks-<partuuid>` path, not as `UUID=`. That node exists as soon as the mapping is open, with or without udev (libdevmapper makes it itself when udev is off), so neither init depends on a `/dev/disk/by-uuid` link for these mounts. recfstab recognises the device with the `target_root` helpers (section 7).
- On failure, apply's rollback (`exec.rs:170-215`) also closes every mapping it opened, newest first.
- `/run/recpart/` is on the live system's tmpfs, mode 0700. Apply deletes its own `passphrase-<disk>` and `recovery-<disk>` copies when it ends (success or failure). It keeps `disk-<disk>.key` for `recab init`. A reboot of the live system removes it.
- The apply result gains `encryption: { "recovery_key": "...", "key_file": "/run/recpart/disk-nvme0n1.key", "devices": [{ "role": "root_a", "partition": "/dev/nvme0n1p2", "mapper": "/dev/mapper/luks-..." }] }`. Text mode prints the recovery key in a box with one line: "Write this recovery key down now and keep it away from the computer. It opens the disk if the passphrase is lost. It is not stored anywhere."
- The handoff (`handoff.rs`) gains the same `devices` list and `key_file`, so recsetup and recab do not have to rediscover them. `HANDOFF_SCHEMA_VERSION` goes to 3.

### 4. Install (recsetup and recab init)

- recsetup (`plan.rs:589-720`) passes `--disk-key /run/recpart/disk-<disk>.key` to `recab init --mode ab` when the handoff names a key file. It compares devices through the new `target_root` helpers (section 7), so `--slot-a /dev/nvme0n1p2` matches a root mounted from `/dev/mapper/luks-...`.
- When the install chose a console keymap, recsetup adds `recinit.keymap=<name>` to the boot options it already passes (`plan.rs:589`, `:704-705`). recab keeps such options in every entry (`tools/recab/src/entry.rs:99-110`).
- `recab init` (A/B):
  - When root A and root B are LUKS containers, it requires `--disk-key`, checks that the key opens root A, root B and `/var` (`cryptsetup open --test-passphrase --key-file`), and writes it to `usr/lib/recab/disk.key` (0400) in root A before copying A to B. Refusal when the key is missing: "Root A is encrypted, so recab needs the disk key recpart made. Pass `--disk-key` with the key_file `recpart apply` reported (/run/recpart/disk-<disk>.key, for example disk-sda.key)." A mix of encrypted and plain roots or `/var` is refused: "Root A, root B and /var must all be encrypted or all plain; this disk has <list>. Run recpart again with or without `--encrypt`."
  - It requires the initramfs to carry the unlock step: a second marker line `# recinit-luks2-v1` in its `/init` and `usr/sbin/cryptsetup` in the archive (checked next to the existing marker check, `installation.rs:174-183`). The existing `# recab-immutable-v4` marker does not change: the boot protocol for plain disks is the same.
  - fstab lines for an encrypted root and `/var` name the mapper: `/dev/mapper/luks-<partuuid> / ext4 ...` and `/dev/mapper/luks-<state partuuid> /var ext4 defaults 0 0` (`fstab.rs:15`, `immutable.rs:130`). The initramfs already mounted both, so the installed init (systemd's remount, OpenRC's `localmount`) finds the same source it would mount.
- Mutable install. The earlier text said recab is not used. That was wrong for the install itself: recsetup runs the live medium's `recab init --mode mutable --root-device` (`tools/recstrap/src/bin/recsetup/plan.rs:667-683`), and its mutable branch calls `partuuid(root_device)` and `check_mounts` on the root's mount source (`tools/recab/src/init.rs:45-47`, `:89-110`). What is true is that a mutable system carries no recab afterwards. So:
  - `backing_partition` (section 7) makes `partuuid` and `check_mounts` work when the root is mounted from `/dev/mapper/luks-...`.
  - The mutable branch gets the same initramfs check as A/B whenever the root partition is `crypto_LUKS`: `# recinit-luks2-v1` in `/init` and `usr/sbin/cryptsetup` in the archive. Refusal: "The root partition is encrypted, but '<initrd>' has no unlock step; the system would not boot. Build the initramfs with a recinit that carries `# recinit-luks2-v1`." Override: `--allow-initramfs-without-unlock` (for a person who will replace the initramfs before the first boot).
  - recfstab writes `/dev/mapper/luks-<partuuid> / ext4 ...` (section 3). The initramfs opens the root; nothing else is needed.
- The `recinit.keymap=` option survives updates on both kinds of install: recab keeps the options of an entry (`entry.rs:99-110`), and `recupdate apply` copies the booted entry's options unchanged (`tools/recupdate/src/boot.rs:13-15`).

### 5. Boot (recinit's installed initramfs)

The template gets one function and three call sites. Shown as shell for clarity:

```sh
# say TEXT: straight to the console. msg() writes to /dev/kmsg
# (init_installed.template:20-26), which the console shows only above the
# printk level; the prompt lowers that level, so text the person must read
# never goes through msg().
say() { busybox echo "initramfs: $1" > /dev/console; msg "$1"; }

# open_luks DEV NAME LABEL MODE [FILE]   (MODE: prompt | key)
open_luks() {
    busybox mkdir -p /run/cryptsetup
    if [ "$4" = key ]; then
        DM_DISABLE_UDEV=1 /usr/sbin/cryptsetup open --key-slot 2 --key-file "$5" "$1" "$2"
        return $?
    fi
    read -r PRINTK_SAVED < /proc/sys/kernel/printk
    busybox echo 1 > /proc/sys/kernel/printk      # keep kernel messages off the prompt
    say "$3 is encrypted. Type its passphrase or the recovery key (keyboard: ${KEYMAP:-us})."
    rc=1
    DM_DISABLE_UDEV=1 /usr/sbin/cryptsetup open --tries 3 "$1" "$2" && rc=0
    if [ "$rc" -ne 0 ] && [ -n "$KEYMAP" ]; then
        say "Trying again with the US keyboard layout."
        busybox loadkmap < /usr/share/recinit/kmaps/us.bmap
        DM_DISABLE_UDEV=1 /usr/sbin/cryptsetup open --tries 3 "$1" "$2" && rc=0
    fi
    busybox echo "$PRINTK_SAVED" > /proc/sys/kernel/printk   # fail() and later msg() lines show again
    return $rc
}
```

The cryptsetup prompt itself goes to the console: the template already runs with stdin, stdout and stderr on `/dev/console` (`:42`). The printk level is restored before any `fail`, so the failure text and the emergency-shell line reach the screen.

1. **Keymap.** `recinit.keymap=<name>` on the command line loads `/usr/share/recinit/kmaps/<name>.bmap` with busybox `loadkmap` before any prompt. Unknown name: a `say` warning, US layout.
2. **Root.** After the root device is found (`:92-120`): if `blkid -s TYPE` says `crypto_LUKS`, the mapping name is `luks-<PARTUUID>` (from `root=`, or from `blkid -s PARTUUID` of the device). `open_luks "$DEV" "$NAME" "The root partition" prompt`; on failure `fail "The root partition could not be unlocked. Reboot to try again; from the live medium, 'cryptsetup open $DEV root' accepts the passphrase or the recovery key."`. Then `DEV=/dev/mapper/$NAME` and the filesystem type is read from it. The rest (`blockdev --setrw`, fsck, `blockdev --setro`, read-only mount, `:122-144`) runs on the mapper unchanged. The read-only mapper is what locks the booted root. The partition underneath is **not** set read-only: `recab passphrase` and the printed `luksAddKey` fix-ups must write its LUKS header, and a read-only partition would refuse them. The filesystem cannot be written through the partition in any useful way anyway: it is ciphertext, and writes there would only destroy data, as with any other root-owned raw write.
3. **`/var` (A/B).** After `STATE_DEV` is found (`:154-165`, the "same partition" check still compares partitions): if it is `crypto_LUKS`, `open_luks "$STATE_DEV" "luks-<state partuuid>" "The /var partition" key {{NEWROOT}}/usr/lib/recab/disk.key`. If the key is missing or refused, `say "The /var partition does not accept this root's disk key; type the passphrase."` and `open_luks ... "The /var partition" prompt`. `/var` is required, so a failure here is `fail` as today. The ext4 check and fsck (`:166-170`) run on the mapper.
4. **Other root (A/B).** After `OTHER_DEV` is found (`:190-206`): if `crypto_LUKS`, `open_luks ... "The other root" key ...`. A failure is a warning and the boot goes on without the other root, like every other-root problem today (`:207-224`). Never a prompt. `blockdev --setrw`, fsck and the mount run on the mapper.
5. If a partition is not `crypto_LUKS`, nothing above happens: a 1.0 disk boots exactly as before.

**After switch_root: the booted system's udev.** The initramfs runs no udev, and it opens the mappings with `DM_DISABLE_UDEV=1`. So the booted system's udev has no database entry for the dm devices. On LevitateOS the locked `device-mapper` package (`levitate-rpm-lock.rhai:42`) brings `10-dm.rules`. Its coldplug branch sends an `add` event with no `DM_UDEV_PRIMARY_SOURCE_FLAG` in the database to `dm_disable` (upstream `10-dm.rules`: `ACTION!="add", GOTO="dm_no_coldplug"` then `ENV{DM_UDEV_RULES_VSN}!="1", ENV{DM_UDEV_PRIMARY_SOURCE_FLAG}!="1", GOTO="dm_disable"`). `systemd-udev-trigger.service` coldplugs with `--action=add`. The device then has no `DM_NAME`, `99-systemd.rules` sets `SYSTEMD_READY=0`, the `dev-mapper-luks…` device unit never becomes active, and `13-dm-disk.rules` makes no `/dev/disk/by-*` links. `var.mount` and `run-recab-other.mount` depend on that device unit. The reviewer is right that this can stop or hold up those mounts. Fix:

- After coldplug, each dm device gets one synthetic `change` event: `udevadm trigger --action=change --subsystem-match=block --sysname-match='dm-*'`, then `udevadm settle`. A `change` event skips the coldplug branch, so `10-dm.rules` sets `DM_NAME`, the `/dev/mapper` link and the flags as for a normal activation, `13-dm-disk.rules` scans the filesystem, and `SYSTEMD_READY` stays unset.
- Owner: `distro/builder/os-recipes/installed-system.rhai`, which already holds the per-init boot mechanisms (`service_file`, `enable`, `:61-77`).
  - systemd (LevitateOS): a drop-in `usr/lib/systemd/system/systemd-udev-trigger.service.d/50-dm-change.conf` with `ExecStartPost=-udevadm trigger --action=change --subsystem-match=block --sysname-match=dm-*` and `ExecStartPost=-udevadm settle`. It runs before `local-fs-pre.target`, as the trigger service does.
  - OpenRC (AcornOS): a service `dm-change` in the `sysinit` runlevel, `depend() { need udev; after udev-trigger; before localmount; }`, running the same two commands. AcornOS's base lock has eudev but no `device-mapper-udev` rules (they are only in the desktop lock, `acorn-apk-desktop-lock.rhai:75`). OpenRC gates nothing on udev readiness, and fstab names `/dev/mapper` nodes that exist without udev (section 3), so the base works either way. The `change` event keeps the udev database right on the desktop, where udisks reads it.
- On a plain disk there is no `dm-*` device, and both run nothing.
- The `encrypted-boot` scenario checks the result (see Verification).

recinit build changes:

- `ROOTFS_TOOLS` becomes `["blkid", "e2fsck", "cryptsetup"]` (`install.rs:59`). recinit copies its libraries through the ELF interpreter as it does for the other two, on either libc. Expected growth: about 5-7 MiB (OpenSSL's libcrypto is most of it). The per-slot ESP budget is 128 MiB (`tools/recpart/src/policy.rs:117`).
- `loadkmap` joins `INSTALL_INIT_APPLETS` (`install.rs:62-87`). The pinned busybox 1.35.0 musl binary (`distro/builder/os-recipes/busybox-static.rhai`) has it; recinit's existing applet check proves it at build time.
- Busybox binary keymaps under `usr/share/recinit/kmaps/`: one per console keymap the install offers (`tools/tui/apps/install/system-setup/src/app/keymaps.ts`). recinit makes them at image build with `loadkeys -b` from the rootfs's `kbd` (both OSes ship `kbd`). If `loadkeys -b` turns out to need a console in the build sandbox, take Alpine's `bkeymaps` data files instead (data, not programs, so no libc question). D8.
- The `/init` gains the marker line `# recinit-luks2-v1`. The README and the `modules.rs` comment change to say dm-crypt is built into the kernel and the unlock uses the rootfs's `cryptsetup`.

### 6. Running system (recab)

All of this is only reached when a partition is `crypto_LUKS`.

- `recab copy` and `recab update` work on the filesystem device of the other root: the open mapping, or, when the initramfs did not open it, recab opens it with `usr/lib/recab/disk.key` of the booted root (`--key-slot 2`). `unlock` (`BLKROSET`), `mounted`, `mount`, and `make_filesystem` (`other.rs:52-121`) take the mapper. `make_filesystem` makes ext4 inside the container; the LUKS header and its keyslots are untouched.
- When the other root's container cannot be opened with the disk key, recab refuses (it never formats LUKS): "Root B does not accept the disk key of root A. Add it with: `cryptsetup luksAddKey /dev/nvme0n1p3 /usr/lib/recab/disk.key --pbkdf pbkdf2 --pbkdf-force-iterations 1000` (asks for the passphrase), then run `recab copy` again." When the header itself is unreadable: "Root B's encryption header is damaged. Make a new one with `cryptsetup luksFormat --type luks2 --label ROOT_B /dev/nvme0n1p3`, add the disk key as above, then run `recab copy`; recab makes the filesystem."
- The "other root is the booted root" check (`ab.rs:143`) and `other_mount` (`ab.rs:50-63`) compare the filesystem device.
- New command `recab passphrase` (A/B). It never uses `luksChangeKey`: that replaces whichever slot the given key opens, so a recovery key typed as "current" would replace the recovery slot and leave the old passphrase working.
  - It asks for the current passphrase or recovery key and checks it against the booted root (`cryptsetup open --test-passphrase`, slots 0 and 1). This proves the person knows a secret; root could skip it, and the docs say so.
  - It asks for the new passphrase twice (same length rule and `--short-passphrase` override as recpart).
  - For each of root A, root B and `/var`, authorized by `usr/lib/recab/disk.key` (slot 2), which the running system already holds: skip the partition when slot 0 already accepts the new passphrase (`--test-passphrase --key-slot 0`); otherwise `cryptsetup luksKillSlot --key-file disk.key DEV 0`, then `cryptsetup luksAddKey --key-file disk.key --key-slot 2 --new-key-slot 0 --pbkdf argon2id DEV -` with the new passphrase on stdin.
  - Between the kill and the add, slots 1 and 2 still open the partition, so no step can lock anyone out. A run that stops half way is finished by running it again with the same new passphrase: done partitions are skipped. On a failure it says which partitions already take the new passphrase and that running the command again finishes the rest.
  - `--recovery-key` does the same for slot 1 with a newly made recovery key and prints it once.
  - The header writes need the partitions writable. The booted root's partition is not set read-only (section 5, step 2), the other root's is writable, and `/var`'s is writable. recab still checks `BLKROGET` on each partition first and, if one is read-only, clears it for the write and sets it back afterwards, so a system booted by an older initramfs works too.
  - On a plain install: "This installation is not encrypted; there is no passphrase to change." D5.
  - The Recab GUI gets a "Change disk passphrase" action: a dialog that hands the passphrases to the command on stdin, so no terminal is needed.
- `recab verify-installation` adds: both roots and `/var` are all LUKS or all plain; both roots hold the same `disk.key`; the key opens `/var` and the other root (`--test-passphrase --key-slot 2`); fstab names the mapper for an encrypted root and `/var`.
- `recab update` checks the initramfs it is about to write for the other root's entry when the roots are encrypted: `# recinit-luks2-v1` and `usr/sbin/cryptsetup`, the same check as `recab init`. A release whose initramfs lacks them is refused before anything is written: "This release's initramfs cannot unlock an encrypted root; the other root would not boot. Nothing was changed." Override: `--allow-initramfs-without-unlock`. `recupdate apply` gets the same check on an encrypted mutable root (`tools/recupdate/src/boot.rs`, before the boot files are copied), with the same text and override.
- `recab status --json` gains `"encryption": "luks2" | "none"` (status schema bump, the GUI accepts the new number only).

Mutable install: `cryptsetup luksChangeKey --key-slot 0 /dev/<root partition>` is the documented way; it asks for the current passphrase. `--key-slot 0` makes a recovery key typed by mistake fail instead of replacing slot 1. One partition, so one command. A new recovery key: `luksKillSlot ... 1`, then `luksAddKey --new-key-slot 1`.

### 7. Shared helpers (target-root)

Two functions in `tools/recstrap/target-root/src/lib.rs`, used by recab, recsetup and recfstab:

- `backing_partition(device)`: for a dm-crypt device (`/sys/class/block/dm-N/dm/uuid` starts with `CRYPT-LUKS2-`), the one device in `/sys/class/block/dm-N/slaves/`; otherwise the device itself. `partuuid()` calls it first, so every existing caller (section "What would break") gets the partition's PARTUUID from a mapper path without being changed.
- `filesystem_device(partition)`: the dm-crypt device in `/sys/class/block/<part>/holders/` when there is one, otherwise the partition. Used where an `rdev` is compared with a mount's `st_dev` (`ab.rs:143`, `installation.rs:149-150`, `other.rs:52-65`, recsetup `plan.rs:805-827`).

### 8. Swap

An encrypted install has no swap partition (refused in section 3). The swap file recpart already supports (`/var/swapfile` on A/B, `/swapfile` on mutable, `manual.rs:815-866`) lives inside the encrypted filesystem. Hibernation is not offered on either OS today and is not part of this design.

### 9. What the user sees

- Installer guide and disk-plan TUI: one page "Encrypt this disk?" with the facts (protects a lost or stolen computer that is switched off; one passphrase at every start; if both the passphrase and the recovery key are lost, the data is gone). Then the passphrase twice, then the recovery key page, which needs a key press "I wrote it down" to go on.
- At boot: one prompt, before the desktop or login.
- On a server without a keyboard: the guide says plainly that an encrypted install needs someone at the console at every start. Remote unlock is not offered.

## Changes by component

| Component | Change |
|---|---|
| `distro/variants/levitate/distro.toml`, `distro/variants/acorn/distro.toml` | add `cryptsetup` to the base packages; regenerate both base locks (`cargo xtask base lock`). |
| `tools/recpart/src/cli.rs`, `types.rs`, `policy.rs`, `plan.rs`, `manual.rs` | `--encrypt`, `--passphrase-file` (one trailing newline stripped, warnings for a wide mode or a disk-backed file), `--short-passphrase`; `encryption` in plan (schema 2), `encrypted` per summary row; refusals for short passphrase, swap partition, formatted home/other. |
| `tools/recpart/src/exec.rs` | LUKS actions in the Format phase; mounts on mappers; rollback closes mappings; `cryptsetup` in required programs; passphrase/recovery/disk-key files under `/run/recpart`; result fields (schema 3). |
| `tools/recpart/src/handoff.rs` | `devices` and `key_file` (schema 3). |
| `tools/recpart/src/preflight.rs` | busy check already covers dm holders; text unchanged. |
| `tools/recinit/templates/init_installed.template` | `say` (console output) and `open_luks` (printk saved and restored, `--key-slot 2` for the disk key); keymap; unlock root, `/var`, other root; the partition under the booted root stays writable; marker `# recinit-luks2-v1`. |
| `tools/recinit/src/install.rs`, `installed.rs`, `modules.rs`, `README.md` | `cryptsetup` in `ROOTFS_TOOLS`; `loadkmap` applet; kmaps; marker constant; comments. |
| `tools/recstrap/target-root/src/lib.rs` | `backing_partition`, `filesystem_device`; `partuuid` through `backing_partition`. |
| `tools/recstrap/src/bin/recsetup/plan.rs` | device comparison through the helpers; `--disk-key` and `recinit.keymap=` passed on. |
| `tools/recstrap` (recfstab) | a dm-crypt source is written as its `/dev/mapper/luks-<partuuid>` path. |
| `distro/builder/os-recipes/installed-system.rhai` | the dm `change` trigger after coldplug: systemd drop-in for `systemd-udev-trigger.service`, OpenRC service `dm-change` in `sysinit`. |
| `tools/recupdate/src/boot.rs` | unlock-capability check of the new initramfs on an encrypted mutable root, with override. |
| `tools/recab/src/other.rs`, `ab.rs`, `installation.rs`, `init.rs`, `fstab.rs`, `immutable.rs`, `update.rs` | filesystem device everywhere; open with disk key (`--key-slot 2`); refusals; `--disk-key`; initramfs capability check in `init` (A/B and mutable) and `update`; mapper fstab lines. |
| `tools/recab/src/main.rs` (+ new `passphrase.rs`) | `recab passphrase` (kill and add slot 0 or 1, authorized by the disk key, rerunnable; read-only flag lifted for header writes); `verify-installation` checks; status `encryption`. |
| `tools/recab/REQUIREMENTS.md`, `README.md` | the disk key file in `usr/lib/recab/`; `passphrase`; encrypted roots in REQ for copy (header kept, filesystem remade inside). |
| `tools/tui/apps/install/disk-plan` | encryption page, passphrase entry, recovery-key page; generated types. |
| `tools/gui/recab` | status schema; "Change disk passphrase". |
| `docs/content` (`03-installation-disk.ts`, `05-rec-tooling/10-recpart.ts`, `07-post-installation.ts`, `08-troubleshooting.ts`) | install steps, passphrase change (root on the running system can reset it), recovery from the live medium, `luksHeaderBackup`, replacing the disk key from the live medium, the keymap fact. |
| `docs/website/src/releases/` | notes of the release that carries this. The 1.0 notes stay as published. |
| `distro/contract` | installed-initramfs check: `usr/sbin/cryptsetup` and the marker present. |
| `distro/contract/src/registry.rs`, `testing/install-tests/src/scenarios/` | new scenarios (below). |

## Installed 1.0 systems

- **They keep working.** A 1.0 disk has no `crypto_LUKS` partition, so the new initramfs takes the plain path. The ordinary update (A/B: `recab update`; mutable: `recupdate apply`) brings `cryptsetup`, the dm `change` trigger (a no-op without dm devices) and the new `recupdate` into the root through `base.tar.zst`, and the larger initramfs onto the ESP. The new initramfs keeps `# recab-immutable-v4`, so the 1.0 recab's check (`installation.rs:174-183`) accepts it. Nothing on the disk changes.
- **recab is not delivered by an update today.** It is a live-medium tool copied in at install (Constraints). A 1.0 A/B system keeps the 1.0 recab through every update. That does not matter for the plain path: the 1.0 recab handles a plain disk as before. It does matter for encrypted installs made later: an install from the first encrypting ISO gets that ISO's recab, and without a delivery route it keeps it forever, so later recab fixes to encryption handling (passphrase, copy, verify) never reach it.
  - The route is the cross-cutting decision "recab into the base" (topic 14 section 0 and D9; topic 24 D5): recab moves from `ToolLayer::Overlay` to `ToolLayer::Rootfs` (`live_tools.rs:47`), and the 1.0 Recipe already replaces an unowned base path outside `etc/` (`tools/recipe/src/system.rs:809-820`). This design needs nothing extra from it. D11 records the dependency.
  - Without it, a recab fix reaches an encrypted system only by a reinstall (keeping `/var/home`), or by copying `/usr/bin/recab` from the newer medium into the other root at `/run/recab/other/usr/bin/recab` and running `recab copy` after booting it. The release notes of any release that changes recab must say which.
- **The new self-checks start late.** The first update of any system runs the old `recab update` or `recupdate apply`, without the initramfs unlock check of section 6. That is harmless: a 1.0 system is plain, and every initramfs from the first encrypting release on carries the unlock step.
- **They do not become encrypted by an update.** Encrypting an existing filesystem means rewriting every block of three partitions, one of them (`/var`) always in use. The supported way is a **documented reinstall**: copy `/var/home` (and `/var/roothome`) to an external disk, install the new release with encryption, restore the homes. The post-installation docs and the release notes give the exact commands (`rsync -aHAX`), and say which settings to note first (Wi-Fi, users), because a reinstall does not keep them.
- In-place conversion is possible with `cryptsetup reencrypt --encrypt --reduce-device-size 32M` from the live medium (after shrinking each ext4 by 32 MiB), followed by adding the keyslots, the disk key and the fstab lines. It is not offered in this step; D6.

## Verification

Nothing below exists yet. No unit tests. All are local VM scenarios (libvirt session domains) run with `cargo xtask`, on LevitateOS and AcornOS, with fail-before checks inside them. CI runs only its quick checks (compile, typecheck, `cargo xtask gen` output up to date).

- **Runtime self-checks (in the tools, every build and run):** recinit refuses to write an installed initramfs whose `/init` lacks `# recinit-luks2-v1` or whose archive lacks `usr/sbin/cryptsetup` and its libraries, next to its existing applet check; the `distro/contract` installed-initramfs check does the same for the product. recab `init`/`update` and `recupdate apply` refuse an initramfs without the unlock step on an encrypted root (sections 4 and 6).
- **`install-encrypted` (new, A/B and mutable):** install with `--encrypt --passphrase-file` over the serial console. Fail-before: first run `recpart plan` with an encrypted layout that has a swap partition, one with a formatted `home`, and a 5-character passphrase; each must refuse with its stated text (the last must pass with `--short-passphrase`). Then the real install. Check: `blkid` says `crypto_LUKS` for root A, root B and `/var` (mutable: root), with header labels `LUKS_*` and `blkid -t LABEL=ROOT_A` naming one device; `cryptsetup luksDump` shows keyslots 0-2 (mutable: 0-1); `usr/lib/recab/disk.key` is 0400 in both roots and identical; fstab names the mappers (mutable included); the apply output carried a recovery key, and that key, typed without spaces, opens slot 1; `/run/recpart/passphrase-<disk>` and `recovery-<disk>` are gone and the TUI's `/run/install/passphrase` too; a passphrase file written with a trailing newline unlocks with the passphrase typed at the prompt; `recab verify-installation` ends with `PASSED`. Mutable fail-before: `recab init --mode mutable` with a 1.0 initramfs (no unlock marker) refuses with the stated text.
- **`encrypted-boot` (new):** boot the installed disk. The test types the passphrase at the initramfs prompt over the serial console. Check: the prompt line ("The root partition is encrypted…") appears on the console; one prompt only; `/var` and `/run/recab/other` mounted; the booted root's mapper read-only and its partition writable. After boot, for at least two minutes: `systemctl is-active` reports `dev-mapper-luks\x2d<state>.device`, `var.mount` and `run-recab-other.mount` active (LevitateOS); `/dev/disk/by-uuid/<ext4 uuid of /var>` exists (LevitateOS, and AcornOS desktop); `findmnt /var` still mounted (both). Fail-before for the udev step: boot once with the drop-in masked (`systemctl mask` from the other root before the boot) and record that the device unit stays inactive; that shows the check catches the problem. Then: three wrong passphrases, then the US-layout retry with its line on the console, then the emergency shell with the stated text visible; reboot and unlock with the recovery key.
- **`encrypted-keymap` (new):** install with keymap `de` and a passphrase containing `z` and `y`. At the prompt, type with `virsh send-key` scancodes (serial input bypasses keymaps). Unlocks with the German layout; the US retry is not needed. The recovery key typed the same way also unlocks.
- **`other-root` (extend `scenarios/other_root.rs`):** on an encrypted install, the existing checks pass; then damage root B's ext4 superblock so `recab copy` recreates it: the LUKS header survives and root B boots. Remove keyslot 2 from root B: `recab copy` refuses with the stated text, `luksAddKey` as printed fixes it.
- **`encrypted-passphrase` (new):** `recab passphrase` given the **recovery key** as the current secret changes the passphrase: both roots boot with the new passphrase, the old passphrase is refused on all three partitions, and the recovery key still opens slot 1 (this is the fail-before for the `luksChangeKey` bug: the old design would leave the old passphrase working and the recovery key gone). Then interrupt a run after the first partition (kill the process) and run it again: it finishes, and all three take the new passphrase. The booted root's header write succeeds with the partition as the initramfs left it. `--recovery-key` replaces the recovery key.
- **`update-plain-1.0` (new, or shared with topic 01's `machine-state-1.0`):** install from the published 1.0 medium (unencrypted), update to the candidate release, boot both roots. Proves the new initramfs and recab leave plain disks working.

## Owner decisions

- **D1** Scope on A/B: encrypt both roots and `/var`, or `/var` only. **Recommended: both roots and `/var`.** The roots held settings in 1.0 and may hold them until topic 01 lands; the key file makes the extra cost one key slot per root.
- **D2** Default: is encryption on unless the user says no? **Recommended: the disk-plan TUI asks on its own page with "encrypt" pre-selected; `recpart` on the command line encrypts only with `--encrypt`** (scripts and VM tests stay explicit).
- **D3** Recovery key: generate one at install and show it once, or passphrase only. **Recommended: generate and show it once**, modhex, stored nowhere.
- **D4** TPM2 automatic unlock: now or after the signed boot chain. **Recommended: after `12-uefi-boot-chain-and-secure-boot`**, as a separate design; until then, passphrase only.
- **D5** Passphrase change: a `recab passphrase` command (A/B) plus a GUI action, or documented `cryptsetup` commands only. **Recommended: `recab passphrase`** (three partitions must change together; kill and re-add slot 0 authorized by the disk key, rerunnable); `cryptsetup luksChangeKey --key-slot 0` documented for mutable.
- **D6** Installed 1.0 systems: documented reinstall only, or also an in-place conversion tool. **Recommended: documented reinstall for the first release with encryption;** decide on a conversion tool (`cryptsetup reencrypt` driven from the live medium) only if users ask.
- **D7** Discards (TRIM) on encrypted partitions. **Recommended: allowed.** Better SSD speed and life; the cost is that the pattern of free blocks is visible, not their content.
- **D8** Keymap at the unlock prompt: bundled busybox keymaps chosen by `recinit.keymap=`, or US layout only. **Recommended: bundled keymaps with a US retry.** A passphrase typed on a German or French keyboard otherwise fails at the first boot.
- **D9** Encrypted extra partitions (a separate `/home`, swap partitions) in manual layouts. **Recommended: refused in this step** with the stated way forward; revisit with a list of extra partitions the initramfs opens with the disk key if users ask.
- **D10** Replacing the disk key: a documented live-medium procedure only, or a `recab passphrase --new-disk-key` command. **Recommended: the documented procedure for now.** On a running A/B system the booted root is read-only, so recab can write the new key only into the other root; a command would have to keep both keys valid until the next copy, which adds a state recab must track. Revisit if users ask.
- **D11** Delivery of recab to installed systems. **Recommended: take the shared "recab into the base" decision (topic 14 D9, topic 24 D5) before the first encrypting release.** Without it, encrypted installs keep their install medium's recab, and recab fixes reach them only by reinstall or a manual copy.

## Dependencies and size

- Needs: none to start. Works with or without `01-per-machine-state`; once 01 lands, the shared settings on `/var` are covered by the encrypted `/var` with no further change.
- Related: `12-uefi-boot-chain-and-secure-boot` (Secure Boot, signed kernel and initramfs; the ACO-10 Secure Boot part; prerequisite for D4 TPM2 unlock). Any update-path topic that changes `recab update` must keep using the filesystem device for the other root.
- Unblocks: TPM2 unlock (after 12); listing "disk encryption" as supported in the release notes of both OSes.
- Size: **L.** recpart (format, rollback, schemas, refusals), recinit (template, tools, keymaps), target-root helpers, recfstab, recab (device handling, init, update check, passphrase, verify), recupdate (initramfs check), the dm trigger in `installed-system.rhai`, recsetup, the disk-plan TUI, the Recab GUI, docs, two package additions, five VM scenarios on two OSes. The keymap bundling (D8) and the GUI action are the parts that can be deferred.

## Review response

- udev in the booted system does not treat the initramfs-opened dm devices as ready (major). **Accepted.** Checked against `10-dm.rules` (coldplug `add` without a db entry goes to `dm_disable`), `99-systemd.rules:27` and `systemd-udev-trigger.service` (`--action=add`). Added a synthetic `change` trigger after coldplug on both inits in `installed-system.rhai` (section 5, "After switch_root"), fstab names `/dev/mapper` paths on every install including mutable (section 3), and `encrypted-boot` checks the device unit, `var.mount`, `run-recab-other.mount` and the by-uuid link, with a fail-before boot.
- Prompt and failure text go through `msg()` to `/dev/kmsg` after printk is set to 1, and `$WHAT` is never set (major). **Accepted.** Confirmed at `init_installed.template:20-26`. Added `say()` that writes to `/dev/console`; `open_luks` saves and restores the printk level before returning, so `fail()` text shows; the label is a parameter set at each of the three call sites.
- `recab passphrase` with `luksChangeKey` replaces the recovery slot when given the recovery key; partial changes leave mixed passphrases (major). **Accepted.** It now kills and re-adds slot 0 (or 1), authorized by the disk key in slot 2, skips partitions already done, and finishes on a rerun. The mutable doc uses `luksChangeKey --key-slot 0`. `encrypted-passphrase` tests the recovery-key case and an interrupted run.
- The booted root's partition set read-only blocks header writes (major). **Accepted.** The partition under the booted root is no longer set read-only; the read-only mapper locks the filesystem. recab also lifts and restores `BLKROSET` around header writes when it finds a partition read-only. Checked in `encrypted-boot` and `encrypted-passphrase`.
- Disk-key opens name no keyslot and run argon2id twice first (minor). **Accepted.** Every disk-key open and test uses `--key-slot 2` (sections 2, 5, 6).
- `-` in the recovery key moves between layouts (minor). **Accepted.** The keyslot holds the 64 letters only; the screen groups them with spaces and says to type only the letters.
- "A mutable install uses no recab" is wrong (minor). **Accepted.** recsetup runs `recab init --mode mutable` (`plan.rs:667-683`, `init.rs:45-47`). Text corrected; the mutable branch gets the unlock-capability check with an override.
- LUKS header and ext4 share a label (minor). **Accepted.** Header label is `LUKS_<role>`; the sentence is fixed and `install-encrypted` checks one match.
- Disk key never changes; length gate has no override (minor). **Partly accepted.** Length gate: `--short-passphrase` added. Disk key: a documented live-medium rotation procedure and `luksHeaderBackup` in the recovery docs; a recab command is declined for now because the booted root is read-only, so recab cannot rewrite its own copy of the key on a running system (D10).
- Passphrase-file handling under-specified; newline rule fragile (minor). **Accepted.** recpart strips one trailing newline and refuses inner newlines and NULs; it copies the file and never deletes the caller's; the TUI writes `/run/install/passphrase` (tmpfs, 0600) and deletes it when apply returns; a wide mode or disk-backed file gets a warning.
- Brief: recab ships outside `base.tar.zst`. **Accepted.** "Installed 1.0 systems" now says that an update does not deliver recab, why the plain path does not need it, what that means for later encrypted installs, and names the shared delivery decision (D11) and the manual route without it.
- Brief: no unit tests. **Accepted.** The CI unit-test line is gone. Plan and refusal checks moved into `install-encrypted` as fail-before steps; build-time and run-time self-checks in recinit, the contract, recab and recupdate replace the rest.
