# AcornOS variant

AcornOS is the small, strict system: the fewest parts that do the job. Its userland is built from Alpine 3.25 APK packages: musl, OpenRC, LXQt as the desktop, the LTS kernel line.

- `distro.toml`: the variant contract. It holds the identity, the profile (init, libc, admin tool, desktop, kernel line, and the mode the desktop starts in), the colours in light and dark mode (`[look.light]`, `[look.dark]`), the package sources, and what the live and installed systems add to the shared lists. Its shape is `distro_contract::ConformanceContract`; `distro_contract::load` reads and validates it.
- `kconfig`: the kernel options of this variant, applied after `../_shared/kconfig` (the kernel policy both variants share).
- `branding/`: `wallpaper-light.jpg` and `wallpaper-dark.jpg` (3840x2160), the desktop background in each mode, and `logo-*.svg`, the mark for the start button (24px and 16px, ink and paper). See [docs/desktop-theming.md](../../../docs/desktop-theming.md).
- `keys/`: the Alpine package signing keys that `distro.toml` names.

When a program crashes, `/var/log/messages` says which one, by which signal and where in the program (`grep 'crash-record:' /var/log/messages`). The full report and the core for `gdb` are in `/var/lib/crashes`, for root only, for 14 days and up to 1 GiB.
