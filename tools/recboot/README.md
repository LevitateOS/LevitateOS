# recboot

recboot owns what is on the EFI system partition (ESP) besides the boot
entries, and the firmware variables of both:

- systemd-boot in `EFI/<ID>/systemd-boot<arch>.efi` and its previous copy
  `EFI/<ID>/systemd-boot<arch>.efi.previous`;
- the firmware's fallback path `EFI/BOOT/BOOT<ARCH>.EFI`, only while it is
  absent or holds this OS's loader;
- the firmware boot entries (`Boot####`, `BootOrder`): one for the loader and
  one for its previous copy, first in the boot order;
- systemd-boot's own variables (`LoaderEntryDefault`, `LoaderEntryOneShot`,
  `LoaderEntrySelected`), written through efivarfs and nowhere else;
- the ESP checks (mounted, vfat, ESP partition type) and the private mount
  (`umask=0077`).

The boot entries stay with their writers: recab writes the A/B entries,
recupdate the mutable ones. Both link this crate as a library. recboot is a
base tool of both OSes, so every update brings its newest copy to every
installed system, in both install modes. It never runs `bootctl` or
`efibootmgr`.

## Commands

```sh
recboot status [--json]                 # the ESP, the loaders, the fallback, the firmware entries
recboot refresh [--after-boot] [--json] # put the root's systemd-boot on the ESP when newer
```

`refresh` compares the booted root's `usr/lib/systemd/boot/efi/systemd-boot<arch>.efi`
with the ESP's: a newer one replaces it (the old one becomes `.previous`, the
fallback follows when it is ours), the first run moves recab 1.0's
`EFI/systemd/` loader into `EFI/<ID>/` and removes the old copy, and the
firmware entries are written again. It never downgrades. With
`--after-boot` it first waits (polling every 10 seconds, at most 30 minutes)
until the entry this boot started from is the boot default: a loader is only
replaced after a proven boot; when that never happens it changes nothing
(`loader: waited`). It also rewrites a mutable 1.0 system's ESP fstab line
(`fmask=0022,dmask=0022`) to `umask=0077` once.

The `recboot-refresh` service (`dist/recboot-refresh.service` for systemd,
`dist/recboot-refresh.openrc` for OpenRC) runs `recboot refresh --after-boot`
once per boot, after `recab-started`, on systems started through UEFI.

`refresh --json` prints `{schema_version, loader, firmware_entry, notes}`:
`loader` is `current`, `updated`, `migrated`, `waited` or `failed: <text>`;
`firmware_entry` is `ok`, `cannot-write: <text>` or null. A refusal exits 21.

## Which loader files are this OS's

A file counts as this OS's when it is the loader or `.previous` in
`EFI/<ID>/`, or its SHA-256 is listed for this OS in `shipped-loaders`
(`<sha256> <ID> <release> <file> <version>`). Another system's fallback loader
is never overwritten; `recab init --take-fallback` (and recsetup's
`--take-fallback`) moves it aside as `BOOT<ARCH>.EFI.<ID>-saved` first. The
release step refuses a release whose systemd-boot is not listed and prints the
line to add (`LEVITATE_ALLOW_UNLISTED_LOADER=1` overrides for a test build).

## Code

| File | |
|---|---|
| `src/esp.rs` | the ESP checks, at install level (refusals) and running level (warnings) |
| `src/vars.rs` | EFI variables through efivarfs |
| `src/firmware.rs` | `Boot####` load options (encode, decode) and `BootOrder` |
| `src/loader.rs` | the loader layout, ownership, install, refresh, the private ESP |
| `src/pe.rs` | reading systemd-boot's version from its `.sdmagic` section |
| `src/os.rs` | the os-release `ID` and `NAME` |
| `src/main.rs` | the CLI |
