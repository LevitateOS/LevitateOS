# LevitateOS

[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](LICENSE)

This repository builds four operating systems, LevitateOS, EmberOS, AcornOCI
and AcornOS, and the tools they are made with.

## 1. What this is

LevitateOS, EmberOS, AcornOCI and AcornOS are independent operating systems.
Their userlands are built from Fedora 45 RPM packages (LevitateOS), Rocky Linux
10 RPM packages (EmberOS) and Alpine 3.25 APK packages (AcornOCI and AcornOS).
Those package sets are our parts supplier and nothing more. The
kernel (built from pinned source), the installer, the `rec*` tools, A/B booting
and Recipe are our own. `dnf` and `apk` never run, here or on an installed
system.

What differs is declared in each variant's `distro.toml`
([LevitateOS](distro/variants/levitate/distro.toml),
[EmberOS](distro/variants/ember/distro.toml),
[AcornOS](distro/variants/acorn/distro.toml)). AcornOCI is built from AcornOS's:

| | LevitateOS | EmberOS | AcornOCI | AcornOS |
| --- | --- | --- | --- | --- |
| Packages | Fedora RPM | Rocky Linux RPM | Alpine APK | Alpine APK |
| C library | glibc | glibc | musl | musl |
| Init | systemd | systemd | none is started | OpenRC |
| Admin tool | sudo (sudo-rs) | sudo (sudo-rs) | none (starts as root) | doas |
| Desktop | Plasma | none (headless server) | none (container) | LXQt |
| Kernel line | latest | LTS | the host's | LTS |

LevitateOS is the daily-driver workstation: software built for mainstream
Linux runs on it. EmberOS is the headless server: no desktop environment or
login screen at all, administered over SSH, with `recweb` (the `web-console`
group) as its web console. AcornOCI is the container system: an OCI image for a
container engine, with one root and nothing that boots
(`cargo xtask build container acorn`). AcornOS is the small, strict desktop
system: the fewest parts that do the job. LevitateOS, EmberOS and AcornOS each
ship one release ISO.

### Why it exists

It began with Recipe. On most systems a new version of a program reaches you when
a maintainer has packaged it. We wanted the update the day it came out, so we made
a package manager whose recipes your own coding agent can write and update, and
then an operating system around it.

That meant letting an AI agent administer the computer, as root. An agent will get
something wrong one day, and you must be able to undo it. So the system has two root
partitions, A and B. The one you are running is locked; the agent changes the other
one, and you restart into it. If it is broken, you go back to the root you came from.
If it works, it becomes the default, and the root you came from keeps the previous
system until you decide to bring it up to date with `recab copy`.
[`recab`](tools/recab) looks after the two roots. Only the root filesystem exists
twice: files in your home folder and settings in `/etc` are shared by both roots, so
it protects the system, not your documents.

## 2. Recipe

Software is acquired, built, installed and removed through Recipe
([`tools/recipe`](tools/recipe)). There is no other package manager on any
system.

A recipe is a readable Rhai file that says where a program comes from, how it
is built and what it needs. You can read it before you run it.
Recipes that start programs run in an isolated Ginux domain. The others run on
the host. Ginux is Greg Kurtzer's upstream project
([`gmkurtzer/ginux`](https://github.com/gmkurtzer/ginux)), which we follow; our
fork is [`tools/ginux`](tools/ginux).

Every install is either for me or for everyone:

- For me: the program goes into that user's own store. It works at once, without a
  restart, and neither root is changed.
- For everyone: the program is installed into the system. On an A/B
  installation that change is written into the other root (see below), never
  into the booted one, and is there after a restart into that root.

The recipe catalog is [`recipes/`](recipes/). The recipes that build the
operating systems themselves are in
[`distro/builder/os-recipes/`](distro/builder/os-recipes/). Both use the same
format: see [`tools/recipe/WRITING_RECIPES.md`](tools/recipe/WRITING_RECIPES.md)
and [`docs/package-recipe-format.md`](docs/package-recipe-format.md).

Software that ships above the minimal base, the desktop included, is
installed through Recipe too, so it can be removed or swapped like any other.
The installer installs the default set; see section 7 for the state of things.

## 3. The two roots

An A/B installation has two root filesystems, root A and root B
([`tools/recab`](tools/recab)).

- The booted root is locked: it is mounted read-only.
- The other root is unlocked. System changes are written there.
- Boot into the other root and the roles swap.

`recab copy` makes the other root a copy of the booted root, which discards
whatever was in it. `recab boot-other` starts the other root once. The boot
default is the root that last finished starting, so a root that fails to start
is left behind and the machine boots the previous one.

A mutable installation has one root. `recab` is installed there, but its A/B
commands and services do not run; the system is updated by the Updater app
(`recupdate apply`).

## 4. Installing

The ISO boots into the install screen: a root terminal on the left and the
installation guide on the right. The guide offers the helper apps
(`disk-plan`, `base-system`, `system-setup`) or the manual commands. Use one or
the other: when a helper has done a step, the manual section for it says to
skip it.

Running the helpers is not an installed system. A system counts as installed
when boot files and boot entries exist on the EFI partition and the
verification has passed. The same pages are in [`docs/content`](docs/content)
and on the website.

## 5. Where things are

| Path | What is there |
| --- | --- |
| [`distro/builder`](distro/builder) | Builds products: rootfs, EROFS images, ISOs. Holds `os-recipes/` and the install screen's split pane. |
| [`distro/contract`](distro/contract) | The variant contract: its types, the loader and the product and scenario registry. |
| [`distro/variants`](distro/variants) | `levitate`, `acorn` and `ember`: one `distro.toml`, kernel config and branding each. |
| [`tools/recipe`](tools/recipe) | Recipe. |
| [`tools/ginux`](tools/ginux) | Ginux, the isolation Recipe runs programs in (upstream's project, our fork). |
| [`tools/recab`](tools/recab) | The two roots. |
| [`tools/recstrap`](tools/recstrap), [`tools/recpart`](tools/recpart) | Install tools: extract the system and configure boot; plan and apply partitions. |
| [`tools/recinit`](tools/recinit), [`tools/recuki`](tools/recuki), [`tools/reciso`](tools/reciso) | Build the initramfs, unified kernel images and the ISO. |
| [`tools/recqemu`](tools/recqemu), [`tools/recguest`](tools/recguest), [`tools/recshuttle`](tools/recshuttle) | Scenario VMs under libvirt, the guest agent, and the SSH transport to a guest. |
| [`tools/reclogin`](tools/reclogin) | The login screen of the desktop OSes, installed by the `login-screen` group recipe (written, not built into an image yet; see [`docs/reclogin.md`](docs/reclogin.md)). EmberOS has no login screen. |
| [`tools/gui`](tools/gui) | The Qt desktop apps: Recipe, Recab, Recdirstat (in `disk/`) and Updater. |
| [`tools/recupdate`](tools/recupdate) | Checks for, downloads and (on a mutable installation) applies a release. |
| [`tools/tui`](tools/tui) | The terminal apps of the live ISO and installer. |
| [`testing/install-tests`](testing/install-tests) | Boot and install scenarios. |
| [`testing/ginux-boot`](testing/ginux-boot) | Boots an OS root under Ginux and judges its startup. |
| [`recipes`](recipes) | The software catalog. |
| [`docs`](docs) | Design notes, the product handoff, `content` (live docs) and `website`. |
| [`xtask`](xtask) | `cargo xtask`, the front door for every workflow. |

Several of these are Git submodules (see `.gitmodules`); each has its own
README.

## 6. Working here

Everything runs through `cargo xtask`; `just` has a short alias for each
command. `cargo xtask --help` lists them. The ones you will use:

```sh
cargo xtask setup                         # once: QEMU tools, firmware, SSH key
cargo xtask doctor                        # what is missing, and the command that fixes it
cargo xtask check                         # quick checks: cargo check, generated files, TypeScript
cargo xtask check tui                     # the terminal apps
cargo xtask build release <distro>        # the release ISO
cargo xtask test all <distro>             # the scenarios
cargo xtask status <distro>               # which scenarios pass, fail or are stale
```

`<distro>` is `levitate`, `acorn` or `ember`. With `just`: `just check`, `just build
...`, `just test ...`, `just website-dev`.

Image, kernel and ISO builds take hours. They happen only when the owner asks
for one; a change to a declaration is done when it is edited and committed.
Read [`AGENTS.md`](AGENTS.md) for the working rules, and
[`docs/product-handoff.md`](docs/product-handoff.md) before changing the
installer, recab, Recipe, the desktop apps or public wording about the OSes.
[`xtask/README.md`](xtask/README.md) says what xtask owns.

## 7. State of things

EmberOS and AcornOCI are in development in source (not yet published).
LevitateOS 1.0 and AcornOS 1.0 were published on 2026-11-18 at
[`LevitateOS/releases`](https://github.com/LevitateOS/releases), systems have
been installed from them, the source store
[`LevitateOS/sources`](https://github.com/LevitateOS/sources) exists (the 1.0
source backfill is incomplete), and the website is live at
[levitateos.org](https://levitateos.org). 1.0 is a preview: on the
default A/B install `/etc` is read-only, so Wi-Fi networks, passwords, users,
printers, the time zone and the host name cannot be saved from the running
system; guest login without a password is on; and there is no CPU microcode,
disk encryption, Secure Boot, swap or zram. The
[1.0 release notes](https://levitateos.org/releases/levitateos/1.0/) list every
limit.

Work since 1.0 is in source and not in a release:

- `/etc` is writable on A/B: one shared settings layer stored on `/var`, a
  "shipped settings" boot entry per root, and `recab settings restore`.
- Guest login is off by default, and the guest's polkit rule sorts before
  every other rule.
- The release-media gate keeps the test SSH hook and the forced `video=`
  token out of release images.
- The update chain has signed channel freshness and expiry, a list of
  withdrawn keys, `recab` guards against overwriting the other root, a publish
  gate that refuses without a clean gate report, and provenance checks.
- `recab`, the Recab app and the Updater app are in the base, so updates
  deliver them; `recab` is present on both kinds of installation and its A/B
  commands run only on an A/B one.
- [`docs/support-policy.md`](docs/support-policy.md) states the support period,
  the release cadence and the target time to fix a problem.

None of that has run on a booted image yet, and 1.1 is not published. A
LevitateOS 1.0 system is behind on Fedora and Firefox fixes, because Firefox's
own updater is off and the browser and the base change only with a signed
release. [`docs/production-readiness-audit-levitateos-2026-12-09.md`](docs/production-readiness-audit-levitateos-2026-12-09.md)
records what is still open, and [`docs/release-readiness.md`](docs/release-readiness.md)
gives the release procedure.

Not there yet:

- LevitateOS 1.1 and AcornOS 1.1, and no process that schedules the next
  release.
- CPU microcode, disk encryption, Secure Boot, swap or zram.
- A recipe for NVIDIA's proprietary driver.

## 8. Credits and licences

- Ginux is Greg Kurtzer's project, [`gmkurtzer/ginux`](https://github.com/gmkurtzer/ginux).
  The `.hdae` skills come from his [`gmkurtzer/hdae`](https://github.com/gmkurtzer/hdae).
- Fedora, Alpine and Rocky Linux supply the packages the three userlands are built from.
- Our code is MIT OR Apache-2.0: [`LICENSE`](LICENSE) explains what is under
  which licence, with [`LICENSE-MIT`](LICENSE-MIT),
  [`LICENSE-APACHE`](LICENSE-APACHE) and the other texts in
  [`LICENSES/`](LICENSES). Built images contain packages under their own
  licences.

Website: [levitateos.org](https://levitateos.org).
