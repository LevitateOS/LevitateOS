# LevitateOS

**Your AI is the package maintainer. A/B roots are the safety net.**

LevitateOS is a Linux workstation that your own AI agent runs, maintains and
administers. You say what you want, and it does the work. When it gets the
system wrong, you restart into the one that worked.

<!-- Demo: an agent breaks the other root, it fails to start, the machine boots back. About 30 seconds. -->

**[Download LevitateOS](https://levitateos.org/releases/levitateos/1.4/)** ·
[Website](https://www.levitateos.org/) ·
[How the two roots work](#3-the-two-roots) ·
[Write a recipe](tools/recipe/WRITING_RECIPES.md)

## Why you'd want it

- **New software the day it comes out.** Your agent writes or updates the
  recipe, so you don't wait for a distribution to package it. A recipe is a
  short file you can read before you run it.
- **A way back from a bad change.** The root you're running is mounted
  read-only. System changes go into the other one, and if it fails to start,
  the machine goes back to the previous one.
- **Any agent, or none.** Use Claude Code, Codex, OpenCode or another. None of
  our tools calls a model, and you can do everything by hand.
- **A normal desktop.** KDE Plasma, Firefox and mainstream Linux software, each
  installed through Recipe, so you can remove or swap any part.

## How it feels

```sh
recipe install claude-code   # install the agent you like
claude                       # start it, and tell it what you want
recab boot-other             # use the changed root at the next restart
recagent stop                # end every agent of yours at once
```

The two roots protect the system. Your home folder and `/etc` are shared by
both, so keep backups of your files.

This repository also builds EmberOS (server), AcornOS (small desktop), AcornOCI
(container) and BLOODLOSS. If you like where this is going, a star helps other
people find it.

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
[AcornOS](distro/variants/acorn/distro.toml),
[BLOODLOSS](distro/variants/bloodloss/distro.toml)). AcornOCI is built from AcornOS's:

| | LevitateOS | BLOODLOSS | EmberOS | AcornOCI | AcornOS |
| --- | --- | --- | --- | --- | --- |
| Packages | Fedora RPM | Fedora RPM | Rocky Linux RPM | Alpine APK | Alpine APK |
| C library | glibc | glibc | glibc | musl | musl |
| Init | systemd | systemd | systemd | none is started | OpenRC |
| Admin tool | sudo (sudo-rs) | sudo (sudo-rs) | sudo (sudo-rs) | none (starts as root) | doas (plus sudo-rs for AI marks) |
| Desktop | Plasma | Plasma (Blood look) | none (headless server) | none (container) | LXQt |
| Kernel line | latest | latest (LevitateOS's) | LTS | the host's | LTS |
| Our tools | Rust (`tools/`) | Blood (`blood/`) | Rust (`tools/`) | Rust (`tools/`) | Rust (`tools/`) |

LevitateOS is the daily-driver workstation: software built for mainstream
Linux runs on it. BLOODLOSS is a desktop system built on the same Fedora 45
base and kernel as LevitateOS, with our own tools written in Blood (`blood/`)
and a black, bone, and red look. EmberOS is the headless server: no desktop environment or
login screen at all, administered over SSH, with `recweb` (the `web-console`
group) as its web console. AcornOCI is a small base image for any container:
musl, BusyBox, Recipe, recmcp and recagent. When its disk fills up, your agent
starts by itself and repairs it. It has one root and nothing that boots
(`cargo xtask build container acorn`). AcornOS is the small, strict desktop
system: the fewest parts that do the job. LevitateOS, BLOODLOSS, EmberOS and
AcornOS each ship one release ISO.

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

On LevitateOS, EmberOS, AcornOS and AcornOCI, `recagent run` ([`tools/recagent`](tools/recagent)) starts
your agent with root, and `recagent stop` ends every agent of yours at once.
[`recmcp`](tools/recmcp) gives an agent tools to install software and look after the
system.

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

The shipped recipes are in [`recipes/`](recipes/), a starting set, not a gate.
Write a recipe in your own folder ([`recipe source add --path FOLDER`](tools/recipe/README.md)),
pass one `.rhai` file directly to `recipe install`, or override a shipped recipe
of the same name with one of your own. The recipes that build the operating
systems themselves are in [`distro/builder/os-recipes/`](distro/builder/os-recipes/).
Both use the same format: see
[`tools/recipe/WRITING_RECIPES.md`](tools/recipe/WRITING_RECIPES.md) and
[`docs/package-recipe-format.md`](docs/package-recipe-format.md).

Software that ships above the minimal base, the desktop included, is
installed through Recipe too, so it can be removed or swapped like any other.
The installer installs the default set.

## 3. The two roots

An A/B installation has two root filesystems, root A and root B
([`tools/recab`](tools/recab)).

- The booted root is locked: it is mounted read-only.
- The other root is open. You or your agent can change it at any time.
- Boot into the other root and the roles swap.

`recab copy` makes the other root an exact copy of the booted one, and asks
before it erases something only the other root has. `recab merge` keeps those
changes; where both roots changed the same thing differently, you say which one
stays. `recab boot-other` starts the other
root at the next restart. The boot default is the root that last finished
starting, so if the other root fails to start, the machine goes back to the
previous one.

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
| [`distro/profile`](distro/profile) | What the builder, the installer and the `rec*` tools know about each system. |
| [`tools/recipe`](tools/recipe) | Recipe. |
| [`tools/ginux`](tools/ginux) | Ginux, the isolation Recipe runs programs in (upstream's project, our fork). |
| [`tools/recab`](tools/recab) | The two roots. |
| [`tools/recagent`](tools/recagent), [`tools/recmcp`](tools/recmcp) | Start and stop your agent with root; the tools it uses (MCP). |
| [`tools/recfirewall`](tools/recfirewall) | A firewall your agent can manage (not in a release yet). |
| [`tools/recweb`](tools/recweb) | The web console. |
| [`tools/recstrap`](tools/recstrap), [`tools/recpart`](tools/recpart) | Install tools: extract the system and configure boot; plan and apply partitions. |
| [`tools/recinit`](tools/recinit), [`tools/recuki`](tools/recuki), [`tools/reciso`](tools/reciso) | Build the initramfs, unified kernel images and the ISO. |
| [`tools/recboot`](tools/recboot) | The boot loader and its entries. |
| [`tools/recqemu`](tools/recqemu), [`tools/recguest`](tools/recguest), [`tools/recshuttle`](tools/recshuttle) | Scenario VMs under libvirt, the guest agent, and the SSH transport to a guest. |
| [`tools/reclogin`](tools/reclogin) | The login screen of LevitateOS and AcornOS, installed with the desktop. |
| [`tools/gui`](tools/gui) | The Qt desktop apps: Recipe, Recab, Recdirstat (in `disk/`) and Updater. |
| [`tools/recupdate`](tools/recupdate) | Checks for, downloads and (on a mutable installation) applies a release. |
| [`tools/release-key`](tools/release-key) | Signs and checks releases. |
| [`tools/tui`](tools/tui) | The terminal apps of the live ISO and installer. |
| [`testing/install-tests`](testing/install-tests) | Boot and install scenarios. |
| [`testing/ginux-boot`](testing/ginux-boot) | Boots an OS root under Ginux and judges its startup. |
| [`recipes`](recipes) | The shipped recipes, a starting set; your own folder or file works too. |
| [`docs`](docs) | Design notes, the product handoff, `content` (live docs) and `website`. |
| [`xtask`](xtask) | `cargo xtask`, the front door for every workflow. |

Several of these are Git submodules (see `.gitmodules`); each has its own
README.

## 6. Working here

To get the code and build one of the tools, you need x86_64 Linux, Rust 1.93 or
newer and a C compiler:

```sh
git clone --recurse-submodules https://github.com/LevitateOS/LevitateOS.git
cd LevitateOS
cargo build --release -p recab
```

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

Image, kernel and ISO builds take hours, and building an image needs
passwordless `sudo`. [`AGENTS.md`](AGENTS.md) has the rules for working in the
repository, [`docs/product-handoff.md`](docs/product-handoff.md) the product
design, and [`xtask/README.md`](xtask/README.md) says what xtask owns.

## 7. State of things

| System | Newest release | Status |
| --- | --- | --- |
| LevitateOS | [1.4](https://levitateos.org/releases/levitateos/1.4/) | production release, tested in virtual machines only |
| EmberOS | [1.4](https://levitateos.org/releases/emberos/1.4/) | production release, tested in virtual machines only |
| AcornOS | [1.1](https://levitateos.org/releases/acornos/1.1/) | preview, behind the other two |
| AcornOCI | 1.1 (`acornoci.oci.tar` in the AcornOS 1.1 release) | published with AcornOS |

The source on the main branch can be ahead of these releases.
[`docs/support-policy.md`](docs/support-policy.md) says what is supported, and
[`SECURITY.md`](SECURITY.md) how to report a vulnerability.

Before you rely on one of them:

- They have been tested in virtual machines, not on a range of real hardware.
  Wi-Fi, graphics, suspend, audio and server hardware are unverified.
- x86_64 and UEFI only, and Secure Boot must be off.
- No shipped recipe installs NVIDIA's proprietary driver; your agent can write one for you to read first.
- Back up your files. The two roots protect the system, not your documents.

Each release's notes list its other limits. AcornOS 1.1 does not have what is
newer in LevitateOS and EmberOS, `recagent` among it, and much of what was new
in it had not been run on an installed system when it was released.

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
