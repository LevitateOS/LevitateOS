# EmberOS variant

EmberOS is the headless server edition of the LevitateOS family. It is an independent operating system whose userland is built from Rocky Linux 10 RPM packages: glibc and systemd, the LTS kernel line, no desktop environment, with Recipe for software and recab (A/B) or recupdate (mutable) for system updates.

- `distro.toml`: the variant contract. It holds the identity, headless server profile (`desktop = "none"`, `kernel_line = "lts"`), satin-red colours in light and dark mode (`[look.light]`, `[look.dark]`), Rocky Linux 10 package sources, and default server Recipe groups.
- `kconfig`: the LTS kernel options of this variant, applied after `../_shared/kconfig`.
- `branding/`: `logo-*.svg`, the sculpted ember mark (24px and 16px, ink and paper). Headless variants carry no desktop wallpapers.
- `keys/`: the Rocky Linux 10 RPM signing key that `base.signing_key` names.
